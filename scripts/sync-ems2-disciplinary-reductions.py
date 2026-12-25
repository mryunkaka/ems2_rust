#!/usr/bin/env python3
"""Audit and import missing EMS2 disciplinary reductions without overwriting local changes."""
import argparse
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
FIELDS = ("medical_record_id", "subject_user_id", "related_case_id", "reduction_type",
          "reduction_points", "activity_date", "notes", "created_by")


def postgres(sql):
    return subprocess.check_output(
        ["docker", "exec", "-i", "ems2-rust-postgres", "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=sql, text=True)


def literal(value):
    encoded = json.dumps(value, ensure_ascii=False, separators=(",", ":")).encode().hex()
    return f"convert_from(decode('{encoded}','hex'),'UTF8')::jsonb"


def comparable(row):
    return {field: row.get(field) for field in FIELDS}


def reference_matches(source, local, table, fields, key):
    if key is None:
        return True
    old = next((r for r in source[table] if r["id"] == key), None)
    new = next((r for r in local[table] if r["id"] == key), None)
    if old is None or new is None:
        return False
    if table == "users" and old.get("citizen_id"):
        fields = ("citizen_id", "unit_code")
    return all(old.get(f) == new.get(f) for f in fields)


def plan(source, local):
    existing = {row["id"]: row for row in local["reductions"]}
    inserts, conflicts = [], []
    for row in source["reductions"]:
        key = row["id"]
        references = (
            ("users", ("full_name", "citizen_id", "unit_code"), row["subject_user_id"]),
            ("users", ("full_name", "citizen_id", "unit_code"), row["created_by"]),
            ("cases", ("case_code", "subject_user_id"), row["related_case_id"]),
            ("medical", ("record_code", "patient_name"), row["medical_record_id"]),
        )
        if not all(reference_matches(source, local, *ref) for ref in references):
            conflicts.append(key)
            continue
        if key in existing:
            if comparable(row) != comparable(existing[key]):
                conflicts.append(key)
            continue
        if any(comparable(row) == comparable(other) for other in existing.values()):
            conflicts.append(key)
            continue
        inserts.append((row, references))
    return inserts, conflicts


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true", help="Insert verified missing rows")
    args = parser.parse_args()
    source = json.loads(subprocess.check_output(
        ["php", str(ROOT / "scripts/export-ems2-disciplinary-reductions.php")]))
    tables = {"reductions": "disciplinary_point_reductions", "users": "user_rh",
              "cases": "disciplinary_cases", "medical": "medical_records"}
    columns = {"reductions": "*", "users": "id,full_name,citizen_id,unit_code",
               "cases": "id,case_code,subject_user_id", "medical": "id,record_code,patient_name"}
    sql = "SELECT json_build_object(" + ",".join(
        f"'{key}',(SELECT coalesce(json_agg(x),'[]') FROM (SELECT {columns[key]} FROM {table}) x)"
        for key, table in tables.items()) + ");"
    local = json.loads(postgres(sql))
    inserts, conflicts = plan(source, local)
    print(f"source={len(source['reductions'])} local={len(local['reductions'])} "
          f"verified_missing={len(inserts)} conflicts={len(conflicts)}")
    if not args.apply:
        return int(bool(conflicts))
    statements = ["BEGIN", "LOCK TABLE disciplinary_point_reductions IN SHARE ROW EXCLUSIVE MODE"]
    for row, refs in inserts:
        checks = []
        for table, fields, key in refs:
            if key is None:
                continue
            reference = next(r for r in source[table] if r["id"] == key)
            if table == "users" and reference.get("citizen_id"):
                fields = ("citizen_id", "unit_code")
            expected = {"id": key, **{field: reference.get(field) for field in fields}}
            checks.append(f"EXISTS (SELECT 1 FROM {tables[table]} t WHERE to_jsonb(t) @> {literal(expected)})")
        checks.append(f"NOT EXISTS (SELECT 1 FROM disciplinary_point_reductions WHERE id={int(row['id'])})")
        checks.append(f"NOT EXISTS (SELECT 1 FROM disciplinary_point_reductions t WHERE to_jsonb(t) @> {literal(comparable(row))})")
        statements.append("DO $check$ BEGIN IF NOT (" + " AND ".join(checks) +
                          ") THEN RAISE EXCEPTION 'Reference changed during import'; END IF; END $check$")
        fields = ("id", *FIELDS, "created_at", "updated_at")
        statements.append("INSERT INTO disciplinary_point_reductions (" + ",".join(fields) + ") SELECT " +
                          ",".join("r." + f for f in fields) +
                          f" FROM jsonb_populate_record(NULL::disciplinary_point_reductions,{literal(row)}) r")
    if inserts:
        statements.append("""SELECT setval(pg_get_serial_sequence('disciplinary_point_reductions','id'),
            GREATEST((SELECT max(id) FROM disciplinary_point_reductions),
            COALESCE(pg_sequence_last_value(pg_get_serial_sequence('disciplinary_point_reductions','id')::regclass),1)),true)""")
    statements.append("COMMIT")
    postgres(";\n".join(statements) + ";")
    print(f"inserted={len(inserts)}; conflicts left unchanged={len(conflicts)}")
    return int(bool(conflicts))


if __name__ == "__main__":
    raise SystemExit(main())

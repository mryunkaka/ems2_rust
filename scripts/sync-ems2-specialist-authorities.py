#!/usr/bin/env python3
"""Refresh read-only EMS2 specialist assessment and authorization snapshots."""
import argparse
import datetime
import json
import os
import pathlib
import subprocess

ROOT = pathlib.Path(__file__).resolve().parents[1]
SPECS = {
    "assessments": ("specialist_assessment_source_snapshots", "assessment_code", {
        "assessment_code": "text", "source_id": "bigint", "unit_code": "text", "request_id": "bigint",
        "user_name": "text", "citizen_id": "text", "from_position": "text", "to_position": "text", "assessor": "text",
        "clinical": "integer", "training": "integer", "readiness": "integer", "total": "integer",
        "recommendation": "text", "notes": "text", "assessed_at": "timestamp"}),
    "authorizations": ("specialist_authorization_source_snapshots", "authorization_code", {
        "authorization_code": "text", "source_id": "bigint", "unit_code": "text", "user_name": "text",
        "specialty": "text", "scope": "text", "effective": "date", "expiry": "date",
        "status": "text", "assessment_code": "text", "approver": "text", "notes": "text"}),
}


def postgres(sql):
    result = subprocess.run(
        ["docker", "exec", "-i", "ems2-rust-postgres", "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=sql, text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError("PostgreSQL operation failed; data was not logged")
    return result.stdout


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    incoming = json.loads(subprocess.check_output(
        ["php", str(ROOT / "scripts/export-ems2-specialist-authorities.php")], text=True))
    old = {}
    changes = False
    for name, (table, key, fields) in SPECS.items():
        rows = incoming[name]
        if len({r[key] for r in rows}) != len(rows) or len({r["source_id"] for r in rows}) != len(rows):
            raise ValueError("Duplicate source identity")
        if any(r["unit_code"] not in ("roxwood", "alta") for r in rows):
            raise ValueError("Unknown unit")
        for r in rows:
            for field, kind in fields.items():
                if r.get(field) is not None and kind in ("bigint", "integer"):
                    r[field] = int(r[field])
                if r.get(field) is not None and kind == "timestamp":
                    r[field] = datetime.datetime.fromisoformat(r[field]).isoformat()
        columns = ",".join(fields)
        old[name] = json.loads(postgres(f"SELECT coalesce(json_agg(x),'[]') FROM (SELECT {columns} FROM {table}) x;"))
        previous = {r[key]: r for r in old[name]}
        current = {r[key]: r for r in rows}
        if previous and len(current) < len(previous) * 0.8:
            raise ValueError("Source count dropped; review required")
        changes |= previous != current
        print(f"{name}: source={len(current)} changed={sum(previous.get(k) != v for k,v in current.items())} removed={len(previous.keys()-current.keys())}")
    if not args.apply or not changes:
        return
    backup = pathlib.Path.home() / ".local/share/ems2-rust-backups"
    backup.mkdir(parents=True, exist_ok=True, mode=0o700)
    path = backup / ("specialist-authorities-" + datetime.datetime.now(datetime.UTC).strftime("%Y%m%dT%H%M%S%f") + ".json")
    with os.fdopen(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w") as stream:
        json.dump(old, stream)
    statements = ["SET standard_conforming_strings=on; BEGIN; SELECT pg_advisory_xact_lock(1912202603);"]
    for name, (table, key, fields) in SPECS.items():
        payload = json.dumps(incoming[name], ensure_ascii=True).replace("'", "''")
        columns = ",".join(fields)
        definition = ",".join(f"{field} {kind}" for field, kind in fields.items())
        updates = ",".join(f"{field}=EXCLUDED.{field}" for field in fields if field != key)
        statements.append(f"""CREATE TEMP TABLE incoming_{name} ON COMMIT DROP AS
          SELECT * FROM jsonb_to_recordset('{payload}'::jsonb) AS x({definition});
          DELETE FROM {table} WHERE NOT EXISTS (SELECT 1 FROM incoming_{name} i WHERE i.{key}={table}.{key});
          INSERT INTO {table} ({columns}) SELECT {columns} FROM incoming_{name} WHERE true
          ON CONFLICT ({key}) DO UPDATE SET {updates},captured_at=CURRENT_TIMESTAMP;""")
    postgres("\n".join(statements) + "\nCOMMIT;")
    print("Specialist authority snapshots refreshed. Private backup saved.")


if __name__ == "__main__":
    main()

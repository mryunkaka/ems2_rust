#!/usr/bin/env python3
"""Audit leave and resignation requests without modifying either database."""
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
TABLES = ("cuti_requests", "resign_requests")
REFERENCES = ("user_id", "approved_by", "returned_to_work_by", "status_changed_by")


def normalize(value):
    if isinstance(value, str) and len(value) >= 19 and value[10] == "T":
        return value[:10] + " " + value[11:]
    return value


def same_user(before, after):
    if not before or not after or before.get("unit_code") != after.get("unit_code"):
        return False
    if before.get("citizen_id") and after.get("citizen_id"):
        return before["citizen_id"] == after["citizen_id"]
    return before.get("full_name") == after.get("full_name")


def compare(source, local):
    old_users = {int(row["id"]): row for row in source["users"]}
    new_users = {int(row["id"]): row for row in local["users"]}
    result = {}
    for table in TABLES:
        old = {int(row["id"]): row for row in source[table]}
        new = {int(row["id"]): row for row in local[table]}
        differences = {}
        identity_conflicts = set()
        for key, row in old.items():
            if key not in new:
                continue
            changed = [field for field, value in row.items() if normalize(value) != normalize(new[key].get(field))]
            if changed:
                differences[key] = {
                    "fields": changed,
                    "source_updated_at": row.get("updated_at"),
                    "local_updated_at": normalize(new[key].get("updated_at")),
                }
            for field in REFERENCES:
                ref = row.get(field)
                if ref is None:
                    continue
                before, after = old_users.get(int(ref)), new_users.get(int(ref))
                if not same_user(before, after):
                    identity_conflicts.add(key)
        result[table] = {"source": len(old), "local": len(new), "missing_ids": sorted(old.keys() - new.keys()),
                         "local_only": len(new.keys() - old.keys()), "differences": differences,
                         "identity_conflicts": sorted(identity_conflicts)}
    return result


def main():
    source = json.loads(subprocess.check_output(["php", str(ROOT / "scripts/export-ems2-leave.php")]))
    tables = ", ".join(f"'{t}',(SELECT coalesce(json_agg(x),'[]'::json) FROM {t} x)" for t in TABLES)
    sql = f"SELECT json_build_object({tables},'users',(SELECT coalesce(json_agg(x),'[]'::json) FROM (SELECT id,full_name,citizen_id,unit_code FROM user_rh) x))"
    local = json.loads(subprocess.check_output(
        ["docker", "exec", "-i", "ems2-rust-postgres", "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'], input=sql.encode()))
    result = compare(source, local)
    print(json.dumps(result, indent=2, ensure_ascii=False))
    return int(any(r["missing_ids"] or r["differences"] or r["identity_conflicts"] for r in result.values()))


if __name__ == "__main__":
    raise SystemExit(main())

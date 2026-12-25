#!/usr/bin/env python3
"""Compare EMS2 event records with PostgreSQL without changing either database."""
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
FIELDS = {
    "events": ("id", "nama_event", "tanggal_event", "lokasi", "keterangan", "is_active", "created_at"),
    "event_participants": ("id", "event_id", "user_id", "registered_at"),
    "event_groups": ("id", "event_id", "group_name", "locked", "created_at"),
    "event_group_members": ("id", "event_group_id", "user_id"),
    "event_registration_history": ("id", "event_id", "user_id", "action", "reason", "created_at"),
    "users": ("id", "full_name", "citizen_id", "unit_code"),
}
ZONED = {
    "events": "created_at",
    "event_participants": "registered_at",
    "event_registration_history": "created_at",
}


def compare(source, local):
    report = {}
    for table, fields in FIELDS.items():
        old = {int(row["id"]): row for row in source[table]}
        new = {int(row["id"]): row for row in local[table]}
        if table == "users":
            referenced = {int(row["user_id"]) for name in ("event_participants", "event_group_members", "event_registration_history")
                          for row in source[name]}
            old = {key: row for key, row in old.items() if key in referenced}
        differences = {}
        for key in old.keys() & new.keys():
            changed = [field for field in fields if old[key].get(field) != new[key].get(field)]
            if changed:
                differences[key] = changed
        report[table] = {"source": len(old), "matched": len(old.keys() & new.keys()) - len(differences),
                         "missing_ids": sorted(old.keys() - new.keys()), "different_fields": differences,
                         "local_only": len(new.keys() - old.keys()) if table != "users" else None}
    return report


def main():
    source = json.loads(subprocess.check_output(["php", str(ROOT / "scripts/export-ems2-events.php")]))
    parts = []
    for table, fields in FIELDS.items():
        name = "user_rh" if table == "users" else table
        columns = []
        for field in fields:
            if field == ZONED.get(table):
                columns.append(f"to_char({field} AT TIME ZONE 'Asia/Jakarta','YYYY-MM-DD HH24:MI:SS') AS {field}")
            elif table == "event_groups" and field == "created_at":
                columns.append("to_char(created_at,'YYYY-MM-DD HH24:MI:SS') AS created_at")
            else:
                columns.append(field)
        parts.append(f"'{table}',(SELECT coalesce(json_agg(x),'[]'::json) FROM (SELECT {','.join(columns)} FROM {name}) x)")
    sql = "SELECT json_build_object(" + ",".join(parts) + ")"
    local = json.loads(subprocess.check_output(
        ["docker", "exec", "-i", "ems2-rust-postgres", "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'], input=sql.encode()))
    report = compare(source, local)
    print(json.dumps(report, indent=2, ensure_ascii=False))
    return int(any(row["missing_ids"] or row["different_fields"] for row in report.values()))


if __name__ == "__main__":
    raise SystemExit(main())

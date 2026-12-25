#!/usr/bin/env python3
"""Refresh the physician entry in read-only Medical Center source snapshots."""
import argparse
import importlib.util
import json
import os
from pathlib import Path
import subprocess

from ems2_record_identity import identity_status

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("snapshots", ROOT / "scripts/sync-ems2-standard-record-snapshots.py")
snapshots = importlib.util.module_from_spec(spec)
spec.loader.exec_module(snapshots)


def physician_change(record, old):
    if record.get("provider") != "medical_center" or not old:
        return None
    if identity_status(old, record["cells"][1], record["patient"][:2]) != "same":
        return None
    doctors = [p for p in record["team"] if p["role"] == "Dokter DPJP"]
    if len(doctors) != 1 or not str(doctors[0].get("name") or "").strip() or doctors[0]["name"] == "-":
        return None
    data = dict(old["data"])
    team = data.get("team", [])
    if [p for p in team if p["role"] == "Dokter DPJP"] == doctors:
        return None
    data["team"] = doctors + [p for p in team if p["role"] != "Dokter DPJP"]
    return {"id": record["id"], "code": old["record_code"], "created": old["source_created_at"],
            "data": data, "old": old["data"], "old_created": old["source_created_at"]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    command = ["docker", "exec", "-i", "ems2-rust-postgres", "sh", "-c",
               'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq']

    def query(sql):
        result = subprocess.run(command, input=sql, text=True, capture_output=True)
        if result.returncode:
            raise RuntimeError("Snapshot operation failed")
        return result.stdout

    for unit in ("roxwood", "alta"):
        source = json.loads(subprocess.check_output(
            ["php", str(ROOT / "scripts/audit-ems2-source-medical-records.php")],
            env={**os.environ, "EMS2_UNIT_CODE": unit}, text=True))
        rows = json.loads(query(f"""SELECT coalesce(json_agg(x),'[]') FROM
          (SELECT source_id,record_code,source_created_at::text AS source_created_at,data
           FROM medical_record_source_snapshots WHERE unit_code='{unit}' AND NOT identity_conflict) x;"""))
        old = {r["source_id"]: r for r in rows}
        changes = [change for r in source if (change := physician_change(r, old.get(r["id"])))]
        print(f"{unit}: physician snapshots to refresh={len(changes)}")
        if args.apply and changes:
            import tempfile
            backup_dir = ROOT / "storage/app/private/migration-backups"
            backup_dir.mkdir(parents=True, exist_ok=True, mode=0o700)
            with tempfile.NamedTemporaryFile(mode="w", dir=backup_dir, prefix="physician-snapshots-", suffix=".json", delete=False) as backup:
                json.dump(changes, backup)
            print(snapshots.apply_changes(query, unit, changes).strip())


if __name__ == "__main__":
    main()

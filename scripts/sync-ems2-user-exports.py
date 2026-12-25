#!/usr/bin/env python3
"""Refresh export-only user snapshots without changing local accounts."""
import argparse
import datetime
import json
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def postgres(sql):
    result = subprocess.run(["docker", "exec", "-i", "ems2-rust-postgres", "sh", "-c",
        'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=sql, text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError("PostgreSQL user export snapshot operation failed")
    return result.stdout


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    rows = json.loads(subprocess.check_output(["php", str(ROOT / "scripts/export-ems2-user-management.php")], text=True))
    incoming = {int(r.pop("id")): r for r in rows}
    previous = json.loads(postgres("""SELECT coalesce(json_object_agg(source_id,payload),'{}')
        FROM ems2_user_export_snapshots;"""))
    previous = {int(k): v for k, v in previous.items()}
    if not incoming or (previous and len(incoming) < len(previous) * .8):
        raise ValueError("Unexpected source account count")
    changed = sum(previous.get(k) != v for k, v in incoming.items())
    print(f"User export snapshots source={len(incoming)} changed={changed}")
    if not args.apply or (not changed and len(previous) == len(incoming)):
        return
    backup = Path.home() / ".local/share/ems2-rust-backups"
    backup.mkdir(parents=True, exist_ok=True, mode=0o700)
    path = backup / ("user-export-" + datetime.datetime.now(datetime.UTC).strftime("%Y%m%dT%H%M%S%f") + ".json")
    with os.fdopen(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w") as file:
        json.dump(previous, file)
    payload = json.dumps(incoming, ensure_ascii=True).replace("'", "''")
    postgres(f"""SET standard_conforming_strings=on; BEGIN;
      SELECT pg_advisory_xact_lock(1804202620);
      CREATE TEMP TABLE incoming ON COMMIT DROP AS SELECT key::integer AS source_id,
        coalesce(value->>'unit_code','roxwood') AS unit_code,value AS payload
        FROM jsonb_each('{payload}'::jsonb);
      INSERT INTO ems2_user_export_snapshots(source_id,unit_code,payload)
        SELECT source_id,unit_code,payload FROM incoming WHERE true
        ON CONFLICT(source_id) DO UPDATE SET unit_code=excluded.unit_code,payload=excluded.payload,
          captured_at=CURRENT_TIMESTAMP WHERE ems2_user_export_snapshots.payload IS DISTINCT FROM excluded.payload;
      DELETE FROM ems2_user_export_snapshots s WHERE NOT EXISTS
        (SELECT 1 FROM incoming i WHERE i.source_id=s.source_id);
      COMMIT;""")
    print("User export snapshots refreshed; local accounts preserved.")


if __name__ == "__main__":
    main()

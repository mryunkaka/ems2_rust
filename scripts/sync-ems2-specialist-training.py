#!/usr/bin/env python3
"""Refresh read-only EMS2 specialist training snapshots."""
import argparse
import datetime
import json
import os
import pathlib
import subprocess

ROOT = pathlib.Path(__file__).resolve().parents[1]
FIELDS = ("training_code", "unit_code", "user_name", "position", "training_name", "provider_name",
          "category", "certificate_number", "start_date", "end_date", "status", "notes")


def postgres(sql):
    result = subprocess.run(
        ["docker", "exec", "-i", "ems2-rust-postgres", "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=sql, text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError("PostgreSQL operation failed; source data was not logged")
    return result.stdout


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    rows = json.loads(subprocess.check_output(
        ["php", str(ROOT / "scripts/export-ems2-specialist-training.php")], text=True))
    incoming = {r["training_code"]: r for r in rows}
    if not rows or len(incoming) != len(rows) or any(r["unit_code"] not in ("roxwood", "alta") for r in rows):
        raise ValueError("Invalid or empty source export")
    old = json.loads(postgres("SELECT coalesce(json_agg(x),'[]') FROM (SELECT " +
        ",".join(FIELDS) + " FROM specialist_training_source_snapshots) x;"))
    previous = {r["training_code"]: r for r in old}
    for unit in ("roxwood", "alta"):
        before = sum(r["unit_code"] == unit for r in old)
        after = sum(r["unit_code"] == unit for r in rows)
        if before and after < before * 0.8:
            raise ValueError("Source count dropped; review required")
    changed = sum(previous.get(k) != v for k, v in incoming.items())
    removed = len(previous.keys() - incoming.keys())
    print(f"Specialist training source={len(rows)} changed={changed} removed={removed}")
    if not args.apply or not (changed or removed):
        return
    backup = pathlib.Path.home() / ".local/share/ems2-rust-backups"
    backup.mkdir(parents=True, exist_ok=True, mode=0o700)
    path = backup / ("specialist-training-" + datetime.datetime.now(datetime.UTC).strftime("%Y%m%dT%H%M%S%f") + ".json")
    with os.fdopen(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w") as file:
        json.dump(old, file)
    payload = json.dumps(rows, ensure_ascii=True).replace("'", "''")
    columns = ",".join(FIELDS)
    updates = ",".join(f"{f}=EXCLUDED.{f}" for f in FIELDS if f != "training_code")
    current = ",".join(f"specialist_training_source_snapshots.{f}" for f in FIELDS[1:])
    new = ",".join(f"EXCLUDED.{f}" for f in FIELDS[1:])
    postgres(f"""SET standard_conforming_strings=on; BEGIN;
        SELECT pg_advisory_xact_lock(1806202618);
        CREATE TEMP TABLE incoming ON COMMIT DROP AS SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
        AS x(training_code text,unit_code text,user_name text,position text,training_name text,provider_name text,
        category text,certificate_number text,start_date date,end_date date,status text,notes text);
        INSERT INTO specialist_training_source_snapshots ({columns}) SELECT {columns} FROM incoming WHERE true
        ON CONFLICT (training_code) DO UPDATE SET {updates},captured_at=CURRENT_TIMESTAMP
        WHERE ROW({current}) IS DISTINCT FROM ROW({new});
        DELETE FROM specialist_training_source_snapshots s WHERE NOT EXISTS
          (SELECT 1 FROM incoming i WHERE i.training_code=s.training_code);
        COMMIT;""")
    print("Snapshot diperbarui. Cadangan privat tersimpan.")


if __name__ == "__main__":
    main()

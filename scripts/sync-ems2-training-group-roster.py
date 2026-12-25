#!/usr/bin/env python3
"""Refresh read-only EMS2 training roster snapshots without changing local assignments."""
import argparse
import datetime
import json
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
KEYS = {(unit, batch) for unit in ("roxwood", "alta") for batch in range(1, 27)}


def validate(rows, previous):
    keys = {(r["unit"], r["batch"]) for r in rows}
    if len(rows) != len(KEYS) or keys != KEYS:
        raise ValueError("Incomplete training roster export")
    for row in rows:
        data = row["data"]
        members = data["members"]
        if (data["registered"] != len(members) or
                data["online"] != sum(m["online"] is True for m in members) or
                data["managers_online"] < 0):
            raise ValueError("Invalid training roster counts")
    for unit in ("roxwood", "alta"):
        before = sum(r["data"]["registered"] for r in previous if r["unit"] == unit)
        after = sum(r["data"]["registered"] for r in rows if r["unit"] == unit)
        if before and after < before * 0.8:
            raise ValueError("Source roster dropped substantially; review required")


def postgres(sql):
    result = subprocess.run(
        ["docker", "exec", "-i", "ems2-rust-postgres", "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=sql, text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError("PostgreSQL operation failed; roster data was not logged")
    return result.stdout


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    rows = json.loads(subprocess.check_output(
        ["php", str(ROOT / "scripts/export-ems2-training-group-roster.php")], text=True))
    previous = json.loads(postgres("""SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT unit_code AS unit,batch,data FROM training_group_source_snapshots ORDER BY unit_code,batch) x;"""))
    validate(rows, previous)
    old = {(r["unit"], r["batch"]): r["data"] for r in previous}
    changed = sum(old.get((r["unit"], r["batch"])) != r["data"] for r in rows)
    print(f"Training roster batches={len(rows)} changed={changed}")
    if not args.apply:
        return
    if changed:
        backup = Path.home() / ".local/share/ems2-rust-backups"
        backup.mkdir(parents=True, exist_ok=True, mode=0o700)
        stamp = datetime.datetime.now(datetime.timezone.utc).strftime("%Y%m%dT%H%M%S%f")
        path = backup / ("training-roster-" + stamp + ".json")
        with os.fdopen(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w") as file:
            json.dump(previous, file)
    payload = json.dumps(rows, ensure_ascii=True).replace("'", "''")
    postgres(f"""SET standard_conforming_strings=on; BEGIN;
        SELECT pg_advisory_xact_lock(1806202619);
        INSERT INTO training_group_source_snapshots (unit_code,batch,data)
        SELECT unit,batch,data FROM jsonb_to_recordset('{payload}'::jsonb) AS x(unit text,batch integer,data jsonb)
        ON CONFLICT (unit_code,batch) DO UPDATE SET data=EXCLUDED.data,captured_at=CURRENT_TIMESTAMP;
        COMMIT;""")
    print("Training roster snapshots refreshed.")


if __name__ == "__main__":
    main()

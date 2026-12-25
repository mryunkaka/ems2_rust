#!/usr/bin/env python3
"""Quarantine snapshot access when source identity cannot be confirmed."""
import argparse
import collections
import json
import os
from pathlib import Path
import subprocess

from ems2_record_identity import identity_status


def plan(snapshots, source, unit):
    by_id = {row["id"]: row for row in source}
    if len(by_id) != len(source):
        raise ValueError("Duplicate source IDs")
    changes = []
    for snapshot in snapshots:
        remote = by_id.get(snapshot["source_id"])
        reason = ("missing_source" if remote is None else
                  "scope_changed" if remote["scope"] != "standard" else
                  "unit_changed" if remote["unit"] != unit else None)
        if reason is None:
            status = identity_status(snapshot, remote["record_code"],
                                     [remote["patient_name"], remote["patient_citizen_id"]])
            reason = None if status == "same" else "identity_changed"
        quarantined = reason is not None
        if quarantined != snapshot["identity_conflict"]:
            changes.append({"source_id": snapshot["source_id"], "record_code": snapshot["record_code"],
                            "data_hash": snapshot["data_hash"], "previous": snapshot["identity_conflict"],
                            "quarantined": quarantined, "reason": reason or "source_restored"})
    return changes


def apply_changes(query, changes, unit):
    if unit not in ("roxwood", "alta"):
        raise ValueError("Invalid unit")
    payload = json.dumps(changes).replace("'", "''")
    return query(f"""SET standard_conforming_strings=on; BEGIN;
      SELECT pg_advisory_xact_lock(837219);
      WITH incoming AS (SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
        AS x(source_id bigint,record_code text,data_hash text,previous boolean,quarantined boolean,reason text)),
      updated AS (UPDATE medical_record_source_snapshots s SET identity_conflict=i.quarantined
        FROM incoming i WHERE s.unit_code='{unit}' AND s.source_id=i.source_id AND s.record_code=i.record_code
          AND md5(s.data::text)=i.data_hash AND s.identity_conflict=i.previous
        RETURNING s.source_id,i.quarantined,i.reason),
      audited AS (INSERT INTO ems2_snapshot_visibility_audits(unit_code,source_id,quarantined,reason)
        SELECT '{unit}',source_id,quarantined,reason FROM updated RETURNING id)
      SELECT 'updated=' || count(*) FROM audited; COMMIT;""")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true")
    parser.add_argument("--container", default="ems2-rust-postgres")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    command = ["docker", "exec", "-i", args.container, "sh", "-c",
               'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq']

    def query(sql):
        result = subprocess.run(command, input=sql, text=True, capture_output=True)
        if result.returncode:
            raise RuntimeError("PostgreSQL query failed; sensitive output suppressed")
        return result.stdout

    for unit in ("roxwood", "alta"):
        snapshots = json.loads(query(f"""SELECT coalesce(json_agg(x),'[]') FROM (
          SELECT source_id,record_code,data,identity_conflict,md5(data::text) AS data_hash
          FROM medical_record_source_snapshots WHERE unit_code='{unit}') x;"""))
        if not snapshots:
            continue
        ids = [row["source_id"] for row in snapshots]
        source = json.loads(subprocess.check_output(
            ["php", str(Path(__file__).with_name("export-ems2-record-visibility.php"))],
            input=json.dumps(ids), text=True))
        if not source:
            raise SystemExit("Ekspor sumber kosong; pemeriksaan dihentikan")
        changes = plan(snapshots, source, unit)
        print(unit, dict(collections.Counter(row["reason"] for row in changes)))
        if args.apply and changes:
            print(apply_changes(query, changes, unit).strip())


if __name__ == "__main__":
    main()

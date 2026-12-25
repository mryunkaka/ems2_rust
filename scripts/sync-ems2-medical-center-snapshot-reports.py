#!/usr/bin/env python3
"""Refresh verified Medical Center snapshot reports from the read-only EMS2 source."""
import argparse
import collections
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

from ems2_clinical_fields import FIELDS
from ems2_record_identity import corrected_name, identity_status


def plan(source, snapshots, unit):
    by_id = {row["source_id"]: row for row in snapshots}
    if len(by_id) != len(snapshots) or len({r["id"] for r in source}) != len(source):
        raise ValueError("Duplicate source IDs")
    changes, counts = [], collections.Counter()
    for record in source:
        if record["provider"] != "medical_center":
            continue
        snapshot = by_id.get(record["id"])
        if not snapshot:
            counts["missing_snapshot"] += 1
            continue
        data = snapshot["data"]
        identity = identity_status(snapshot, record["record_code"], record["patient"])
        if identity == "conflict":
            counts["identity_mismatch"] += 1
            continue
        report = record["fields"].get("medical_result_html") or ""
        clinical = {key: record["fields"][key] for key in FIELDS
                    if record["fields"].get(key) is not None}
        if not report.strip() and not clinical:
            counts["empty_source_report"] += 1
            continue
        updated = corrected_name(data, record["patient"][0]) if identity == "name_corrected" else dict(data)
        if identity == "name_corrected":
            counts["name_corrected"] += 1
        if report.strip():
            updated["report_html"] = report
            updated["source_report_hash"] = hashlib.sha256(report.encode()).hexdigest()
        updated["clinical_fields"] = clinical
        if updated == data:
            counts["unchanged"] += 1
            continue
        changes.append({"source_id": record["id"], "record_code": snapshot["record_code"],
                        "old": data, "new": updated})
        counts["update"] += 1
    return changes, counts


def apply_changes(query, changes, unit):
    if unit not in ("roxwood", "alta"):
        raise ValueError("Invalid unit")
    payload = json.dumps(changes, ensure_ascii=True).replace("'", "''")
    return query(f"""SET standard_conforming_strings=on; BEGIN;
      SELECT pg_advisory_xact_lock(837219);
      WITH incoming AS (SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
        AS x(source_id integer,record_code text,old jsonb,new jsonb)),
      updated AS (UPDATE medical_record_source_snapshots s SET data=i.new,captured_at=now()
        FROM incoming i WHERE s.unit_code='{unit}' AND s.source_id=i.source_id
          AND s.record_code=i.record_code AND s.data=i.old RETURNING s.source_id)
      SELECT 'updated=' || count(*) FROM updated; COMMIT;""")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true")
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--storage-root", default="storage/app/private")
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
        source = json.loads(subprocess.check_output(
            ["php", str(Path(__file__).with_name("audit-ems2-source-medical-records.php"))],
            text=True, env={**os.environ, "EMS2_UNIT_CODE": unit}))
        if not source:
            if unit == "roxwood":
                raise SystemExit("Ekspor Roxwood kosong; sinkronisasi dihentikan")
            continue
        snapshots = json.loads(query(f"""SELECT coalesce(json_agg(x),'[]') FROM (
          SELECT source_id,record_code,data FROM medical_record_source_snapshots WHERE unit_code='{unit}'
        ) x;"""))
        changes, counts = plan(source, snapshots, unit)
        print(unit, dict(counts))
        if args.apply and changes:
            directory = Path(args.storage_root) / "migration-backups"
            directory.mkdir(parents=True, exist_ok=True, mode=0o700)
            with tempfile.NamedTemporaryFile(mode="w", dir=directory, prefix="medical-center-reports-",
                                             suffix=".json", delete=False) as backup:
                json.dump(changes, backup, ensure_ascii=False)
            print(apply_changes(query, changes, unit).strip())


if __name__ == "__main__":
    main()

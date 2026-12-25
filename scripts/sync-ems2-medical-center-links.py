#!/usr/bin/env python3
"""Link independently imported EMS2 records to verified Medical Center identities."""
import argparse
import json
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def sql_for(rows, apply):
    if not rows:
        raise ValueError("Empty source")
    ids = [(r["hospital_code"], str(r["remote_record_id"])) for r in rows]
    if len(set(ids)) != len(ids):
        raise ValueError("Ambiguous source identities")
    encoded = json.dumps(rows, ensure_ascii=True).encode().hex()
    return f"""BEGIN;
      LOCK TABLE ems2_medical_center_mirror_links IN SHARE ROW EXCLUSIVE MODE;
      CREATE TEMP TABLE incoming ON COMMIT DROP AS
      SELECT * FROM jsonb_to_recordset(convert_from(decode('{encoded}','hex'),'UTF8')::jsonb)
        AS x(source_medical_record_id integer,remote_record_id text,hospital_code text,
             record_code text,patient_name text,visibility_scope text);
      CREATE TEMP TABLE matches ON COMMIT DROP AS
      SELECT i.*, r.id AS local_id FROM incoming i
        JOIN medical_records r ON r.source_provider='ems2' AND r.source_hospital=i.hospital_code
          AND r.remote_record_id=i.source_medical_record_id::text
          AND r.record_code=i.record_code AND r.patient_name=i.patient_name
          AND r.visibility_scope=i.visibility_scope
        JOIN ems2_medical_integration_source_snapshots s ON s.provider='medical_center'
          AND s.hospital_code=i.hospital_code AND s.remote_record_id=i.remote_record_id
      WHERE i.visibility_scope='standard' AND NOT EXISTS (
        SELECT 1 FROM medical_records n WHERE n.source_provider='medical_center'
          AND n.source_hospital=i.hospital_code AND n.remote_record_id=i.remote_record_id);
      DO $body$ BEGIN
        IF EXISTS (SELECT 1 FROM matches GROUP BY hospital_code,remote_record_id HAVING count(*)>1)
          OR EXISTS (SELECT 1 FROM matches GROUP BY local_id HAVING count(*)>1)
          OR EXISTS (SELECT 1 FROM matches m JOIN ems2_medical_center_mirror_links l
            ON l.hospital_code=m.hospital_code AND l.remote_record_id=m.remote_record_id
            WHERE l.medical_record_id<>m.local_id OR l.source_medical_record_id<>m.source_medical_record_id)
        THEN RAISE EXCEPTION 'Ambiguous Medical Center link'; END IF;
      END $body$;
      SELECT 'verified=' || count(*) FROM matches;
      {'''WITH inserted AS (INSERT INTO ems2_medical_center_mirror_links
        (hospital_code,remote_record_id,source_medical_record_id,medical_record_id,source_record_code)
        SELECT hospital_code,remote_record_id,source_medical_record_id,local_id,record_code FROM matches
        ON CONFLICT (hospital_code,remote_record_id) DO NOTHING RETURNING 1)
        SELECT 'inserted=' || count(*) FROM inserted;''' if apply else ''}
      {'COMMIT' if apply else 'ROLLBACK'};"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true")
    parser.add_argument("--container", default="ems2-rust-postgres")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    rows = json.loads(subprocess.check_output(
        ["php", str(ROOT / "scripts/export-ems2-medical-center-links.php")], text=True))
    result = subprocess.run(["docker", "exec", "-i", args.container, "sh", "-c",
        'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=sql_for(rows, args.apply), text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError("Medical Center link synchronization failed; transaction rolled back")
    print(result.stdout.strip(), "committed" if args.apply else "dry run")


if __name__ == "__main__":
    main()

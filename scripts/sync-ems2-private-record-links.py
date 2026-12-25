#!/usr/bin/env python3
"""Link private source record IDs to uniquely matching local records."""
import argparse
import json
import os
from pathlib import Path
import subprocess


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    rows = json.loads(subprocess.check_output(
        ["php", str(Path(__file__).with_suffix(".php"))], text=True))
    if len({int(row["id"]) for row in rows}) != len(rows):
        raise ValueError("Duplicate source IDs")
    payload = json.dumps(rows, ensure_ascii=True).replace("'", "''")
    sql = f"""SET standard_conforming_strings=on; BEGIN;
      LOCK TABLE ems2_private_record_links IN SHARE ROW EXCLUSIVE MODE;
      CREATE TEMP TABLE incoming ON COMMIT DROP AS
        SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
        AS x(id integer,record_code text,patient_name text,patient_citizen_id text);
      CREATE TEMP TABLE matches ON COMMIT DROP AS
        SELECT i.id AS source_id,r.id AS local_id
        FROM incoming i JOIN medical_records r
          ON r.record_code=i.record_code AND r.patient_name=i.patient_name
          AND r.patient_citizen_id=i.patient_citizen_id
        WHERE r.visibility_scope='forensic_private'
          AND nullif(i.record_code,'') IS NOT NULL
          AND nullif(i.patient_name,'') IS NOT NULL
          AND nullif(i.patient_citizen_id,'') IS NOT NULL;
      CREATE TEMP TABLE unique_matches ON COMMIT DROP AS
        SELECT source_id,min(local_id) AS local_id FROM matches GROUP BY source_id
        HAVING count(*)=1 AND min(local_id) IN
          (SELECT local_id FROM matches GROUP BY local_id HAVING count(*)=1);
      WITH inserted AS (
        INSERT INTO ems2_private_record_links(source_id,local_record_id)
        SELECT m.source_id,m.local_id FROM unique_matches m
        WHERE NOT EXISTS (SELECT 1 FROM ems2_private_record_links l
          WHERE l.source_id=m.source_id OR l.local_record_id=m.local_id)
        ON CONFLICT DO NOTHING RETURNING source_id)
      SELECT 'inserted=' || count(*) FROM inserted;
      SELECT 'source=' || count(*) FROM incoming;
      SELECT 'unique_matches=' || count(*) FROM unique_matches;
      SELECT 'conflicts=' || count(*) FROM unique_matches m
        JOIN ems2_private_record_links l ON l.source_id=m.source_id
        WHERE l.local_record_id IS DISTINCT FROM m.local_id;
      {'COMMIT' if args.apply else 'ROLLBACK'};"""
    result = subprocess.run(["docker", "exec", "-i", args.container, "sh", "-c",
        'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=sql, text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError("Private record reconciliation failed; transaction rolled back")
    print(result.stdout.strip())
    print("Committed" if args.apply else "Dry run rolled back")


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Restore missing EMS2 Heli periods while preserving existing PostgreSQL records."""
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
    if not rows or len({int(r["id"]) for r in rows}) != len(rows):
        raise ValueError("Invalid source period IDs")
    payload = json.dumps(rows, ensure_ascii=True).replace("'", "''")
    finish = "COMMIT" if args.apply else "ROLLBACK"
    sequence = """
        DO $$ DECLARE seq text; current_value bigint; highest bigint;
        BEGIN
          seq := pg_get_serial_sequence('sertifikat_heli_settings','id');
          IF seq IS NOT NULL THEN
            EXECUTE format('SELECT last_value FROM %s',seq) INTO current_value;
            SELECT max(id) INTO highest FROM sertifikat_heli_settings;
            IF highest > current_value THEN PERFORM setval(seq,highest,true); END IF;
          END IF;
        END $$;
    """ if args.apply else ""
    sql = f"""SET standard_conforming_strings=on; BEGIN;
        LOCK TABLE sertifikat_heli_settings IN SHARE ROW EXCLUSIVE MODE;
        CREATE TEMP TABLE incoming ON COMMIT DROP AS SELECT * FROM
          jsonb_to_recordset('{payload}'::jsonb) AS x(id integer,start_datetime timestamp,
            end_datetime timestamp,max_slots integer,min_jabatan text,created_at timestamp,updated_at timestamp);
        DO $$ BEGIN
          IF EXISTS (SELECT 1 FROM incoming i JOIN sertifikat_heli_settings t USING(id)
            WHERE (t.start_datetime,t.end_datetime,t.max_slots,t.min_jabatan)
              IS DISTINCT FROM (i.start_datetime,i.end_datetime,i.max_slots,i.min_jabatan))
          THEN RAISE EXCEPTION 'Existing period ID conflicts with source'; END IF;
        END $$;
        WITH inserted AS (
          INSERT INTO sertifikat_heli_settings (id,start_datetime,end_datetime,max_slots,min_jabatan,created_at,updated_at)
          SELECT id,start_datetime,end_datetime,max_slots,min_jabatan,
            created_at AT TIME ZONE 'Asia/Jakarta',updated_at AT TIME ZONE 'Asia/Jakarta'
          FROM incoming i WHERE NOT EXISTS (SELECT 1 FROM sertifikat_heli_settings t WHERE t.id=i.id)
          RETURNING id
        ) SELECT 'inserted=' || count(*) FROM inserted;
        SELECT 'covered=' || count(*) FROM incoming JOIN sertifikat_heli_settings USING(id);
        {sequence}
        {finish};"""
    result = subprocess.run(["docker", "exec", "-i", args.container, "sh", "-c",
        'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=sql, text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError("Heli period reconciliation failed; transaction rolled back")
    print(result.stdout.strip())
    print("Committed" if args.apply else "Dry run rolled back")


if __name__ == "__main__":
    main()

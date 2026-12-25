#!/usr/bin/env python3
"""Reconcile historical EMS2 pharmacy activities without overwriting local activity."""
import argparse
import json
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def postgres(container, sql):
    result = subprocess.run(
        ["docker", "exec", "-i", container, "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=sql, text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError("PostgreSQL pharmacy activity reconciliation failed")
    return result.stdout


def normalized(value):
    return (value or "").strip().casefold()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--apply", action="store_true", help="Commit the reconciliation")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    rows = json.loads(subprocess.check_output(
        ["php", str(ROOT / "scripts/export-ems2-pharmacy-activities.php")], text=True))
    if not rows or len({int(r["id"]) for r in rows}) != len(rows):
        raise ValueError("Empty or duplicate source activity IDs")
    users = json.loads(postgres(args.container, """SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT id,full_name,citizen_id,unit_code FROM user_rh) x;"""))
    by_id = {int(u["id"]): u for u in users}
    incoming = []
    for row in rows:
        user = by_id.get(int(row["medic_user_id"])) if row["medic_user_id"] is not None else None
        citizen = normalized(row["medic_citizen_id"])
        name = normalized(row["current_medic_name"])
        same_user = (user and normalized(user["unit_code"]) == normalized(row["unit_code"])
            and ((citizen and citizen == normalized(user["citizen_id"]))
                 or (not citizen and name and name == normalized(user["full_name"]))))
        incoming.append({"source_id": int(row["id"]), "activity_type": row["activity_type"],
                         "medic_user_id": int(user["id"]) if same_user else None,
                         "medic_name": row["medic_name"], "description": row["description"],
                         "created_at_local": row["created_at"], "unit_code": row["unit_code"]})
    payload = json.dumps(incoming, ensure_ascii=True).replace("'", "''")
    finish = "COMMIT" if args.apply else "ROLLBACK"
    result = postgres(args.container, f"""SET standard_conforming_strings=on;
        BEGIN;
        SELECT pg_advisory_xact_lock(1804202620) IS NOT NULL;
        CREATE TEMP TABLE incoming ON COMMIT DROP AS
          SELECT *, created_at_local AT TIME ZONE 'Asia/Jakarta' AS created_at
          FROM jsonb_to_recordset('{payload}'::jsonb) AS x(source_id bigint,activity_type text,
            medic_user_id bigint,medic_name text,description text,created_at_local timestamp,unit_code text);
        CREATE TEMP TABLE matched ON COMMIT DROP AS
          WITH source_rows AS (
            SELECT i.*,row_number() OVER (PARTITION BY activity_type,medic_user_id,medic_name,description,created_at,unit_code
              ORDER BY source_id) AS occurrence
            FROM incoming i WHERE NOT EXISTS
              (SELECT 1 FROM farmasi_activity_history a WHERE a.ems2_source_id=i.source_id)
          ), target_rows AS (
            SELECT a.*,row_number() OVER (PARTITION BY activity_type,medic_user_id,medic_name,description,created_at,unit_code
              ORDER BY id) AS occurrence
            FROM farmasi_activity_history a WHERE ems2_source_id IS NULL
          ) SELECT i.source_id,a.id FROM source_rows i JOIN target_rows a
            ON a.activity_type=i.activity_type AND a.medic_user_id IS NOT DISTINCT FROM i.medic_user_id
            AND a.medic_name=i.medic_name AND a.description=i.description
            AND a.created_at IS NOT DISTINCT FROM i.created_at AND a.unit_code=i.unit_code
            AND a.occurrence=i.occurrence;
        WITH linked AS (
          UPDATE farmasi_activities a SET ems2_source_id=m.source_id FROM matched m
          WHERE a.id=m.id RETURNING a.id
        ) SELECT 'linked=' || count(*) FROM linked;
        WITH linked AS (
          UPDATE farmasi_activities_archive a SET ems2_source_id=m.source_id FROM matched m
          WHERE a.id=m.id RETURNING a.id
        ) SELECT 'archive_linked=' || count(*) FROM linked;
        WITH inserted AS (
          INSERT INTO farmasi_activities (ems2_source_id,activity_type,medic_user_id,medic_name,description,created_at,unit_code)
          SELECT source_id,activity_type,medic_user_id,medic_name,description,created_at,unit_code FROM incoming i
          WHERE NOT EXISTS (SELECT 1 FROM farmasi_activity_history a WHERE a.ems2_source_id=i.source_id)
          RETURNING id
        ) SELECT 'inserted=' || count(*) FROM inserted;
        SELECT 'covered=' || count(*) FROM incoming i JOIN farmasi_activity_history a ON a.ems2_source_id=i.source_id;
        SELECT 'different=' || count(*) FROM incoming i JOIN farmasi_activity_history a ON a.ems2_source_id=i.source_id
          WHERE (a.activity_type,a.medic_user_id,a.medic_name,a.description,a.created_at,a.unit_code)
            IS DISTINCT FROM (i.activity_type,i.medic_user_id,i.medic_name,i.description,i.created_at,i.unit_code);
        DO $$ BEGIN
          IF EXISTS (SELECT 1 FROM incoming i LEFT JOIN farmasi_activity_history a ON a.ems2_source_id=i.source_id
            WHERE a.id IS NULL OR (a.activity_type,a.medic_user_id,a.medic_name,a.description,a.created_at,a.unit_code)
              IS DISTINCT FROM (i.activity_type,i.medic_user_id,i.medic_name,i.description,i.created_at,i.unit_code))
          THEN RAISE EXCEPTION 'Source activity differs from linked record'; END IF;
        END $$;
        {finish};""")
    print(f"Source={len(incoming)} unlinked_medics={sum(r['medic_user_id'] is None for r in incoming)}")
    print(result.strip())
    print("Committed" if args.apply else "Dry run rolled back")


if __name__ == "__main__":
    main()

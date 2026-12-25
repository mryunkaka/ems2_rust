#!/usr/bin/env python3
"""Reconcile EMS2 Medical Center cache snapshots without overwriting local changes."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def validate(rows):
    ids, keys = set(), set()
    for row in rows:
        key = (row["provider"].strip().casefold(), row["hospital_code"].strip().casefold(),
               row["remote_record_id"].strip())
        payload = row["record_payload_json"]
        if (not all(key) or row["id"] in ids or key in keys
                or hashlib.sha256(payload.encode()).hexdigest() != row["payload_hash"]
                or str(json.loads(payload).get("id")) != key[2]
                or row["sync_state"] not in ("synced", "needs_review", "stale")):
            raise ValueError("Invalid or ambiguous source integration")
        ids.add(row["id"])
        keys.add(key)
    if not rows:
        raise ValueError("Empty source integrations")


def sql_for(rows, apply):
    validate(rows)
    encoded = json.dumps(rows, ensure_ascii=True, separators=(",", ":")).encode().hex()
    finish = "COMMIT" if apply else "ROLLBACK"
    fields = ("remote_event_at", "remote_created_at", "remote_updated_at", "patient_name",
              "record_payload_json", "payload_hash", "sync_state", "last_pulled_at", "last_error")

    def values(alias):
        return "ROW(" + ",".join(f"{alias}.{field}" for field in fields) + ")"

    assignments = ",".join(f"{field}=n.{field}" for field in fields)
    return f"""BEGIN;
      LOCK TABLE medical_record_integrations,ems2_medical_integration_source_snapshots IN SHARE ROW EXCLUSIVE MODE;
      CREATE TEMP TABLE incoming ON COMMIT DROP AS
        SELECT (value->>'id')::bigint AS source_id,lower(trim(value->>'provider')) AS provider,
          lower(trim(value->>'hospital_code')) AS hospital_code,trim(value->>'remote_record_id') AS remote_record_id,
          value AS data
        FROM jsonb_array_elements(convert_from(decode('{encoded}','hex'),'UTF8')::jsonb);
      DO $body$ BEGIN
        IF EXISTS (SELECT 1 FROM incoming i JOIN ems2_medical_integration_source_snapshots s USING(source_id)
          WHERE (i.provider,i.hospital_code,i.remote_record_id) IS DISTINCT FROM
            (s.provider,s.hospital_code,s.remote_record_id))
        THEN RAISE EXCEPTION 'Source integration identity changed'; END IF;
      END $body$;
      SELECT 'missing=' || count(*) FROM incoming i WHERE NOT EXISTS (
        SELECT 1 FROM medical_record_integrations m WHERE lower(trim(m.provider))=i.provider
          AND lower(trim(m.hospital_code))=i.hospital_code AND trim(m.remote_record_id)=i.remote_record_id);
      CREATE TEMP TABLE decisions ON COMMIT DROP AS
        SELECT i.source_id, m.id AS local_id,
          CASE WHEN {values("n")} IS NOT DISTINCT FROM {values("b")} THEN 'source_unchanged'
            WHEN m.id IS NULL THEN 'local_missing'
            WHEN {values("m")} IS NOT DISTINCT FROM {values("n")} THEN 'already_equal'
            WHEN {values("m")} IS NOT DISTINCT FROM {values("b")} THEN 'update'
            ELSE 'conflict' END AS decision
        FROM incoming i JOIN ems2_medical_integration_source_snapshots s USING(source_id)
        CROSS JOIN LATERAL jsonb_populate_record(NULL::medical_record_integrations,s.source_data) b
        CROSS JOIN LATERAL jsonb_populate_record(NULL::medical_record_integrations,i.data) n
        LEFT JOIN medical_record_integrations m ON lower(trim(m.provider))=i.provider
          AND lower(trim(m.hospital_code))=i.hospital_code AND trim(m.remote_record_id)=i.remote_record_id;
      SELECT decision || '=' || count(*) FROM decisions GROUP BY decision ORDER BY decision;
      {'''WITH restored AS (
        INSERT INTO medical_record_integrations
          (provider,hospital_code,remote_record_id,remote_event_at,remote_created_at,remote_updated_at,
           patient_name,record_payload_json,payload_hash,sync_state,last_pulled_at,last_error,created_at,updated_at)
        SELECT i.provider,i.hospital_code,i.remote_record_id,(data->>'remote_event_at')::timestamp,
          (data->>'remote_created_at')::timestamp,(data->>'remote_updated_at')::timestamp,
          data->>'patient_name',data->>'record_payload_json',data->>'payload_hash',data->>'sync_state',
          (data->>'last_pulled_at')::timestamp,data->>'last_error',
          coalesce((data->>'created_at')::timestamp,CURRENT_TIMESTAMP),
          coalesce((data->>'updated_at')::timestamp,CURRENT_TIMESTAMP)
        FROM incoming i WHERE NOT EXISTS (SELECT 1 FROM ems2_medical_integration_source_snapshots s
          WHERE s.source_id=i.source_id) AND NOT EXISTS (
          SELECT 1 FROM medical_record_integrations m WHERE lower(trim(m.provider))=i.provider
            AND lower(trim(m.hospital_code))=i.hospital_code AND trim(m.remote_record_id)=i.remote_record_id)
        ON CONFLICT (provider,hospital_code,remote_record_id) DO NOTHING RETURNING id
      ) SELECT 'restored=' || count(*) FROM restored;
      UPDATE medical_record_integrations m SET {assignments}
        FROM decisions d JOIN incoming i USING(source_id)
        CROSS JOIN LATERAL jsonb_populate_record(NULL::medical_record_integrations,i.data) n
        WHERE d.local_id=m.id AND d.decision='update';
      INSERT INTO ems2_medical_integration_source_snapshots
        (source_id,provider,hospital_code,remote_record_id,source_data)
      SELECT i.source_id,i.provider,i.hospital_code,i.remote_record_id,i.data FROM incoming i
      LEFT JOIN decisions d USING(source_id)
      WHERE d.decision IS NULL OR d.decision IN ('update','already_equal','source_unchanged')
      ON CONFLICT (source_id) DO UPDATE SET source_data=EXCLUDED.source_data,captured_at=CURRENT_TIMESTAMP
      WHERE ems2_medical_integration_source_snapshots.source_data IS DISTINCT FROM EXCLUDED.source_data;'''
      if apply else '' }
      {finish};""".replace("{assignments}", assignments)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    rows = json.loads(subprocess.check_output(
        ["php", str(ROOT / "scripts/audit-ems2-medical-integrations.php")], text=True))
    command = ["docker", "exec", "-i", args.container, "sh", "-c",
               'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq']
    result = subprocess.run(command, input=sql_for(rows, args.apply), text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError("Medical integration synchronization failed; transaction rolled back")
    print(result.stdout.strip(), "committed" if args.apply else "dry run")


if __name__ == "__main__":
    main()

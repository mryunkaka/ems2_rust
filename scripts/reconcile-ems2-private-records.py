#!/usr/bin/env python3
"""Reconcile clinical fields for linked private records, preserving local edits."""
import argparse
import collections
import json
import os
from pathlib import Path
import subprocess

from ems2_clinical_fields import FIELDS

CLINICAL = ("patient_occupation", "patient_dob", "patient_phone", "patient_gender",
            "patient_address", "patient_status", "medical_result_html", "operasi_type", "jenis_operasi", *FIELDS)
IDENTITY = ("record_code", "patient_name", "patient_citizen_id")


def reconcile(container, records, apply=False, assistants=(), images=()):
    teams, attachments = collections.defaultdict(list), collections.defaultdict(list)
    for row in assistants:
        teams[int(row["medical_record_id"])].append([row["assistant_user_id"], row["sort_order"]])
    for row in images:
        attachments[int(row["medical_record_id"])].append([row["file_path"], row["sort_order"]])
    rows = []
    for row in records:
        item = {key: row.get(key) for key in (*IDENTITY, *CLINICAL, "id")}
        item["_team"] = [row.get("doctor_id"), row.get("assistant_id"), row.get("created_by"), teams[int(row["id"])]]
        item["_attachments"] = [row.get("ktp_file_path"), row.get("mri_file_path"),
                                row.get("visum_letter_file_path"), attachments[int(row["id"])]]
        rows.append(item)
    payload = json.dumps(rows, ensure_ascii=True).replace("'", "''")
    fields = ",".join("'" + field + "'" for field in CLINICAL)
    sql = f"""SET standard_conforming_strings=on; BEGIN;
      SELECT pg_advisory_xact_lock(837222);
      CREATE TEMP TABLE results (initialized integer, updated integer, conflicts integer) ON COMMIT DROP;
      CREATE TEMP TABLE incoming_private_records ON COMMIT DROP AS
        SELECT value FROM jsonb_array_elements('{payload}'::jsonb);
      DO $body$
      DECLARE item jsonb; local_row jsonb; hashes jsonb; next_hashes jsonb; field text;
        source_hash text; local_hash text; old_hash text; local_id integer; prior text[]; conflicts text[];
        initialized integer := 0; updated integer := 0; conflict_count integer := 0; changed boolean;
      BEGIN
        FOR item IN SELECT value FROM incoming_private_records LOOP
          SELECT local_record_id,source_hashes,conflict_fields INTO local_id,hashes,prior
            FROM ems2_private_record_links WHERE source_id=(item->>'id')::integer FOR UPDATE;
          IF NOT FOUND OR local_id IS NULL THEN CONTINUE; END IF;
          SELECT to_jsonb(r) INTO local_row FROM medical_records r
            WHERE id=local_id AND visibility_scope='forensic_private' FOR UPDATE;
          IF NOT FOUND THEN CONTINUE; END IF;
          IF local_row->'record_code' IS DISTINCT FROM item->'record_code'
            OR local_row->'patient_name' IS DISTINCT FROM item->'patient_name'
            OR local_row->'patient_citizen_id' IS DISTINCT FROM item->'patient_citizen_id' THEN
            UPDATE ems2_private_record_links SET conflict_fields=ARRAY['identity'] WHERE source_id=(item->>'id')::integer;
            conflict_count := conflict_count + 1;
            CONTINUE;
          END IF;
          next_hashes := coalesce(hashes,'{{}}'::jsonb);
          conflicts := '{{}}'; changed := false;
          FOREACH field IN ARRAY ARRAY[{fields}] LOOP
            source_hash := encode(sha256(convert_to(coalesce((item->field)::text,'null'),'UTF8')),'hex');
            local_hash := encode(sha256(convert_to(coalesce((local_row->field)::text,'null'),'UTF8')),'hex');
            old_hash := hashes->>field;
            IF old_hash IS NULL THEN
              next_hashes := jsonb_set(next_hashes,ARRAY[field],to_jsonb(source_hash));
              IF local_hash <> source_hash THEN conflicts := array_append(conflicts,field); END IF;
            ELSIF local_hash = source_hash THEN
              next_hashes := jsonb_set(next_hashes,ARRAY[field],to_jsonb(source_hash));
            ELSIF source_hash = old_hash THEN
              IF field = ANY(prior) THEN conflicts := array_append(conflicts,field); END IF;
            ELSIF local_hash = old_hash THEN
              BEGIN
                EXECUTE format('UPDATE medical_records SET %I=(jsonb_populate_record(NULL::medical_records,$1)).%I,updated_at=CURRENT_TIMESTAMP WHERE id=$2',field,field)
                  USING jsonb_build_object(field,item->field),local_id;
                next_hashes := jsonb_set(next_hashes,ARRAY[field],to_jsonb(source_hash));
                changed := true;
              EXCEPTION WHEN data_exception OR integrity_constraint_violation THEN
                conflicts := array_append(conflicts,field);
              END;
            ELSE
              conflicts := array_append(conflicts,field);
            END IF;
          END LOOP;
          FOREACH field IN ARRAY ARRAY['_team','_attachments'] LOOP
            source_hash := encode(sha256(convert_to(coalesce((item->field)::text,'null'),'UTF8')),'hex');
            old_hash := hashes->>field;
            IF old_hash IS NULL THEN
              next_hashes := jsonb_set(next_hashes,ARRAY[field],to_jsonb(source_hash));
            ELSIF source_hash <> old_hash THEN
              conflicts := array_append(conflicts,field);
            END IF;
          END LOOP;
          IF hashes IS NULL THEN initialized := initialized + 1; END IF;
          IF changed THEN updated := updated + 1; END IF;
          IF cardinality(conflicts)>0 THEN conflict_count := conflict_count + 1; END IF;
          UPDATE ems2_private_record_links SET source_hashes=next_hashes,conflict_fields=conflicts
            WHERE source_id=(item->>'id')::integer;
        END LOOP;
        INSERT INTO results VALUES (initialized,updated,conflict_count);
      END $body$;
      SELECT row_to_json(results) FROM results;
      {'COMMIT' if apply else 'ROLLBACK'};"""
    result = subprocess.run(["docker", "exec", "-i", container, "sh", "-c",
        'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=sql, text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError("Private record reconciliation failed; transaction rolled back")
    return json.loads(next(line for line in result.stdout.splitlines() if line.startswith("{")))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    source = json.loads(subprocess.check_output(
        ["php", str(Path(__file__).with_name("export-ems2-private-records.php"))], text=True))
    print(reconcile(args.container, source["records"], args.apply, source["assistants"], source["images"]))
    print("Committed" if args.apply else "Dry run rolled back")


if __name__ == "__main__":
    main()

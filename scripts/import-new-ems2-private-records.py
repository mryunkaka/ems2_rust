#!/usr/bin/env python3
"""Import unambiguous private records without changing existing clinical records."""
import argparse
import collections
import json
import os
from pathlib import Path
import subprocess

from ems2_clinical_fields import FIELDS


def normalized(value):
    return " ".join((value or "").casefold().split())


def user_mapping(source, local):
    candidates = collections.defaultdict(list)
    for user in local:
        key = (normalized(user["full_name"]), normalized(user["citizen_id"]),
               normalized(user["unit_code"] or "roxwood"))
        candidates[key].append(user["id"])
    result = {}
    for user in source:
        key = (normalized(user["full_name"]), normalized(user["citizen_id"]),
               normalized(user["unit_code"] or "roxwood"))
        if key[0] and len(candidates[key]) == 1:
            result[int(user["id"])] = candidates[key][0]
    return result


def prepare(source, local_users, linked):
    mapping = user_mapping(source["users"], local_users)
    assistants = collections.defaultdict(list)
    for row in source["assistants"]:
        assistants[int(row["medical_record_id"])].append(int(row["assistant_user_id"]))
    images = collections.defaultdict(list)
    for row in source["images"]:
        images[int(row["medical_record_id"])].append({
            "file_path": row["file_path"], "sort_order": row["sort_order"]})
    pending, skipped = [], collections.Counter()
    fields = ("record_code", "patient_name", "patient_citizen_id", "patient_occupation",
              "patient_dob", "patient_phone", "patient_gender", "patient_address", "patient_status",
              "medical_result_html", "operasi_type", "jenis_operasi", "created_at", "updated_at", *FIELDS)
    for record in source["records"]:
        source_id = int(record["id"])
        if source_id in linked:
            skipped["linked"] += 1
            continue
        if not all(record.get(k) for k in ("record_code", "patient_name", "patient_citizen_id", "medical_result_html")):
            skipped["identity_or_report"] += 1
            continue
        if record.get("operasi_type") not in ("major", "minor"):
            skipped["operation"] += 1
            continue
        paths = [record.get(k) for k in ("ktp_file_path", "mri_file_path", "visum_letter_file_path")]
        paths.extend(image["file_path"] for image in images[source_id])
        if any(path and (not path.startswith("storage/") or ".." in path) for path in paths):
            skipped["invalid_attachment_reference"] += 1
            continue
        refs = [record.get(k) for k in ("doctor_id", "assistant_id", "created_by")] + assistants[source_id]
        if any(ref is not None and int(ref) not in mapping for ref in refs):
            skipped["unresolved_staff"] += 1
            continue
        item = {key: record.get(key) for key in fields}
        item.update(source_id=source_id, source_provider="ems2", source_hospital="forensic",
                    remote_record_id=str(source_id), visibility_scope="forensic_private",
                    doctor_id=mapping.get(int(record["doctor_id"])) if record.get("doctor_id") is not None else None,
                    assistant_id=mapping.get(int(record["assistant_id"])) if record.get("assistant_id") is not None else None,
                    created_by=mapping.get(int(record["created_by"])) if record.get("created_by") is not None else None,
                    assistants=[mapping[i] for i in assistants[source_id]], images=images[source_id],
                    ktp_file_path=record.get("ktp_file_path"), mri_file_path=record.get("mri_file_path"),
                    visum_letter_file_path=record.get("visum_letter_file_path"))
        pending.append(item)
    return pending, skipped


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    source = json.loads(subprocess.check_output(
        ["php", str(Path(__file__).with_name("export-ems2-private-records.php"))], text=True))
    command = ["docker", "exec", "-i", args.container, "sh", "-c",
               'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq']

    def query(sql):
        result = subprocess.run(command, input=sql, text=True, capture_output=True)
        if result.returncode:
            raise RuntimeError("Private record import failed; transaction rolled back")
        return result.stdout.strip()

    users = json.loads(query("SELECT coalesce(json_agg(x),'[]') FROM (SELECT id,full_name,citizen_id,unit_code FROM user_rh) x;"))
    linked = set(map(int, json.loads(query("SELECT coalesce(json_agg(source_id),'[]') FROM ems2_private_record_links;"))))
    pending, skipped = prepare(source, users, linked)
    print("Ready", len(pending), "skipped", dict(skipped))
    if not pending:
        return
    import_records(command, pending, args.apply)


def import_records(command, pending, apply):
    payload = json.dumps(pending, ensure_ascii=True).replace("'", "''")
    columns = ("record_code", "patient_name", "patient_citizen_id", "patient_occupation", "patient_dob",
               "patient_phone", "patient_gender", "patient_address", "patient_status", "medical_result_html",
               "operasi_type", "jenis_operasi", "created_at", "updated_at", *FIELDS,
               "source_provider", "source_hospital", "remote_record_id", "visibility_scope",
               "doctor_id", "assistant_id", "created_by", "ktp_file_path", "mri_file_path", "visum_letter_file_path")
    names = ",".join(columns)
    values = ",".join("r." + name for name in columns)
    sql = f"""SET standard_conforming_strings=on; BEGIN;
      SELECT pg_advisory_xact_lock(837221);
      CREATE TEMP TABLE incoming_private_records ON COMMIT DROP AS
        SELECT value FROM jsonb_array_elements('{payload}'::jsonb);
      DO $body$
      DECLARE item jsonb; local_id integer; inserted integer := 0; conflicts integer := 0;
      BEGIN
        FOR item IN SELECT value FROM incoming_private_records LOOP
          IF EXISTS (SELECT 1 FROM ems2_private_record_links WHERE source_id=(item->>'source_id')::integer) THEN
            CONTINUE;
          END IF;
          BEGIN
            local_id := NULL;
            INSERT INTO medical_records ({names})
              SELECT {values} FROM jsonb_populate_record(NULL::medical_records,item) r
              ON CONFLICT DO NOTHING RETURNING id INTO local_id;
            IF local_id IS NULL THEN
              conflicts := conflicts + 1;
              CONTINUE;
            END IF;
            INSERT INTO medical_record_assistants(medical_record_id,assistant_user_id,sort_order)
              SELECT local_id,value::integer,ordinality::integer
              FROM jsonb_array_elements_text(item->'assistants') WITH ORDINALITY;
            INSERT INTO medical_record_supporting_images(medical_record_id,file_path,sort_order)
              SELECT local_id,value->>'file_path',(value->>'sort_order')::integer
              FROM jsonb_array_elements(item->'images');
            INSERT INTO ems2_private_record_links(source_id,local_record_id)
              VALUES ((item->>'source_id')::integer,local_id);
            inserted := inserted + 1;
          EXCEPTION WHEN data_exception OR integrity_constraint_violation THEN
            conflicts := conflicts + 1;
          END;
        END LOOP;
        RAISE NOTICE 'inserted=%, conflicts=%',inserted,conflicts;
      END $body$;
      {'COMMIT' if apply else 'ROLLBACK'};"""
    result = subprocess.run(command, input=sql, text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError("Private record import failed; transaction rolled back")
    for line in result.stderr.splitlines():
        if line.startswith("NOTICE:  inserted="):
            print(line.removeprefix("NOTICE:  "))
    print("Committed" if apply else "Dry run rolled back")


if __name__ == "__main__":
    main()

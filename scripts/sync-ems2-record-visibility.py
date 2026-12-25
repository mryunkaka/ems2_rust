#!/usr/bin/env python3
"""Quarantine imported records when their source is no longer standard."""
import argparse
import collections
import hashlib
import json
import os
from pathlib import Path
import subprocess

from ems2_record_identity import normalized_citizen


def same_patient(record, source):
    name = record["patient_name"]
    if name != source["patient_name"]:
        return False
    local_id, source_id = record["patient_citizen_id"], source["patient_citizen_id"]
    if local_id == source_id:
        return True
    return (str(name or "").strip() not in ("", "-", "—")
            and normalized_citizen(local_id) == normalized_citizen(source_id) == "")


def plan(records, source):
    by_id = {str(row["id"]): row for row in source}
    if len(by_id) != len(source):
        raise ValueError("Duplicate source IDs")
    changes = []
    for record in records:
        row = by_id.get(record["remote_record_id"])
        reason = ("missing_source" if not row else
                  "scope_changed" if row["scope"] != "standard" else
                  "unit_changed" if row["unit"] != record["source_hospital"] else
                  "code_changed" if row["record_code"] != record["record_code"] else
                  "local_unit_changed" if record.get("baseline_link") and
                  record["local_unit"] != record["source_hospital"] else
                  "patient_changed" if "patient_name" in record and
                  not same_patient(record, row) else None)
        scope = "source_archived" if reason else "standard"
        if scope != record["visibility_scope"]:
            changes.append({**record, "new_scope": scope, "reason": reason or "source_restored"})
    return changes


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
        return subprocess.check_output(command, input=sql, text=True)

    records = json.loads(query("""SELECT coalesce(json_agg(x),'[]') FROM (
        SELECT r.id,r.remote_record_id,r.source_hospital,r.record_code,r.visibility_scope,false AS baseline_link,
          r.patient_name,r.patient_citizen_id,r.source_hospital AS local_unit FROM medical_records r
        WHERE r.source_provider='ems2' AND r.source_hospital IN ('roxwood','alta')
          AND r.visibility_scope IN ('standard','source_archived') AND r.remote_record_id ~ '^[1-9][0-9]*$'
        UNION ALL
        SELECT r.id,l.source_id::text,l.unit_code,r.record_code,r.visibility_scope,true,
          r.patient_name,r.patient_citizen_id,lower(coalesce(d.unit_code,c.unit_code,'roxwood')) FROM ems2_record_baseline_links l
          JOIN medical_records r ON r.id=l.medical_record_id
          LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by
        WHERE r.source_provider IS NULL AND r.visibility_scope IN ('standard','source_archived')
          AND l.unit_code IN ('roxwood','alta')
    ) x;"""))
    if not records:
        print("Tidak ada rekam impor untuk diperiksa.")
        return
    ids = sorted({int(r["remote_record_id"]) for r in records})
    source = json.loads(subprocess.check_output(
        ["php", str(Path(__file__).with_name("export-ems2-record-visibility.php"))],
        input=json.dumps(ids), text=True))
    changes = plan(records, source)
    print("Perubahan cakupan", dict(collections.Counter(r["reason"] for r in changes)))
    if not args.apply or not changes:
        return
    print(apply_changes(query, changes).strip())


def apply_changes(query, changes):
    updates = []
    for change in changes:
        row = {key: change.get(key) for key in ("id", "remote_record_id", "source_hospital", "record_code",
               "visibility_scope", "new_scope", "reason", "baseline_link")}
        identity = (change.get("patient_name") or "") + "\x1f" + (change.get("patient_citizen_id") or "")
        row["identity_hash"] = hashlib.md5(identity.encode()).hexdigest()
        updates.append(row)
    payload = json.dumps(updates, ensure_ascii=True).replace("'", "''")
    return query(f"""SET standard_conforming_strings=on; BEGIN;
      SELECT pg_advisory_xact_lock(837220);
      WITH incoming AS (
        SELECT * FROM jsonb_to_recordset('{payload}'::jsonb) AS x(id integer,remote_record_id text,
          source_hospital text,record_code text,visibility_scope text,new_scope text,reason text,
          baseline_link boolean,identity_hash text)
      ), updated AS (
        UPDATE medical_records r SET visibility_scope=i.new_scope FROM incoming i
        WHERE r.id=i.id AND (
          (NOT coalesce(i.baseline_link,false) AND r.source_provider='ems2'
            AND r.remote_record_id=i.remote_record_id AND r.source_hospital=i.source_hospital)
          OR (i.baseline_link AND r.source_provider IS NULL
            AND EXISTS (SELECT 1 FROM ems2_record_baseline_links l WHERE l.medical_record_id=r.id
              AND l.unit_code=i.source_hospital AND l.source_id::text=i.remote_record_id)))
          AND md5(coalesce(r.patient_name,'') || chr(31) || coalesce(r.patient_citizen_id,''))=i.identity_hash
          AND r.record_code IS NOT DISTINCT FROM i.record_code
          AND r.visibility_scope=i.visibility_scope
          AND i.new_scope IN ('standard','source_archived')
        RETURNING r.id,i.remote_record_id,i.source_hospital,i.visibility_scope,i.new_scope,i.reason
      ), audited AS (
        INSERT INTO ems2_record_visibility_audits
          (medical_record_id,source_id,unit_code,previous_scope,new_scope,reason)
        SELECT id,remote_record_id,source_hospital,visibility_scope,new_scope,reason FROM updated
        RETURNING id
      ) SELECT 'updated=' || count(*) FROM audited;
      COMMIT;""")


if __name__ == "__main__":
    main()

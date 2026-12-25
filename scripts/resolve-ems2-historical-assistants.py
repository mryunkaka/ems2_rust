#!/usr/bin/env python3
"""Link corroborated historical assistants while retaining their original snapshots."""
import argparse
from collections import Counter
import json
import os
from pathlib import Path
import subprocess
import sys

from ems2_staff_identity import medic_links, normalized
from ems2_record_identity import normalized_citizen

ROOT = Path(__file__).resolve().parents[1]
USER_FIELDS = ["id", "full_name", "citizen_id", "unit_code", "kode_nomor_induk_rs",
               "tanggal_masuk", "tanggal_lahir_ic", "no_hp_ic"]
RECORD_FIELDS = ["id", "record_code", "patient_name", "patient_citizen_id", "visibility_scope"]


def postgres(container, sql):
    result = subprocess.run(["docker", "exec", "-i", container, "sh", "-c",
        'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=sql, text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError("PostgreSQL operation failed; transaction rolled back")
    return result.stdout.strip()


def plan(source, users, records, historical):
    mapping = medic_links(source["user_rh"], users)
    source_users = {r["id"]: r for r in source["user_rh"]}
    source_records = {r["id"]: r for r in source["medical_records"]
                      if (r["visibility_scope"] or "standard") == "standard"}
    by_clinical = {}
    for record in records:
        key = clinical_key(record)
        by_clinical.setdefault(key, []).append(record)
    by_pair = {}
    for row in historical:
        by_pair.setdefault(row["medical_record_id"], []).append(row)
    user_by_id = {r["id"]: r for r in users}
    actions = {}
    for link in source["medical_record_assistants"]:
        record = source_records.get(link["medical_record_id"])
        user = source_users.get(link["assistant_user_id"])
        if not record or not user or user["id"] not in mapping:
            continue
        matches = by_clinical.get(clinical_key(record), [])
        if len(matches) != 1:
            continue
        local = matches[0]
        uid = mapping[user["id"]]
        if normalized(user["full_name"]) != normalized(user_by_id[uid]["full_name"]):
            continue
        for snapshot in by_pair.get(local["id"], []):
            if snapshot["resolved_user_id"] is not None:
                continue
            if normalized(snapshot["full_name"]) != normalized(user["full_name"]):
                continue
            if normalized_citizen(snapshot["citizen_id"]).casefold() != normalized_citizen(user["citizen_id"]).casefold():
                continue
            actions[snapshot["id"]] = {
                "snapshot_id": snapshot["id"], "record_id": local["id"], "user_id": uid,
                "snapshot_hash": snapshot["fingerprint"], "record_hash": local["fingerprint"],
                "user_hash": user_by_id[uid]["fingerprint"], "sort_order": snapshot["sort_order"],
            }
    pairs = Counter((a["record_id"], a["user_id"]) for a in actions.values())
    return [a for a in actions.values() if pairs[a["record_id"], a["user_id"]] == 1]


def clinical_key(record):
    citizen = (record["patient_citizen_id"] or "").strip()
    return record["record_code"], record["patient_name"], "" if citizen in ("-", "—") else citizen


def apply(container, actions, commit):
    if not actions:
        return
    payload = json.dumps(actions, ensure_ascii=True).replace("'", "''")
    result = postgres(container, f"""SET standard_conforming_strings=on; BEGIN;
      LOCK TABLE medical_record_assistants, medical_record_unlinked_assistants IN SHARE ROW EXCLUSIVE MODE;
      CREATE TEMP TABLE incoming ON COMMIT DROP AS SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
        AS x(snapshot_id bigint,record_id integer,user_id integer,snapshot_hash text,record_hash text,
             user_hash text,sort_order integer);
      SELECT r.id FROM medical_records r JOIN incoming i ON i.record_id=r.id FOR UPDATE OF r;
      SELECT u.id FROM user_rh u JOIN incoming i ON i.user_id=u.id FOR UPDATE OF u;
      CREATE TEMP TABLE verified ON COMMIT DROP AS
        SELECT i.* FROM incoming i JOIN medical_records r ON r.id=i.record_id
        JOIN user_rh u ON u.id=i.user_id
        JOIN medical_record_unlinked_assistants h ON h.id=i.snapshot_id AND h.medical_record_id=r.id
        WHERE h.resolved_user_id IS NULL AND coalesce(r.visibility_scope,'standard')='standard'
          AND md5(to_jsonb(r)::text)=i.record_hash AND md5(to_jsonb(u)::text)=i.user_hash
          AND md5(to_jsonb(h)::text)=i.snapshot_hash;
      INSERT INTO medical_record_assistants(medical_record_id,assistant_user_id,sort_order,ems2_verified)
        SELECT record_id,user_id,sort_order,true FROM verified v
        WHERE NOT EXISTS (SELECT 1 FROM medical_record_assistants a
          WHERE a.medical_record_id=v.record_id AND a.assistant_user_id=v.user_id);
      WITH marked AS (UPDATE medical_record_unlinked_assistants h SET resolved_user_id=v.user_id
        FROM verified v WHERE h.id=v.snapshot_id AND EXISTS (
          SELECT 1 FROM medical_record_assistants a WHERE a.medical_record_id=v.record_id
            AND a.assistant_user_id=v.user_id) RETURNING h.id) SELECT count(*) FROM marked;
      {'COMMIT' if commit else 'ROLLBACK'};""")
    count = next((int(line) for line in reversed(result.splitlines()) if line.isdigit()), 0)
    print(("Committed" if commit else "Rollback test") + f" resolved snapshots: {count}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--apply", action="store_true")
    mode.add_argument("--check", action="store_true")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    fields = {"user_rh": USER_FIELDS, "medical_records": RECORD_FIELDS,
              "medical_record_assistants": ["id", "medical_record_id", "assistant_user_id", "sort_order"]}
    source = json.loads(subprocess.check_output(
        ["php", str(ROOT / "scripts/audit-ems2-core-data.php"), json.dumps(fields)], text=True))
    def rows(sql):
        return json.loads(postgres(args.container, f"SELECT coalesce(json_agg(x),'[]') FROM ({sql}) x;"))
    users = rows("SELECT " + ",".join(USER_FIELDS) + ",md5(to_jsonb(u)::text) AS fingerprint FROM user_rh u")
    records = rows("SELECT " + ",".join(RECORD_FIELDS) + ",md5(to_jsonb(r)::text) AS fingerprint FROM medical_records r")
    history = rows("SELECT h.*,md5(to_jsonb(h)::text) AS fingerprint FROM medical_record_unlinked_assistants h")
    actions = plan(source, users, records, history)
    print(f"Verified historical snapshots to resolve: {len(actions)}")
    if args.apply or args.check:
        apply(args.container, actions, args.apply)


if __name__ == "__main__":
    main()

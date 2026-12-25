#!/usr/bin/env python3
"""Audit and optionally restore verified EMS2 medical-record assistant links."""
import argparse
import collections
import json
import os
from pathlib import Path
import re
import subprocess


def normalize(value):
    return " ".join((value or "").casefold().split())


def medical_name(value):
    name = re.sub(r"^(?:drg?\.?|prof\.?|ir\.?)\s+", "", normalize(value))
    return re.sub(r"(?:\s*,?\s*(?:a\.\s*md\s*kep\.?|s\.\s*ked\.?|sp\.\s*[\w.-]+))+$", "", name).strip(" ,")


def patient_matches(record, local):
    if (not record["record_code"] or record["record_code"] != local["record_code"]
            or record["patient"][0] != local["patient_name"]):
        return False
    source_citizen = record["patient"][1]
    if source_citizen == local["patient_citizen_id"]:
        return True
    patient = record["patient"]
    return (not normalize(source_citizen) and bool(normalize(local["patient_citizen_id"]))
            and local["source_provider"] == "ems2"
            and str(local["remote_record_id"]) == str(record["id"])
            and len(patient) > 3
            and all(normalize(source) and normalize(source) == normalize(target)
                    for source, target in (
                        (patient[2], local.get("patient_dob")),
                        (patient[3], local.get("patient_gender")),
                        (record.get("created_at"), local.get("created_at")))))


def postgres(sql, container):
    result = subprocess.run(
        ["docker", "exec", "-i", container, "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=sql, text=True, capture_output=True,
    )
    if result.returncode:
        raise RuntimeError("PostgreSQL query failed; sensitive output suppressed")
    return result.stdout.strip()


def plan(source, target, users):
    by_citizen = collections.defaultdict(list)
    for user in users:
        if normalize(user["citizen_id"]):
            by_citizen[normalize(user["citizen_id"])].append(user)
    by_source = collections.defaultdict(list)
    by_code = collections.defaultdict(list)
    for record in target:
        if record["source_provider"] == "ems2":
            by_source[str(record["remote_record_id"])].append(record)
        elif record.get("baseline_source_id") is not None:
            by_source[str(record["baseline_source_id"])].append(record)
        elif record["record_code"]:
            by_code[record["record_code"]].append(record)
    counts = collections.Counter()
    additions = []
    unlinked = []
    verified = []
    for record in source:
        matches = by_source[str(record["id"])] or by_code[record["record_code"]]
        if len(matches) != 1:
            counts["no_unique_import"] += 1
            continue
        local = matches[0]
        if not patient_matches(record, local):
            counts["identity_mismatch"] += 1
            continue
        evidence = {}
        if record["patient"][1] != local["patient_citizen_id"]:
            evidence = {"patient_dob": local["patient_dob"], "patient_gender": local["patient_gender"],
                        "record_created_at": local["created_at"]}
        counts["verified_records"] += 1
        for order, person in enumerate((p for p in record["team"] if p["role"] == "Asisten Operasi"), 1):
            citizen = normalize(person.get("citizen_id"))
            name = normalize(person.get("name"))
            candidates = by_citizen[citizen] if citizen else []
            if (local["source_provider"] == "medical_center" and len(candidates) == 1
                    and normalize(candidates[0]["citizen_id"])):
                verified.append({"record_id": local["id"], "user_id": candidates[0]["id"],
                                 "code": record["record_code"], "patient": record["patient"][0],
                                 "citizen": local["patient_citizen_id"],
                                 "assistant_citizen": normalize(candidates[0]["citizen_id"])})
            if any((citizen and citizen == normalize(value["citizen"]))
                     or (name and medical_name(name) == medical_name(value["name"]))
                     for value in local["unlinked"]):
                counts["existing_unlinked_assistants"] += 1
            elif len(candidates) == 1 and candidates[0]["id"] in local["assistants"]:
                counts["linked_assistants"] += 1
            elif len(candidates) != 1 or not normalize(candidates[0]["citizen_id"]):
                counts["unresolved_assistants"] += 1
                if (name and name not in ("-", "—") and
                        medical_name(name) not in {medical_name(n) for n in local.get("linked_names", [])}):
                    counts["missing_source_names"] += 1
                    unlinked.append({"record_id": local["id"], "order": order,
                                     **evidence,
                                     "source_id": str(record["id"]), "code": record["record_code"],
                                     "patient": record["patient"][0], "citizen": local["patient_citizen_id"],
                                     "name": person["name"].strip(), "assistant_citizen": person.get("citizen_id"),
                                     "baseline_source_id": local.get("baseline_source_id"),
                                     "source_provider": local["source_provider"]})
            else:
                user = candidates[0]
                counts["missing_verified_links"] += 1
                additions.append({"record_id": local["id"], "user_id": user["id"], "order": order,
                                  **evidence,
                                  "source_id": str(record["id"]), "code": record["record_code"],
                                  "patient": record["patient"][0], "citizen": local["patient_citizen_id"],
                                  "assistant_citizen": normalize(user["citizen_id"]),
                                  "baseline_source_id": local.get("baseline_source_id"),
                                  "source_provider": local["source_provider"]})
    return counts, additions, unlinked, verified


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--unit", choices=("all", "roxwood", "alta"), default="all")
    parser.add_argument("--apply", action="store_true")
    parser.add_argument("--check", action="store_true", help="Test writes in a rolled-back transaction")
    args = parser.parse_args()
    if args.apply and args.check:
        parser.error("Choose either --apply or --check")
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    for unit in (("roxwood", "alta") if args.unit == "all" else (args.unit,)):
        reconcile_unit(args, unit)


def reconcile_unit(args, unit):
    if unit not in ("roxwood", "alta"):
        raise ValueError("Invalid unit")
    exporter = Path(__file__).with_name("audit-ems2-source-medical-records.php")
    source = json.loads(subprocess.check_output(
        ["php", str(exporter)], text=True, env={**os.environ, "EMS2_UNIT_CODE": unit}))
    if not source:
        if unit == "roxwood":
            raise SystemExit("Ekspor Roxwood kosong; rekonsiliasi dihentikan")
        print(f"{unit}: tidak ada rekam sumber")
        return
    if len({record["id"] for record in source}) != len(source):
        raise SystemExit("ID sumber duplikat; rekonsiliasi dihentikan")
    print(f"{unit}:")
    target = json.loads(postgres(f"""SELECT coalesce(json_agg(x),'[]') FROM (
        SELECT r.id,r.source_provider,r.remote_record_id,r.record_code,r.patient_name,r.patient_citizen_id,
          r.patient_dob::text,r.patient_gender,r.created_at::text,
          (SELECT l.source_id FROM ems2_record_baseline_links l
           WHERE l.medical_record_id=r.id AND l.unit_code='{unit}') AS baseline_source_id,
          coalesce((SELECT json_agg(u.full_name) FROM medical_record_assistants a
                    JOIN user_rh u ON u.id=a.assistant_user_id
                    WHERE a.medical_record_id=r.id),'[]') AS linked_names,
          coalesce((SELECT json_agg(a.assistant_user_id) FROM medical_record_assistants a
                    WHERE a.medical_record_id=r.id),'[]') AS assistants,
          coalesce((SELECT json_agg(json_build_object('citizen',a.citizen_id,'name',a.full_name))
                    FROM medical_record_unlinked_assistants a
                    WHERE a.medical_record_id=r.id),'[]') AS unlinked
        FROM medical_records r
        LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by
        WHERE (r.source_provider IS NULL OR (r.source_provider IN ('ems2','medical_center') AND r.source_hospital='{unit}'))
        AND lower(coalesce(d.unit_code,c.unit_code,'roxwood'))='{unit}'
        AND coalesce(r.visibility_scope,'standard')='standard') x;""", args.container))
    users = json.loads(postgres(f"""SELECT coalesce(json_agg(x),'[]') FROM (
        SELECT id,citizen_id,full_name FROM user_rh WHERE lower(coalesce(unit_code,'roxwood'))='{unit}') x;""", args.container))
    counts, additions, unlinked, verified = plan(source, target, users)
    print(json.dumps(dict(counts), sort_keys=True))
    if not (args.apply or args.check) or not (additions or unlinked or verified):
        return
    additions = list({(a["record_id"], a["user_id"]): a for a in additions}.values())
    unlinked = list({(a["record_id"], normalize(a["name"])): a for a in unlinked}.values())
    payload = json.dumps(additions, ensure_ascii=True).replace("'", "''")
    names_payload = json.dumps(unlinked, ensure_ascii=True).replace("'", "''")
    verified_payload = json.dumps(verified, ensure_ascii=True).replace("'", "''")
    sql = f"""SET standard_conforming_strings=on; BEGIN;
    LOCK TABLE medical_record_assistants IN SHARE ROW EXCLUSIVE MODE;
    LOCK TABLE medical_record_unlinked_assistants IN SHARE ROW EXCLUSIVE MODE;
    WITH incoming AS (SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
      AS i(record_id integer,user_id integer,"order" integer,source_id text,code text,
           patient text,citizen text,assistant_citizen text,source_provider text,baseline_source_id bigint,
           patient_dob text,patient_gender text,record_created_at text)),
    inserted AS (
      INSERT INTO medical_record_assistants(medical_record_id,assistant_user_id,sort_order)
      SELECT r.id,u.id,i."order" FROM incoming i
      JOIN medical_records r ON r.id=i.record_id
        AND ((i.source_provider='ems2' AND r.source_provider='ems2'
              AND r.source_hospital='{unit}' AND r.remote_record_id=i.source_id)
             OR (i.source_provider='medical_center' AND r.source_provider='medical_center'
                 AND r.source_hospital='{unit}')
             OR (i.source_provider IS NULL AND r.source_provider IS NULL
                 AND (i.baseline_source_id IS NULL OR EXISTS (SELECT 1 FROM ems2_record_baseline_links l
                   WHERE l.medical_record_id=r.id AND l.unit_code='{unit}'
                     AND l.source_id=i.baseline_source_id AND l.source_id::text=i.source_id))))
        AND r.record_code=i.code AND r.patient_name=i.patient
        AND r.patient_citizen_id IS NOT DISTINCT FROM i.citizen
        AND (i.patient_dob IS NULL OR (r.patient_dob::text=i.patient_dob
             AND r.patient_gender=i.patient_gender AND r.created_at::text=i.record_created_at))
        AND coalesce(r.visibility_scope,'standard')='standard'
      LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by
      JOIN user_rh u ON u.id=i.user_id AND lower(coalesce(u.unit_code,'roxwood'))='{unit}'
        AND lower(trim(u.citizen_id))=i.assistant_citizen
      WHERE lower(coalesce(d.unit_code,c.unit_code,'roxwood'))='{unit}'
        AND (SELECT count(*) FROM user_rh other
             WHERE lower(coalesce(other.unit_code,'roxwood'))='{unit}'
               AND lower(trim(other.citizen_id))=i.assistant_citizen)=1
        AND NOT EXISTS (SELECT 1 FROM medical_record_assistants a
                        WHERE a.medical_record_id=r.id AND a.assistant_user_id=u.id)
        AND NOT EXISTS (SELECT 1 FROM medical_record_unlinked_assistants a
                        WHERE a.medical_record_id=r.id AND
                          (lower(trim(a.citizen_id))=i.assistant_citizen
                           OR lower(trim(a.full_name))=lower(trim(u.full_name))))
      RETURNING id)
    SELECT 'Inserted links ' || count(*) FROM inserted;
    WITH incoming AS (SELECT * FROM jsonb_to_recordset('{names_payload}'::jsonb)
      AS i(record_id integer,"order" integer,source_id text,code text,patient text,citizen text,
           name text,assistant_citizen text,source_provider text,baseline_source_id bigint,
           patient_dob text,patient_gender text,record_created_at text)),
    inserted AS (
      INSERT INTO medical_record_unlinked_assistants(medical_record_id,full_name,citizen_id,sort_order)
      SELECT r.id,i.name,i.assistant_citizen,i."order" FROM incoming i
      JOIN medical_records r ON r.id=i.record_id AND r.record_code=i.code AND r.patient_name=i.patient
        AND r.patient_citizen_id IS NOT DISTINCT FROM i.citizen
        AND (i.patient_dob IS NULL OR (r.patient_dob::text=i.patient_dob
             AND r.patient_gender=i.patient_gender AND r.created_at::text=i.record_created_at))
        AND coalesce(r.visibility_scope,'standard')='standard'
        AND ((i.source_provider='ems2' AND r.source_provider='ems2'
              AND r.source_hospital='{unit}' AND r.remote_record_id=i.source_id)
             OR (i.source_provider='medical_center' AND r.source_provider='medical_center'
                 AND r.source_hospital='{unit}')
             OR (i.source_provider IS NULL AND r.source_provider IS NULL
                 AND (i.baseline_source_id IS NULL OR EXISTS (SELECT 1 FROM ems2_record_baseline_links l
                   WHERE l.medical_record_id=r.id AND l.unit_code='{unit}'
                     AND l.source_id=i.baseline_source_id AND l.source_id::text=i.source_id))))
      LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by
      WHERE lower(coalesce(d.unit_code,c.unit_code,'roxwood'))='{unit}'
        AND NOT EXISTS (SELECT 1 FROM medical_record_unlinked_assistants a WHERE a.medical_record_id=r.id
          AND (lower(trim(a.full_name))=lower(trim(i.name)) OR
               (nullif(trim(i.assistant_citizen),'') IS NOT NULL AND lower(trim(a.citizen_id))=lower(trim(i.assistant_citizen)))))
        AND NOT EXISTS (SELECT 1 FROM medical_record_assistants a JOIN user_rh u ON u.id=a.assistant_user_id
          WHERE a.medical_record_id=r.id AND (lower(trim(u.full_name))=lower(trim(i.name)) OR
            (nullif(trim(i.assistant_citizen),'') IS NOT NULL AND lower(trim(u.citizen_id))=lower(trim(i.assistant_citizen)))))
      RETURNING id)
    SELECT 'Inserted names ' || count(*) FROM inserted;
    WITH incoming AS (SELECT * FROM jsonb_to_recordset('{verified_payload}'::jsonb)
      AS i(record_id integer,user_id integer,code text,patient text,citizen text,assistant_citizen text)),
    marked AS (
      UPDATE medical_record_assistants a SET ems2_verified=true
      FROM incoming i JOIN medical_records r ON r.id=i.record_id
      JOIN user_rh u ON u.id=i.user_id
      LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by
      WHERE a.medical_record_id=r.id AND a.assistant_user_id=u.id AND NOT a.ems2_verified
        AND r.source_provider='medical_center' AND r.source_hospital='{unit}'
        AND r.record_code=i.code AND r.patient_name=i.patient
        AND r.patient_citizen_id IS NOT DISTINCT FROM i.citizen
        AND coalesce(r.visibility_scope,'standard')='standard'
        AND lower(coalesce(d.unit_code,c.unit_code,'roxwood'))='{unit}'
        AND lower(coalesce(u.unit_code,'roxwood'))='{unit}'
        AND lower(trim(u.citizen_id))=i.assistant_citizen
        AND (SELECT count(*) FROM user_rh other WHERE lower(coalesce(other.unit_code,'roxwood'))='{unit}'
             AND lower(trim(other.citizen_id))=i.assistant_citizen)=1
      RETURNING a.id)
    SELECT 'Marked links ' || count(*) FROM marked; {'COMMIT' if args.apply else 'ROLLBACK'};"""
    print(postgres(sql, args.container))


if __name__ == "__main__":
    main()

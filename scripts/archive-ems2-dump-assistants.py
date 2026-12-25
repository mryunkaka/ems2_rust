#!/usr/bin/env python3
"""Archive original dump assistant links without changing active medical teams."""
import argparse
import base64
import collections
from datetime import datetime
import json
from pathlib import Path
import subprocess


def norm(value):
    return " ".join(str(value or "").casefold().split())


def key(record):
    citizen = norm(record.get("patient_citizen_id"))
    return (norm(record.get("record_code")), norm(record.get("patient_name")),
            "" if citizen in ("-", "—") else citizen)



def same_record_without_citizen(source, target):
    source_citizen, target_citizen = key(source)[2], key(target)[2]
    if source_citizen and target_citizen:
        return False
    if source["id"] != target["id"] or not all(
        source.get(field) and source.get(field) == target.get(field)
        for field in ("record_code", "patient_name")
    ):
        return False
    if not all(norm(source.get(field)) and norm(source.get(field)) == norm(target.get(field))
               for field in ("patient_dob", "patient_gender")):
        return False
    try:
        return datetime.fromisoformat(source["created_at"]) == datetime.fromisoformat(target["created_at"])
    except (KeyError, ValueError, TypeError):
        return False

def prepare(links, records, users, targets):
    source_records = {r["id"]: r for r in records}
    source_users = {u["id"]: u for u in users}
    matches = collections.defaultdict(list)
    by_code_name = collections.defaultdict(list)
    for record in targets:
        scope = record["visibility_scope"]
        if scope in ("standard", "forensic_private"):
            by_code_name[(scope, key(record)[:2])].append(record)
            if all(key(record)):
                matches[(scope, key(record))].append(record)
    rows = []
    for link in links:
        record = source_records.get(link["medical_record_id"])
        user = source_users.get(link["assistant_user_id"])
        if not record or not user:
            raise ValueError("Orphan source link")
        scope = record.get("visibility_scope") or "standard"
        candidates = matches.get((scope, key(record)), [])
        target = candidates[0] if len(candidates) == 1 else None
        if target is None and not candidates:
            alternatives = by_code_name[(scope, key(record)[:2])]
            if len(alternatives) == 1 and same_record_without_citizen(record, alternatives[0]):
                target = alternatives[0]
        rows.append({"source_link_id": link["id"], "source_record_id": record["id"],
                     "source_user_id": user["id"], "medical_record_id": target["id"] if target else None,
                     "record_scope": scope,
                     "full_name": user["full_name"], "citizen_id": user["citizen_id"],
                     "unit_code": user["unit_code"], "sort_order": link["sort_order"],
                     "source_created_at": link["created_at"],
                     "record_code": target["record_code"] if target else None,
                     "patient_name": target["patient_name"] if target else None,
                     "patient_citizen_id": target["patient_citizen_id"] if target else None})
    if len({r["source_link_id"] for r in rows}) != len(rows):
        raise ValueError("Duplicate source link ID")
    return rows



def unmatched_evidence(links, records, targets, prepared):
    source = {r["id"]: r for r in records}
    by_code_name = collections.defaultdict(list)
    for record in targets:
        if record["visibility_scope"] == "standard":
            by_code_name[key(record)[:2]].append(record)
    counts = collections.Counter()
    for row in prepared:
        if row["medical_record_id"] is not None:
            continue
        original = source[row["source_record_id"]]
        candidates = by_code_name[key(original)[:2]]
        if not candidates:
            counts["no_code_name_match"] += 1
            for label, fields in (
                ("full_key", ("record_code", "patient_name", "patient_citizen_id")),
                ("name_citizen", ("patient_name", "patient_citizen_id")),
                ("name_dob_gender", ("patient_name", "patient_dob", "patient_gender")),
            ):
                matching = [t for t in targets if all(norm(original.get(f)) and norm(original.get(f)) == norm(t.get(f))
                                                      for f in fields)]
                counts[label + "_any_scope"] += len(matching)
                counts[label + "_standard"] += sum(t["visibility_scope"] == "standard" for t in matching)
            same_id = [t for t in targets if t["id"] == original["id"] and t["visibility_scope"] == "standard"]
            by_source = [t for t in targets if t["visibility_scope"] == "standard" and
                         (original["id"] in t["baseline_source_ids"] or
                          (t["source_provider"] == "ems2" and str(t["remote_record_id"]) == str(original["id"])))]
            counts["source_provenance_candidates"] += len(by_source)
            for target in by_source:
                fields = ("record_code", "patient_name", "patient_citizen_id", "patient_dob", "patient_gender", "created_at")
                counts["provenance_fields_" + "".join("1" if norm(original.get(f)) and norm(original.get(f)) ==
                    norm(target.get(f)) else "0" for f in fields)] += 1
            if same_id:
                target = same_id[0]
                counts["same_id_fields_" + "".join("1" if norm(original.get(f)) and norm(original.get(f)) ==
                    norm(target.get(f)) else "0" for f in ("record_code", "patient_name", "patient_citizen_id",
                                                         "patient_dob", "patient_gender", "created_at"))] += 1
            continue
        if len(candidates) != 1:
            counts["ambiguous_code_name"] += 1
            continue
        target = candidates[0]
        if key(original)[2] and key(target)[2] and key(original)[2] != key(target)[2]:
            counts["conflicting_citizen"] += 1
            continue
        fields = ("patient_dob", "patient_gender", "created_at")
        evidence = tuple(bool(norm(original.get(f))) and norm(original.get(f)) == norm(target.get(f)) for f in fields)
        counts["unique_code_name_evidence_" + "".join("1" if v else "0" for v in evidence)] += 1
        counts["same_target_id"] += int(target["id"] == original["id"])
        counts["exact_code_name"] += int(all(original.get(f) == target.get(f) for f in ("record_code", "patient_name")))
        counts["source_citizen_present"] += int(bool(norm(original.get("patient_citizen_id"))))
        counts["target_citizen_present"] += int(bool(norm(target.get("patient_citizen_id"))))
        try:
            delta = (datetime.fromisoformat(target["created_at"]) - datetime.fromisoformat(original["created_at"])).total_seconds()
            counts["timestamp_delta_seconds_" + str(int(delta))] += 1
        except (ValueError, TypeError):
            counts["timestamp_unavailable"] += 1
        counts["baseline_source_id_matches"] += int(original["id"] in target["baseline_source_ids"])
        counts["remote_source_id_matches"] += int(target["source_provider"] == "ems2" and
                                                     str(target["remote_record_id"]) == str(original["id"]))
    return dict(counts)

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--mysql-socket", required=True)
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--apply", action="store_true")
    parser.add_argument("--inspect", action="store_true")
    parser.add_argument("--verify", action="store_true", help="Verify stored archive and record identities without changing persistent data")
    args = parser.parse_args()
    if args.apply and args.verify:
        parser.error("--apply and --verify cannot be combined")
    mysql = ["mysql", "--no-defaults", "--socket=" + args.mysql_socket, "-uroot",
             "--batch", "--raw", "--skip-column-names", "ems2_dump_qa"]
    def source(table, fields):
        columns = ",".join(f"'{f}',`{f}`" for f in fields)
        output = subprocess.check_output(mysql + ["-e", f"SELECT JSON_OBJECT({columns}) FROM `{table}`"], text=True)
        return [json.loads(line) for line in output.splitlines()]
    pg = ["docker", "exec", "-i", args.container, "sh", "-c",
          'psql -X -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq']
    def query(sql):
        result = subprocess.run(pg, input=sql, capture_output=True, text=True)
        if result.returncode:
            raise RuntimeError("PostgreSQL archive operation failed")
        return result.stdout.strip()
    targets = json.loads(query("""SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT r.id,r.record_code,r.patient_name,r.patient_citizen_id,r.patient_dob::text,r.patient_gender,
           r.created_at::text,r.source_provider,r.remote_record_id,coalesce(r.visibility_scope,'standard') AS visibility_scope,
           coalesce((SELECT json_agg(l.source_id) FROM ems2_record_baseline_links l
             WHERE l.medical_record_id=r.id),'[]'::json) AS baseline_source_ids
         FROM medical_records r) x;"""))
    links = source("medical_record_assistants", ["id", "medical_record_id", "assistant_user_id", "sort_order", "created_at"])
    records = source("medical_records", ["id", "record_code", "patient_name", "patient_citizen_id", "patient_dob", "patient_gender", "created_at", "visibility_scope"])
    rows = prepare(links, records, source("user_rh", ["id", "full_name", "citizen_id", "unit_code"]), targets)
    if args.inspect:
        print(json.dumps({"unmatched_evidence": unmatched_evidence(links, records, targets, rows)}, indent=2))
    if not rows:
        raise RuntimeError("Source archive is empty")
    print(json.dumps({"source_links": len(rows), "matched_records": sum(r["medical_record_id"] is not None for r in rows),
                      "unmatched_records": sum(r["medical_record_id"] is None for r in rows), "apply": args.apply}))
    if not args.apply and not args.verify:
        return
    print(query(archive_sql(rows, args.apply)))


def archive_sql(rows, apply=False):
    payload = base64.b64encode(json.dumps(rows, ensure_ascii=True).encode()).decode()
    lock = "LOCK TABLE ems2_dump_assistant_archive IN SHARE ROW EXCLUSIVE MODE;" if apply else ""
    writes = """
    INSERT INTO ems2_dump_assistant_archive(source_link_id,source_record_id,source_user_id,medical_record_id,
        full_name,citizen_id,unit_code,sort_order,source_created_at,record_identity_hash,record_scope)
    SELECT i.source_link_id,i.source_record_id,i.source_user_id,r.id,i.full_name,i.citizen_id,i.unit_code,
        i.sort_order,i.source_created_at,
        CASE WHEN r.id IS NOT NULL THEN
          encode(sha256(convert_to(jsonb_build_array(r.record_code,r.patient_name,r.patient_citizen_id)::text,'UTF8')),'hex')
        END,i.record_scope FROM incoming_archive i
    LEFT JOIN medical_records r ON r.id=i.medical_record_id AND r.record_code=i.record_code
      AND r.patient_name=i.patient_name AND r.patient_citizen_id IS NOT DISTINCT FROM i.patient_citizen_id
      AND coalesce(r.visibility_scope,'standard')=i.record_scope AND i.record_scope IN ('standard','forensic_private')
    ON CONFLICT (source_link_id) DO NOTHING;
    UPDATE ems2_dump_assistant_archive a SET medical_record_id=r.id,
      record_identity_hash=encode(sha256(convert_to(jsonb_build_array(r.record_code,r.patient_name,r.patient_citizen_id)::text,'UTF8')),'hex'),
      record_scope=i.record_scope
    FROM incoming_archive i JOIN medical_records r ON r.id=i.medical_record_id
      AND r.record_code=i.record_code AND r.patient_name=i.patient_name
      AND r.patient_citizen_id IS NOT DISTINCT FROM i.patient_citizen_id
      AND coalesce(r.visibility_scope,'standard')=i.record_scope AND i.record_scope IN ('standard','forensic_private')
    WHERE a.source_link_id=i.source_link_id AND a.medical_record_id IS NULL
      AND a.source_record_id=i.source_record_id AND a.source_user_id=i.source_user_id
      AND a.full_name=i.full_name AND a.citizen_id IS NOT DISTINCT FROM i.citizen_id
      AND a.unit_code IS NOT DISTINCT FROM i.unit_code AND a.sort_order=i.sort_order
      AND a.source_created_at IS NOT DISTINCT FROM i.source_created_at;
    """ if apply else ""
    sql = f"""BEGIN;
    {lock}
    CREATE TEMP TABLE incoming_archive ON COMMIT DROP AS
      SELECT * FROM jsonb_to_recordset(convert_from(decode('{payload}','base64'),'UTF8')::jsonb)
      AS i(source_link_id integer,source_record_id integer,source_user_id integer,medical_record_id integer,
           full_name text,citizen_id text,unit_code text,sort_order integer,source_created_at timestamp,
           record_code text,patient_name text,patient_citizen_id text,record_scope text);
    {writes}
    DO $$ BEGIN
      IF EXISTS (SELECT 1 FROM incoming_archive i LEFT JOIN ems2_dump_assistant_archive a USING(source_link_id)
        LEFT JOIN medical_records r ON r.id=i.medical_record_id AND r.record_code=i.record_code
          AND r.patient_name=i.patient_name AND r.patient_citizen_id IS NOT DISTINCT FROM i.patient_citizen_id
          AND coalesce(r.visibility_scope,'standard')=i.record_scope
        WHERE a.source_link_id IS NULL OR a.source_record_id IS DISTINCT FROM i.source_record_id
          OR a.source_user_id IS DISTINCT FROM i.source_user_id OR a.full_name IS DISTINCT FROM i.full_name
          OR a.citizen_id IS DISTINCT FROM i.citizen_id OR a.unit_code IS DISTINCT FROM i.unit_code
          OR a.sort_order IS DISTINCT FROM i.sort_order OR a.source_created_at IS DISTINCT FROM i.source_created_at
          OR a.medical_record_id IS DISTINCT FROM i.medical_record_id OR a.record_scope IS DISTINCT FROM i.record_scope
          OR (i.medical_record_id IS NOT NULL AND r.id IS NULL) OR a.record_identity_hash IS DISTINCT FROM
            CASE WHEN r.id IS NOT NULL THEN
              encode(sha256(convert_to(jsonb_build_array(r.record_code,r.patient_name,r.patient_citizen_id)::text,'UTF8')),'hex')
            END)
      THEN RAISE EXCEPTION 'Archive differs from source or target identity'; END IF;
    END $$;
    SELECT 'verified_archive_rows=' || count(*) FROM incoming_archive;
    COMMIT;"""
    return sql


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Store verified, divergent EMS2 interview history separately from local reviews."""
import argparse
import collections
import hashlib
import importlib.util
import json
from pathlib import Path
import subprocess

spec = importlib.util.spec_from_file_location("interview_audit", Path(__file__).with_name("audit-ems2-interview-history.py"))
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)


def fingerprint(row, fields):
    values = "\x1f".join(str(row[field]) if row.get(field) is not None else "" for field in fields)
    return hashlib.md5(values.encode()).hexdigest()


def plan(source, target):
    mappings = {table: audit.parent_mapping(source[table], target[table], fields)
                for table, fields in audit.PARENTS.items()}
    mappings["user_rh"] = audit.reviewer_mapping(source["user_rh"], target["user_rh"])
    parents = {table: {str(row["id"]): row for row in target[table]} for table in audit.PARENTS}
    criteria = {str(row["id"]): row["code"] for row in source["interview_criteria"]}
    groups, invalid = {}, set()
    local = {}
    for table, (keys, fields, _) in audit.CHILDREN.items():
        local[table] = {tuple(str(row[k]) for k in keys): row for row in target[table]}
        for row in source[table]:
            original = (str(row["applicant_id"]), str(row["hr_id"]))
            applicant = mappings["medical_applicants"].get(original[0])
            reviewer = mappings["user_rh"].get(original[1])
            if not applicant or not reviewer:
                invalid.add(original)
                continue
            group = groups.setdefault(original, {"applicant": applicant, "reviewer": reviewer,
                "questions": [], "scores": [], "different": False})
            mapped = dict(row, applicant_id=applicant, hr_id=reviewer)
            if "criteria_id" in keys:
                mapped["criteria_id"] = mappings["interview_criteria"].get(str(row["criteria_id"]))
                if not mapped["criteria_id"]:
                    invalid.add(original)
                    continue
            existing = local[table].get(tuple(str(mapped[k]) for k in keys))
            if not existing or any(str(row.get(f) if row.get(f) is not None else "") !=
                                   str(existing.get(f) if existing.get(f) is not None else "") for f in fields):
                group["different"] = True
            if "question_key" in keys:
                group["questions"].append({field: row.get(field) for field in (*keys[2:], *fields)})
            else:
                group["scores"].append({"criterion_code": criteria.get(str(row["criteria_id"])),
                                        "score": row.get("score"), "notes": row.get("notes")})
    snapshots = []
    for original, group in groups.items():
        if original in invalid or not group["different"]:
            continue
        applicant, reviewer = group["applicant"], group["reviewer"]
        group["questions"].sort(key=lambda row: str(row["question_key"]))
        group["scores"].sort(key=lambda row: str(row["criterion_code"]))
        snapshots.append({
            "applicant_id": int(applicant), "reviewer_id": int(reviewer),
            "applicant_fingerprint": fingerprint(parents["medical_applicants"][applicant], audit.PARENTS["medical_applicants"]),
            "reviewer_fingerprint": fingerprint(parents["user_rh"][reviewer], audit.PARENTS["user_rh"]),
            "source_data": {"questions": group["questions"], "scores": group["scores"]},
        })
    return snapshots, len(invalid)


def identity_sql(alias, fields):
    return "md5(concat_ws(chr(31)," + ",".join(f"coalesce({alias}.{field}::text,'')" for field in fields) + "))"


def apply(query, snapshots):
    payload = json.dumps(snapshots, ensure_ascii=True).replace("'", "''")
    applicant = identity_sql("a", audit.PARENTS["medical_applicants"])
    reviewer = identity_sql("u", audit.PARENTS["user_rh"])
    return query(f"""SET standard_conforming_strings=on; BEGIN;
      SELECT pg_advisory_xact_lock(837221);
      CREATE TEMP TABLE incoming_interviews ON COMMIT DROP AS
        SELECT i.* FROM jsonb_to_recordset('{payload}'::jsonb) AS i(
          applicant_id integer,reviewer_id integer,applicant_fingerprint text,reviewer_fingerprint text,source_data jsonb)
        JOIN medical_applicants a ON a.id=i.applicant_id JOIN user_rh u ON u.id=i.reviewer_id
        WHERE i.applicant_fingerprint={applicant} AND i.reviewer_fingerprint={reviewer};
      INSERT INTO ems2_interview_history_snapshots
        (applicant_id,reviewer_id,applicant_fingerprint,reviewer_fingerprint,source_data)
        SELECT applicant_id,reviewer_id,applicant_fingerprint,reviewer_fingerprint,source_data FROM incoming_interviews
        ON CONFLICT (applicant_id,reviewer_id) DO UPDATE SET
          applicant_fingerprint=EXCLUDED.applicant_fingerprint,reviewer_fingerprint=EXCLUDED.reviewer_fingerprint,
          source_data=EXCLUDED.source_data,is_current=true,captured_at=CURRENT_TIMESTAMP
        WHERE (ems2_interview_history_snapshots.applicant_fingerprint,
               ems2_interview_history_snapshots.reviewer_fingerprint,
               ems2_interview_history_snapshots.source_data,ems2_interview_history_snapshots.is_current)
          IS DISTINCT FROM (EXCLUDED.applicant_fingerprint,EXCLUDED.reviewer_fingerprint,EXCLUDED.source_data,true);
      UPDATE ems2_interview_history_snapshots s SET is_current=false
        WHERE s.is_current AND NOT EXISTS (SELECT 1 FROM incoming_interviews i
          WHERE i.applicant_id=s.applicant_id AND i.reviewer_id=s.reviewer_id);
      SELECT 'verified=' || count(*) FROM incoming_interviews;
      COMMIT;""")


def snapshot_status(planned, stored):
    expected = {(row["applicant_id"], row["reviewer_id"]): row for row in planned}
    actual = {(row["applicant_id"], row["reviewer_id"]): row for row in stored if row["is_current"]}
    counts = collections.Counter()
    for key, row in expected.items():
        if key not in actual:
            counts["missing"] += 1
        elif any(actual[key].get(field) != value for field, value in row.items()):
            counts["different"] += 1
        else:
            counts["matching"] += 1
    counts["unexpected_current"] = len(actual.keys() - expected.keys())
    return {key: counts[key] for key in ("matching", "missing", "different", "unexpected_current")}


def stored_snapshots(query):
    return json.loads(query("""BEGIN READ ONLY;
      SELECT coalesce(json_agg(x),'[]') FROM (
        SELECT applicant_id,reviewer_id,applicant_fingerprint,reviewer_fingerprint,source_data,is_current
        FROM ems2_interview_history_snapshots) x; COMMIT;""").strip())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--apply", action="store_true")
    mode.add_argument("--check", action="store_true")
    args = parser.parse_args()
    source, target = audit.load_data(args.container)
    if not all(source[table] for table in (*audit.PARENTS, *audit.CHILDREN)):
        raise SystemExit("Source is incomplete; synchronization stopped.")
    snapshots, invalid = plan(source, target)
    print(f"verified divergent groups={len(snapshots)} unverified groups={invalid}", flush=True)
    if args.apply or args.check:
        command = ["docker", "exec", "-i", args.container, "sh", "-c",
                   'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq']
        def query(sql):
            return subprocess.check_output(command, input=sql, text=True)
        if args.apply:
            print(apply(query, snapshots).strip().splitlines()[-1])
        status = snapshot_status(snapshots, stored_snapshots(query))
        print(json.dumps(status, sort_keys=True))
        if invalid or any(status[key] for key in ("missing", "different", "unexpected_current")):
            raise SystemExit(1)


if __name__ == "__main__":
    main()

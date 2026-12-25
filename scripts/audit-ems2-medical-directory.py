#!/usr/bin/env python3
"""Compare the Roxwood medical roster against read-only EMS2 source data."""
import argparse
from collections import Counter
from datetime import datetime
import json
import os
from pathlib import Path
import re
import subprocess
from zoneinfo import ZoneInfo
from ems2_staff_identity import medic_links

ROOT = Path(__file__).resolve().parents[1]
FIELDS = ("pharmacy_transactions", "pharmacy_bonus_60", "medical_transactions", "dpjp_minor",
          "dpjp_major", "assistant_minor", "assistant_major", "leave_total", "leave_approved",
          "leave_pending", "disciplinary_cases", "disciplinary_points")

def source_status(row, today):
    if int(row["is_active"] or 0) != 1:
        return "Resigned" if row["resigned_at"] or (row["resign_reason"] or "").strip() else "Inactive"
    start, end = row["cuti_start_date"], row["cuti_end_date"]
    if row["cuti_status"] == "active" and start and end and start <= end:
        if today < start:
            return "Leave Scheduled"
        if today <= end:
            return "On Leave"
    return "Active"

def timestamp(value):
    return datetime.fromisoformat(value).replace(tzinfo=None) if value else None

def relation_provenance(export, target, links, roster_ids):
    def assignments(rows, source):
        result = Counter()
        for row in rows:
            user_id = links.get(int(row["user_id"])) if source else int(row["user_id"])
            if user_id in roster_ids:
                key = (row["record_code"] or "", user_id, row["role"], row["operasi_type"] or "")
                result[key] += 1
        return result

    source_codes = {row["record_code"] for row in export["records"] if row["record_code"]}
    original = assignments(export["assignments"], True)
    local = assignments(target["roster_assignments"], False)
    local_codes = {row["record_code"] for row in target["assignments"] if row["record_code"]}
    providers = {}
    for row in target["assignments"]:
        providers.setdefault(row["record_code"], set()).add(row["provider"] or "local")
    medical = Counter()
    provider_coverage = Counter()
    for code, origins in providers.items():
        for origin in origins:
            provider_coverage[f"{origin}:{'in_source' if code in source_codes else 'absent_from_source'}"] += 1
    for direction, delta, codes in (("target_only", local - original, source_codes),
                                    ("source_only", original - local, local_codes)):
        for (code, _, role, _), count in delta.items():
            origin = "missing_code" if not code else "code_present" if code in codes else "code_absent"
            medical[f"{direction}:{role}:{origin}"] += count
            if direction == "target_only":
                provider = ",".join(sorted(providers.get(code, {"unknown"})))
                medical[f"target_provider:{role}:{provider}"] += count

    source_leaves = {int(row["id"]): row for row in export["leaves"]}
    source_leave_codes = {row["request_code"] for row in export["leaves"] if row["request_code"]}
    leave_links = {int(row["local_id"]): int(row["source_id"]) for row in target["leave_links"]}
    leaves = Counter()
    for row in target["leaves"]:
        if int(row["user_id"]) not in roster_ids:
            continue
        source = source_leaves.get(leave_links.get(int(row["id"])))
        if source is None:
            leaves["unlinked:code_present" if row["request_code"] in source_leave_codes else "unlinked:code_absent"] += 1
        elif links.get(int(source["user_id"])) != int(row["user_id"]):
            leaves["linked_user_mismatch"] += 1
        elif source["status"] != row["status"]:
            leaves["linked_status_mismatch"] += 1
        else:
            leaves["linked_matching"] += 1

    source_cases = {row["case_code"]: row for row in export["cases"] if row["case_code"]}
    cases = Counter()
    for row in target["cases"]:
        if int(row["subject_user_id"]) not in roster_ids:
            continue
        source = source_cases.get(row["case_code"])
        if source is None:
            cases["code_absent"] += 1
        elif links.get(int(source["subject_user_id"])) != int(row["subject_user_id"]):
            cases["code_user_mismatch"] += 1
        elif int(source["total_points"] or 0) != int(row["total_points"] or 0):
            cases["points_mismatch"] += 1
        else:
            cases["matching"] += 1
    return {"medical_assignments": dict(medical), "medical_code_coverage": dict(provider_coverage),
            "leave_records": dict(leaves), "disciplinary_records": dict(cases)}

def legacy_assignment_evidence(export, target, links):
    records = {row["record_code"]: row for row in export["records"] if row["record_code"]}
    local = {row["record_code"]: row for row in target["records"] if row["record_code"]}
    assignments = {(r["record_code"], int(r["user_id"]), r["role"], r["operasi_type"])
                   for r in target["assignments"]}
    evidence = Counter()
    for row in export["assignments"]:
        source_user = int(row["user_id"])
        mapped = links.get(source_user)
        code = row["record_code"]
        key = (code, mapped, row["role"], row["operasi_type"])
        if not mapped or key in assignments or code not in local or code not in records:
            continue
        a, b = records[code], local[code]
        if b["source_provider"] is not None:
            evidence["nonlegacy_provider"] += 1
        elif int(a["id"]) != int(b["id"]) or (a["patient_name"] or "").strip().casefold() != (b["patient_name"] or "").strip().casefold():
            evidence["record_identity_differs"] += 1
        elif timestamp(a["updated_at"]) != timestamp(b["updated_at"]):
            evidence["record_timestamp_differs"] += 1
        elif mapped != source_user and (code, source_user, row["role"], row["operasi_type"]) in assignments:
            evidence["legacy_unmapped_user_id"] += 1
        else:
            evidence["assignment_differs"] += 1
    return dict(evidence)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source-root", type=Path, required=True)
    parser.add_argument("--container", default="ems2-rust-postgres")
    args = parser.parse_args()
    env = dict(os.environ, EMS2_SOURCE_ROOT=str(args.source_root.resolve()))
    export = json.loads(subprocess.check_output(
        ["php", str(ROOT / "scripts/audit-ems2-medical-directory.php")], env=env, text=True))
    source = export["roster"]
    handler = (ROOT / "src/http/handlers/medical_directory.rs").read_text()
    match = re.search(r"let staff = db::query!\(\s*r#\"(.*?)\"#", handler, re.S)
    if not match:
        raise RuntimeError("Roster query not found")
    query = match.group(1).replace("{unit}", "'roxwood'")
    sql = "BEGIN READ ONLY; SELECT COALESCE(json_agg(t),'[]'::json) FROM (" + query + ") t; ROLLBACK;"
    def read_postgres(statement):
        output = subprocess.check_output(
            ["docker", "exec", "-i", args.container, "sh", "-c",
             'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
            input=statement, text=True)
        return json.loads(output)

    target = read_postgres(sql)
    relations = read_postgres("""BEGIN READ ONLY; SELECT json_build_object(
      'assignments',(SELECT coalesce(json_agg(x),'[]') FROM (
        SELECT record_code,doctor_id AS user_id,'dpjp' AS role,operasi_type,source_provider AS provider FROM medical_records
          WHERE doctor_id IS NOT NULL AND coalesce(visibility_scope,'standard')='standard'
        UNION ALL
        SELECT r.record_code,a.assistant_user_id,'assistant',r.operasi_type,r.source_provider
          FROM effective_medical_record_assistants a JOIN medical_records r ON r.id=a.medical_record_id
          WHERE coalesce(r.visibility_scope,'standard')='standard') x),
      'leaves',(SELECT coalesce(json_agg(x),'[]') FROM (SELECT id,user_id,status,request_code FROM cuti_requests c
        WHERE NOT EXISTS (SELECT 1 FROM ems2_roster_archives a WHERE a.kind='leave'
          AND a.local_id=c.id AND a.local_fingerprint=md5(to_jsonb(c)::text))) x),
      'leave_links',(SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT source_id,local_id FROM ems2_leave_sync_links WHERE kind='cuti_requests') x),
      'roster_assignments',(SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT r.record_code,a.user_id,a.role,a.operation_type AS operasi_type
         FROM dashboard_roster_medical_assignments a JOIN medical_records r ON r.id=a.record_id) x),
      'records',(SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT id,record_code,patient_name,updated_at,source_provider FROM medical_records
         WHERE coalesce(visibility_scope,'standard')='standard') x),
      'cases',(SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT case_code,subject_user_id,total_points FROM disciplinary_cases c
        WHERE NOT EXISTS (SELECT 1 FROM ems2_roster_archives a WHERE a.kind='discipline'
          AND a.local_id=c.id AND a.local_fingerprint=md5(to_jsonb(c)::text))) x)); ROLLBACK;""")
    users = read_postgres("""BEGIN READ ONLY; SELECT COALESCE(json_agg(u),'[]'::json)
        FROM (SELECT id,full_name,citizen_id,unit_code,position,updated_at,kode_nomor_induk_rs,tanggal_masuk,
        tanggal_lahir_ic,no_hp_ic FROM user_rh) u; ROLLBACK;""")
    all_links = medic_links(export["users"], users)
    links = {int(row["id"]): all_links[int(row["id"])] for row in source if int(row["id"]) in all_links}
    source_by_id = {links[int(row["id"])]: row for row in source if int(row["id"]) in links}
    target_by_id = {int(row["id"]): row for row in target}
    source_users = {all_links[int(row["id"])]: row for row in export["users"] if int(row["id"]) in all_links}
    source_names = Counter((row["full_name"] or "").strip().casefold() for row in export["users"])
    target_users = {int(row["id"]): row for row in users}
    extra_reasons = Counter()
    for user_id in target_by_id.keys() - source_by_id.keys():
        source_user = source_users.get(user_id)
        if not source_user:
            name = (target_users[user_id]["full_name"] or "").strip().casefold()
            extra_reasons["unverified_identity_with_source_name" if source_names[name] else "no_source_name"] += 1
        elif (source_user["unit_code"] or "roxwood").lower() != "roxwood":
            extra_reasons["source_other_unit"] += 1
        else:
            extra_reasons["source_position:" + str(source_user["position"])] += 1
    differences = Counter()
    direction = Counter()
    profile_recency = Counter()
    status_pairs = Counter()
    today = datetime.now(ZoneInfo("Asia/Jakarta")).date().isoformat()
    for user_id in source_by_id.keys() & target_by_id.keys():
        a, b = source_by_id[user_id], target_by_id[user_id]
        if source_status(a, today) != b["status"]:
            differences["status"] += 1
            local_time = timestamp(target_users[user_id]["updated_at"])
            source_time = timestamp(a["updated_at"])
            recency = ("unknown" if not local_time or not source_time else
                       "source_newer" if source_time > local_time else
                       "target_newer" if local_time > source_time else "same_time")
            status_pairs[f"{source_status(a, today)} -> {b['status']} ({recency})"] += 1
        if a["position"] != b["position"]:
            differences["position"] += 1
        if source_status(a, today) != b["status"] or a["position"] != b["position"]:
            local_time = timestamp(target_users[user_id]["updated_at"])
            source_time = timestamp(a["updated_at"])
            profile_recency["unknown" if not local_time or not source_time else
                            "source_newer" if source_time > local_time else
                            "target_newer" if local_time > source_time else "same_time"] += 1
        for field in FIELDS:
            if int(a[field] or 0) != int(b[field] or 0):
                differences[field] += 1
                direction[field + (":target_higher" if int(b[field] or 0) > int(a[field] or 0) else ":target_lower")] += 1
    print(json.dumps({"source": len(source), "target": len(target), "identity_linked": len(links),
                      "source_without_verified_identity": len(source) - len(links),
                      "missing_in_target": len(source_by_id.keys() - target_by_id.keys()),
                      "extra_in_target": len(target_by_id.keys() - source_by_id.keys()),
                      "extra_reasons": dict(extra_reasons),
                      "profile_recency": dict(profile_recency),
                      "status_pairs": dict(status_pairs),
                      "relation_provenance": relation_provenance(export, relations, all_links, set(source_by_id)),
                      "legacy_assignment_evidence": legacy_assignment_evidence(export, relations, all_links),
                      "different_fields": dict(differences), "direction": dict(direction)}, indent=2))
    return bool(differences or len(links) != len(source) or source_by_id.keys() != target_by_id.keys())


if __name__ == "__main__":
    raise SystemExit(main())

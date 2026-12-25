#!/usr/bin/env python3
"""Compare original medical assistant links with PostgreSQL using record and staff identity."""
import argparse
import collections
import json
import os
from pathlib import Path
import subprocess


def normalized(value):
    return " ".join(str(value or "").casefold().split())


def record_key(row):
    citizen = normalized(row.get("patient_citizen_id"))
    return (normalized(row.get("record_code")), normalized(row.get("patient_name")),
            "" if citizen in ("-", "—") else citizen)


def user_key(user):
    citizen = normalized(user.get("citizen_id"))
    return ("citizen", citizen, normalized(user.get("unit_code"))) if citizen else (
        "name", normalized(user.get("full_name")), normalized(user.get("unit_code")))


def current_links(source_root):
    fields = {"medical_records": ["id", "record_code", "patient_name", "patient_citizen_id"],
              "user_rh": ["id", "full_name", "citizen_id", "unit_code"],
              "medical_record_assistants": ["id", "medical_record_id", "assistant_user_id"]}
    env = os.environ | {"EMS2_SOURCE_ROOT": source_root}
    script = Path(__file__).with_name("audit-ems2-core-data.php")
    rows = json.loads(subprocess.check_output(["php", str(script), json.dumps(fields)], env=env, text=True))
    records = {r["id"]: r for r in rows["medical_records"]}
    users = {r["id"]: r for r in rows["user_rh"]}
    return {(record_key(records[link["medical_record_id"]]), user_key(users[link["assistant_user_id"]]))
            for link in rows["medical_record_assistants"]
            if link["medical_record_id"] in records and link["assistant_user_id"] in users}


def compare(source, target, live=None, diagnostics=None):
    records = collections.defaultdict(list)
    for row in target["records"]:
        if record_key(row)[0]:
            records[record_key(row)].append(row["id"])
    users = {row["id"]: row for row in source["users"]}
    target_users = {row["id"]: row for row in target["users"]}
    local_users = collections.defaultdict(list)
    for row in target["users"]:
        if normalized(row["citizen_id"]):
            local_users[normalized(row["citizen_id"]), normalized(row["unit_code"])].append(row["id"])
    linked = {(r["medical_record_id"], r["assistant_user_id"]) for r in target["links"]}
    unlinked = {(r["medical_record_id"], normalized(r["full_name"])) for r in target["unlinked"]}
    result = collections.Counter()
    for link in source["links"]:
        original = source["records_by_id"].get(link["medical_record_id"])
        matches = records.get(record_key(original), []) if original else []
        if len(matches) != 1:
            result["record_unresolved"] += 1
            continue
        user = users.get(link["assistant_user_id"])
        if not user:
            result["user_unresolved"] += 1
            continue
        candidates = local_users.get((normalized(user["citizen_id"]), normalized(user["unit_code"])), [])
        if len(candidates) == 1 and (matches[0], candidates[0]) in linked:
            result["linked"] += 1
        elif (not normalized(user["citizen_id"]) and
              len([uid for rid, uid in linked if rid == matches[0] and uid == user["id"]
                   and normalized(target_users.get(uid, {}).get("full_name")) == normalized(user["full_name"])
                   and normalized(target_users.get(uid, {}).get("unit_code")) == normalized(user["unit_code"])]) == 1):
            result["linked_name_unit_and_id_without_citizen"] += 1
        elif (matches[0], normalized(user["full_name"])) in unlinked:
            result["historical_name"] += 1
        else:
            if live is None:
                result["link_unresolved"] += 1
            elif (record_key(original), user_key(user)) in live:
                result["link_unresolved_current"] += 1
                if diagnostics is not None:
                    same_citizen = [u for u in target["users"]
                                    if normalized(user["citizen_id"]) and
                                    normalized(u["citizen_id"]) == normalized(user["citizen_id"])]
                    record_links = [uid for rid, uid in linked if rid == matches[0]]
                    diagnostics.append({
                        "source_record_id": original["id"], "source_user_id": user["id"],
                        "target_record_id": matches[0], "same_unit_candidates": len(candidates),
                        "all_unit_candidates": len(same_citizen), "record_link_count": len(record_links),
                        "linked_name_matches": sum(normalized(target_users.get(uid, {}).get("full_name")) ==
                                                   normalized(user["full_name"]) for uid in record_links),
                    })
            else:
                result["link_unresolved_historical"] += 1
    return dict(result)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--mysql-socket", required=True, help="Socket of the isolated imported dump")
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--source-root", help="Also classify unresolved links against the current EMS2 source")
    parser.add_argument("--diagnostics", action="store_true", help="Report unresolved current IDs and counts only")
    args = parser.parse_args()
    mysql = ["mysql", "--no-defaults", "--socket=" + args.mysql_socket, "-uroot", "--batch", "--raw", "--skip-column-names", "ems2_dump_qa"]
    def mysql_rows(table, fields):
        columns = ",".join(f"'{field}',`{field}`" for field in fields)
        output = subprocess.check_output(mysql + ["-e", f"SELECT JSON_OBJECT({columns}) FROM `{table}`"], text=True)
        return [json.loads(line) for line in output.splitlines()]
    source = {
        "records": mysql_rows("medical_records", ["id", "record_code", "patient_name", "patient_citizen_id"]),
        "users": mysql_rows("user_rh", ["id", "full_name", "citizen_id", "unit_code"]),
        "links": mysql_rows("medical_record_assistants", ["medical_record_id", "assistant_user_id"]),
    }
    source["records_by_id"] = {row["id"]: row for row in source["records"]}
    query = """SELECT json_build_object(
      'records',(SELECT coalesce(json_agg(x),'[]') FROM (SELECT id,record_code,patient_name,patient_citizen_id FROM medical_records) x),
      'users',(SELECT coalesce(json_agg(x),'[]') FROM (SELECT id,full_name,citizen_id,unit_code FROM user_rh) x),
      'links',(SELECT coalesce(json_agg(x),'[]') FROM (SELECT medical_record_id,assistant_user_id FROM effective_medical_record_assistants) x),
      'unlinked',(SELECT coalesce(json_agg(x),'[]') FROM (SELECT medical_record_id,full_name FROM medical_record_unlinked_assistants) x));"""
    command = ["docker", "exec", "-i", args.container, "sh", "-c",
               'psql -X -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -At']
    target = json.loads(subprocess.check_output(command, input=query, text=True))
    live = current_links(args.source_root) if args.source_root else None
    diagnostics = [] if args.diagnostics else None
    result = {"source_links": len(source["links"]), "result": compare(source, target, live, diagnostics)}
    if diagnostics is not None:
        result["current_unresolved_ids"] = diagnostics
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()

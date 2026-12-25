#!/usr/bin/env python3
"""Compare selected core fields by ID without printing row values."""
import argparse
from datetime import datetime
import json
import os
from pathlib import Path
import subprocess

from ems2_staff_identity import medic_links

FIELDS = {
    "user_rh": ["id", "full_name", "citizen_id", "tanggal_lahir_ic", "jenis_kelamin", "role",
                "division", "unit_code", "position", "batch", "is_active", "is_verified"],
    "medical_records": ["id", "record_code", "patient_name", "patient_citizen_id", "patient_dob",
                        "patient_gender", "doctor_id", "assistant_id", "operasi_type", "jenis_operasi",
                        "visibility_scope"],
    "medical_record_assistants": ["id", "medical_record_id", "assistant_user_id", "sort_order"],
    "sales": ["id", "tx_hash", "consumer_name", "consumer_id", "medic_user_id", "unit_code", "package_id",
              "package_name", "price", "qty_bandage", "qty_ifaks", "qty_painkiller", "identity_id"],
    "salary": ["id", "medic_user_id", "unit_code", "period_start", "period_end", "total_transaksi",
               "total_item", "total_rupiah", "bonus_40", "status"],
    "cuti_requests": ["id", "user_id", "request_code", "start_date", "end_date", "days_total",
                      "actual_days_used", "status", "approved_by"],
}
AUDIT_FIELDS = {**FIELDS, "medical_records": FIELDS["medical_records"] + ["updated_at"],
                "user_rh": FIELDS["user_rh"] + ["kode_nomor_induk_rs", "tanggal_masuk", "no_hp_ic"]}


def normalized(value):
    return None if value is None else str(value)


def normalized_field(field, value):
    value = normalized(value)
    return value.rstrip() if field == "tx_hash" and value is not None else value


def compare(source, target, fields):
    original = {str(row["id"]): row for row in source}
    migrated = {str(row["id"]): row for row in target}
    differences = {}
    for field in fields[1:]:
        count = sum(normalized_field(field, original[key][field]) != normalized_field(field, migrated[key][field])
                    for key in original.keys() & migrated.keys())
        if count:
            differences[field] = count
    return {"source_rows": len(original), "target_rows": len(migrated),
            "missing_ids": len(original.keys() - migrated.keys()),
            "target_only_ids": len(migrated.keys() - original.keys()), "field_differences": differences}


def sales_identity_links(source, target, links):
    """Compare linked sales using transaction hashes and mapped local medic IDs."""
    original = {str(row["id"]): row for row in source}
    local = {str(row["id"]): row for row in target}
    result = {"verified": 0, "missing_link": 0, "blank_hash": 0, "legacy_blank_hash_verified": 0, "hash_mismatch": 0,
              "medic_mismatch": 0, "remapped_medic": 0, "different_local_id": 0}
    fingerprint = ("consumer_id", "unit_code", "package_id", "price", "qty_bandage",
                   "qty_ifaks", "qty_painkiller")
    indexed = {str(row["source_id"]): row for row in links}
    for source_id, sale in original.items():
        link = indexed.get(source_id)
        mapped = local.get(str(link["local_sale_id"])) if link else None
        if not link or not mapped:
            result["missing_link"] += 1
            continue
        if not (sale["tx_hash"] or "").strip():
            result["blank_hash"] += 1
            if (not (link["tx_hash"] or "").strip() and not (mapped["tx_hash"] or "").strip()
                    and normalized(link["mapped_medic_id"]) == normalized(mapped["medic_user_id"])
                    and all(field in sale and field in mapped and normalized(sale[field]) == normalized(mapped[field])
                            for field in fingerprint)):
                result["legacy_blank_hash_verified"] += 1
            continue
        if not ((sale["tx_hash"] or "").strip() == (link["tx_hash"] or "").strip()
                == (mapped["tx_hash"] or "").strip()):
            result["hash_mismatch"] += 1
            continue
        if normalized(link["mapped_medic_id"]) != normalized(mapped["medic_user_id"]):
            result["medic_mismatch"] += 1
            continue
        result["verified"] += 1
        result["remapped_medic"] += int(normalized(sale["medic_user_id"]) != normalized(mapped["medic_user_id"]))
        result["different_local_id"] += int(source_id != str(mapped["id"]))
    return result


def clinical_identity(row):
    citizen = (row["patient_citizen_id"] or "").strip()
    if citizen in ("-", "—"):
        citizen = ""
    return (row["record_code"], citizen, row["patient_name"])


def medical_identity(source, target):
    key = clinical_identity

    original, migrated = {}, {}
    for rows, index in ((source, original), (target, migrated)):
        for row in rows:
            if row["record_code"]:
                index.setdefault(key(row), []).append(row["id"])
    unique = {k for k in original.keys() & migrated.keys()
              if len(original[k]) == len(migrated[k]) == 1}
    return {"uniquely_matched": len(unique),
            "different_local_id": sum(str(original[k][0]) != str(migrated[k][0]) for k in unique),
            "source_without_unique_match": len(source) - len(unique)}


def medical_relations(source, target):
    """Compare clinical fields and foreign keys through verified identities."""
    records = {}
    for record in target["medical_records"]:
        records.setdefault(clinical_identity(record), []).append(record)
    user_links = {str(source): str(local) for source, local in
                  medic_links(source["user_rh"], target["user_rh"]).items()}

    def expected_user(user_id):
        if user_id is None:
            return None, True
        mapped = user_links.get(str(user_id))
        return mapped, mapped is not None

    teams = {}
    for link in target["medical_record_assistants"]:
        teams.setdefault(str(link["medical_record_id"]), set()).add(str(link["assistant_user_id"]))

    result = {"matched_records": 0, "unresolved_records": 0,
              "field_differences": {}, "foreign_key_differences": {}, "unresolved_users": {},
              "assistant_covered_by_team": 0, "local_assistant_only": 0, "doctor_difference_recency": {},
              "visibility_transitions": {}}

    def recency(original, local):
        try:
            before = datetime.fromisoformat(str(original))
            after = datetime.fromisoformat(str(local))
            return "source_newer" if before > after else "local_newer" if after > before else "equal"
        except (ValueError, TypeError):
            return "unknown"
    teams = {}
    for link in target["medical_record_assistants"]:
        teams.setdefault(str(link["medical_record_id"]), set()).add(str(link["assistant_user_id"]))
    for record in source["medical_records"]:
        matches = records.get(clinical_identity(record), []) if record["record_code"] else []
        if len(matches) != 1:
            result["unresolved_records"] += 1
            continue
        local = matches[0]
        result["matched_records"] += 1
        for field in FIELDS["medical_records"][1:]:
            if field in ("doctor_id", "assistant_id"):
                expected, verified = expected_user(record[field])
                if field == "assistant_id" and expected is None and verified and normalized(local[field]) in teams.get(str(local["id"]), set()):
                    result["local_assistant_only"] += 1
                    continue
                if not verified:
                    counts = result["unresolved_users"]
                elif expected != normalized(local[field]):
                    if field == "assistant_id" and expected in teams.get(str(local["id"]), set()):
                        result["assistant_covered_by_team"] += 1
                        continue
                    counts = result["foreign_key_differences"]
                    if field == "doctor_id":
                        age = recency(record.get("updated_at"), local.get("updated_at"))
                        result["doctor_difference_recency"][age] = result["doctor_difference_recency"].get(age, 0) + 1
                else:
                    continue
            elif field == "patient_citizen_id" and clinical_identity(record)[1] == clinical_identity(local)[1]:
                continue
            elif normalized(record[field]) != normalized(local[field]):
                counts = result["field_differences"]
                if field == "visibility_scope":
                    transition = f"{record[field] or 'null'} -> {local[field] or 'null'}"
                    result["visibility_transitions"][transition] = result["visibility_transitions"].get(transition, 0) + 1
            else:
                continue
            counts[field] = counts.get(field, 0) + 1
    return result


def missing_profiles(source, target):
    by_id = {str(row["id"]): row for row in target}
    candidates = []
    for original in source:
        local = by_id.get(str(original["id"]))
        if not local or not original["citizen_id"]:
            continue
        if any(original[field] != local[field] for field in ("citizen_id", "full_name", "unit_code")):
            continue
        changes = {field: original[field] for field in ("tanggal_lahir_ic", "jenis_kelamin")
                   if original[field] not in (None, "") and local[field] in (None, "")}
        if changes:
            candidates.append({"id": local["id"], "citizen": local["citizen_id"],
                               "name": local["full_name"], "unit": local["unit_code"], **changes})
    return candidates


def fill_profiles(command, candidates, commit):
    if not candidates:
        return
    payload = json.dumps(candidates, ensure_ascii=True).replace("'", "''")
    sql = f"""SET standard_conforming_strings=on; BEGIN;
      WITH incoming AS (
        SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
        AS x(id integer,citizen text,name text,unit text,tanggal_lahir_ic date,jenis_kelamin text)
      ), updated AS (
        UPDATE user_rh u SET
          tanggal_lahir_ic=coalesce(u.tanggal_lahir_ic,i.tanggal_lahir_ic),
          jenis_kelamin=CASE WHEN coalesce(u.jenis_kelamin,'')='' THEN i.jenis_kelamin ELSE u.jenis_kelamin END
        FROM incoming i WHERE u.id=i.id AND u.citizen_id=i.citizen AND u.full_name=i.name
          AND u.unit_code IS NOT DISTINCT FROM i.unit
          AND ((u.tanggal_lahir_ic IS NULL AND i.tanggal_lahir_ic IS NOT NULL)
            OR (coalesce(u.jenis_kelamin,'')='' AND i.jenis_kelamin IS NOT NULL))
        RETURNING u.id
      ) SELECT count(*) FROM updated;
      {'COMMIT' if commit else 'ROLLBACK'};"""
    result = subprocess.run(command, input=sql, text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError("Profile update failed; transaction rolled back")
    print("Committed profiles:" if commit else "Rollback test profiles:",
          next((line for line in result.stdout.splitlines() if line.isdigit()), "unknown"))


def assistant_identity(source, target):
    identity = clinical_identity

    def unique_index(rows, key):
        index = {}
        for row in rows:
            index.setdefault(key(row), []).append(row)
        return {k: values[0] for k, values in index.items() if len(values) == 1}

    local_records = unique_index(target["medical_records"], identity)
    original_records = {r["id"]: r for r in source["medical_records"]}
    local_users = unique_index(target["user_rh"], lambda r: (r["citizen_id"], r["unit_code"]))
    local_names = unique_index(target["user_rh"], lambda r: (r["full_name"], r["unit_code"]))
    original_users = {r["id"]: r for r in source["user_rh"]}
    mapped_users = medic_links(source["user_rh"], target["user_rh"])
    target_users = {r["id"]: r for r in target["user_rh"]}
    local_links = {(r["medical_record_id"], r["assistant_user_id"])
                   for r in target["medical_record_assistants"]}
    counts = {"matched": 0, "missing_link": 0, "unresolved_record_or_user": 0,
              "unresolved_record": 0, "unresolved_user": 0}
    user_diagnostics = {}
    additions = {}
    for link in source["medical_record_assistants"]:
        record = original_records.get(link["medical_record_id"])
        user = original_users.get(link["assistant_user_id"])
        local_record = local_records.get(identity(record)) if record else None
        local_user = None
        if user:
            if user["citizen_id"]:
                local_user = local_users.get((user["citizen_id"], user["unit_code"]))
            else:
                local_user = local_names.get((user["full_name"], user["unit_code"]))
                if local_user and str(local_user["id"]) != str(user["id"]):
                    local_user = None
        if not local_user and user:
            local_user = target_users.get(mapped_users.get(user["id"]))
        if not local_record or not local_user:
            counts["unresolved_record_or_user"] += 1
            counts["unresolved_record"] += int(not local_record)
            counts["unresolved_user"] += int(not local_user)
            if not local_user:
                same_id = next((u for u in target["user_rh"] if user and str(u["id"]) == str(user["id"])), None)
                citizen_matches = [u for u in target["user_rh"] if user and user["citizen_id"]
                                   and u["citizen_id"] == user["citizen_id"]]
                if len(citizen_matches) == 1 and citizen_matches[0]["full_name"] == user["full_name"]:
                    user_diagnostics["unique_citizen_name_other_unit"] = (
                        user_diagnostics.get("unique_citizen_name_other_unit", 0) + 1)
                if not user:
                    reason = "source_user_missing"
                elif not same_id:
                    reason = "target_id_missing"
                elif user["citizen_id"] and same_id["citizen_id"] == user["citizen_id"]:
                    reason = "same_id_citizen_different_unit_or_duplicate"
                elif same_id["full_name"] == user["full_name"]:
                    reason = "same_name_different_citizen_or_unit"
                else:
                    reason = "identity_differs"
                user_diagnostics[reason] = user_diagnostics.get(reason, 0) + 1
        elif (local_record["id"], local_user["id"]) in local_links:
            counts["matched"] += 1
        else:
            counts["missing_link"] += 1
            pair = (local_record["id"], local_user["id"])
            if local_record["record_code"]:
                additions[pair] = {
                    "record_id": pair[0], "user_id": pair[1],
                    "code": local_record["record_code"], "patient": local_record["patient_name"],
                    "patient_citizen": local_record["patient_citizen_id"],
                    "citizen": local_user["citizen_id"] if user["citizen_id"] else None,
                    "full_name": local_user["full_name"], "unit": local_user["unit_code"],
                    "sort_order": link["sort_order"],
                }
    counts["user_diagnostics"] = user_diagnostics
    return counts, list(additions.values())


def assistant_order(source, target, unlinked):
    """Compare team order only where every linked identity is uniquely verified."""
    def grouped(rows, key):
        result = {}
        for row in rows:
            result.setdefault(row[key], []).append(row)
        return result

    records = grouped(target["medical_records"], "record_code")
    mapping = medic_links(source["user_rh"], target["user_rh"])
    source_teams = grouped(source["medical_record_assistants"], "medical_record_id")
    target_teams = grouped(target["medical_record_assistants"], "medical_record_id")
    unlinked_records = {row["medical_record_id"] for row in unlinked}
    counts = {"verified": 0, "different_order": 0, "incomplete_identity": 0,
              "different_members": 0, "ambiguous_order": 0}
    for record in source["medical_records"]:
        candidates = [row for row in records.get(record["record_code"], [])
                      if clinical_identity(row) == clinical_identity(record)]
        if len(candidates) != 1:
            continue
        local_id = candidates[0]["id"]
        original = source_teams.get(record["id"], [])
        local = target_teams.get(local_id, [])
        if not original or local_id in unlinked_records:
            continue
        mapped = []
        for link in original:
            uid = mapping.get(link["assistant_user_id"])
            if uid is None:
                break
            mapped.append((link["sort_order"], uid))
        if len(mapped) != len(original):
            counts["incomplete_identity"] += 1
            continue
        if {uid for _, uid in mapped} != {link["assistant_user_id"] for link in local}:
            counts["different_members"] += 1
            continue
        local_order = [(link["sort_order"], link["assistant_user_id"]) for link in local]
        if (len({order for order, _ in mapped}) != len(mapped)
                or len({order for order, _ in local_order}) != len(local_order)):
            counts["ambiguous_order"] += 1
            continue
        counts["verified"] += 1
        if [uid for _, uid in sorted(mapped)] != [uid for _, uid in sorted(local_order)]:
            counts["different_order"] += 1
    return counts


def historical_assistants(source, target, unlinked):
    identity = clinical_identity

    records = {}
    for row in target["medical_records"]:
        records.setdefault(identity(row), []).append(row)
    originals = {r["id"]: r for r in source["medical_records"]}
    users = {r["id"]: r for r in source["user_rh"]}
    mapping = medic_links(source["user_rh"], target["user_rh"])
    linked_users = {r["id"]: r for r in target["user_rh"]}
    linked = {}
    for row in target["medical_record_assistants"]:
        if user := linked_users.get(row["assistant_user_id"]):
            linked.setdefault(row["medical_record_id"], []).append(user)
    historical = {}
    for row in unlinked:
        historical.setdefault(row["medical_record_id"], []).append(row)
    additions = {}
    for link in source["medical_record_assistants"]:
        original = originals.get(link["medical_record_id"])
        user = users.get(link["assistant_user_id"])
        if not original or not user or not original["record_code"] or not user["full_name"]:
            continue
        matches = records.get(identity(original), [])
        if len(matches) != 1:
            continue
        record = matches[0]
        local_id = record["id"]
        citizen, name = user["citizen_id"] or None, user["full_name"]
        def same_person(person):
            return (person["citizen_id"] == citizen if citizen else
                    person.get("full_name") == name)
        if (any(p["id"] == mapping.get(user["id"]) for p in linked.get(local_id, []))
                or any(same_person(p) for p in linked.get(local_id, []) + historical.get(local_id, []))):
            continue
        additions[(local_id, citizen or name)] = {
            "record_id": local_id, "code": record["record_code"], "patient": record["patient_name"],
            "patient_citizen": record["patient_citizen_id"], "name": name, "citizen": citizen,
            "sort_order": link["sort_order"],
        }
    return list(additions.values())


def restore_history(command, additions, commit):
    if not additions:
        return
    payload = json.dumps(additions, ensure_ascii=True).replace("'", "''")
    sql = f"""SET standard_conforming_strings=on; BEGIN;
      LOCK TABLE medical_record_unlinked_assistants IN SHARE ROW EXCLUSIVE MODE;
      WITH incoming AS (
        SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
        AS x(record_id integer,code text,patient text,patient_citizen text,name text,citizen text,sort_order integer)
      ), verified AS (
        SELECT i.* FROM incoming i JOIN medical_records r ON r.id=i.record_id
        WHERE r.record_code=i.code AND r.patient_name IS NOT DISTINCT FROM i.patient
          AND r.patient_citizen_id IS NOT DISTINCT FROM i.patient_citizen
          AND NOT EXISTS (SELECT 1 FROM medical_record_unlinked_assistants a WHERE a.medical_record_id=i.record_id
            AND ((i.citizen IS NOT NULL AND a.citizen_id=i.citizen) OR a.full_name=i.name))
          AND NOT EXISTS (SELECT 1 FROM medical_record_assistants a JOIN user_rh u ON u.id=a.assistant_user_id
            WHERE a.medical_record_id=i.record_id AND ((i.citizen IS NOT NULL AND u.citizen_id=i.citizen)
              OR (i.citizen IS NULL AND u.full_name=i.name)))
      ), numbered AS (
        SELECT v.*, coalesce((SELECT max(s) FROM (
          SELECT sort_order AS s FROM medical_record_assistants WHERE medical_record_id=v.record_id
          UNION ALL SELECT sort_order FROM medical_record_unlinked_assistants WHERE medical_record_id=v.record_id
        ) orders),0) + row_number() OVER (PARTITION BY record_id ORDER BY sort_order,name) AS new_order
        FROM verified v
      ), inserted AS (
        INSERT INTO medical_record_unlinked_assistants(medical_record_id,full_name,citizen_id,sort_order)
        SELECT record_id,name,citizen,new_order::integer FROM numbered RETURNING id
      ) SELECT count(*) FROM inserted;
      {'COMMIT' if commit else 'ROLLBACK'};"""
    result = subprocess.run(command, input=sql, text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError("Historical assistant restoration failed; transaction rolled back")
    print("Committed historical names:" if commit else "Rollback test historical names:",
          next((line for line in result.stdout.splitlines() if line.isdigit()), "unknown"))


def restore_assistants(command, additions, commit):
    if not additions:
        return
    payload = json.dumps(additions, ensure_ascii=True).replace("'", "''")
    sql = f"""SET standard_conforming_strings=on; BEGIN;
      LOCK TABLE medical_record_assistants IN SHARE ROW EXCLUSIVE MODE;
      WITH incoming AS (
        SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
        AS x(record_id integer,user_id integer,code text,patient text,patient_citizen text,
             citizen text,full_name text,unit text,sort_order integer)
      ), verified AS (
        SELECT i.* FROM incoming i JOIN medical_records r ON r.id=i.record_id
          JOIN user_rh u ON u.id=i.user_id
        WHERE r.record_code=i.code AND r.patient_name IS NOT DISTINCT FROM i.patient
          AND r.patient_citizen_id IS NOT DISTINCT FROM i.patient_citizen
          AND ((i.citizen IS NOT NULL AND u.citizen_id=i.citizen)
               OR (i.citizen IS NULL AND u.full_name=i.full_name))
          AND u.unit_code IS NOT DISTINCT FROM i.unit
          AND NOT EXISTS (SELECT 1 FROM medical_record_assistants a
                          WHERE a.medical_record_id=i.record_id AND a.assistant_user_id=i.user_id)
      ), numbered AS (
        SELECT v.*, coalesce((SELECT max(a.sort_order) FROM medical_record_assistants a
            WHERE a.medical_record_id=v.record_id),0)
            + row_number() OVER (PARTITION BY record_id ORDER BY sort_order,user_id) AS new_order
        FROM verified v
      ), inserted AS (
        INSERT INTO medical_record_assistants (medical_record_id,assistant_user_id,sort_order)
        SELECT record_id,user_id,new_order::integer FROM numbered RETURNING id
      ) SELECT count(*) FROM inserted;
      {'COMMIT' if commit else 'ROLLBACK'};"""
    result = subprocess.run(command, input=sql, text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError("Assistant restoration failed; transaction rolled back")
    print("Committed assistant links:" if commit else "Rollback test links:",
          next((line for line in result.stdout.splitlines() if line.isdigit()), "unknown"))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--apply-assistant-links", action="store_true",
                        help="Insert only missing links with revalidated clinical and citizen identity")
    parser.add_argument("--check-assistant-links", action="store_true",
                        help="Test verified inserts in a transaction and roll back")
    parser.add_argument("--check-profiles", action="store_true", help="Test missing profile field fills and roll back")
    parser.add_argument("--fill-profiles", action="store_true", help="Fill verified empty profile fields only")
    parser.add_argument("--check-history", action="store_true", help="Test historical names without committing")
    parser.add_argument("--restore-history", action="store_true", help="Restore names without linking uncertain accounts")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    source = json.loads(subprocess.check_output(
        ["php", str(Path(__file__).with_suffix(".php")), json.dumps(AUDIT_FIELDS)], text=True))
    command = ["docker", "exec", "-i", args.container, "sh", "-c",
               'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -At']
    result, targets = {}, {}
    for table, fields in FIELDS.items():
        columns = ",".join(f'"{field}"' for field in AUDIT_FIELDS[table])
        sql = f'SELECT coalesce(json_agg(x),\'[]\') FROM (SELECT {columns} FROM public."{table}" ORDER BY id) x;'
        target = json.loads(subprocess.check_output(command, input=sql, text=True))
        targets[table] = target
        result[table] = compare(source[table], target, fields)
        if table == "medical_records":
            result[table]["clinical_identity"] = medical_identity(source[table], target)
    result["medical_records"]["verified_relations"] = medical_relations(source, targets)
    sales_links = json.loads(subprocess.check_output(command, input="""
        SELECT coalesce(json_agg(x),'[]') FROM (
          SELECT l.source_id,l.local_sale_id,l.tx_hash,l.source_snapshot->>'medic_user_id' AS mapped_medic_id
          FROM ems2_pharmacy_sale_links l JOIN sales s ON s.id=l.local_sale_id AND s.tx_hash=l.tx_hash
        ) x;
    """, text=True))
    result["sales"]["verified_links"] = sales_identity_links(source["sales"], targets["sales"], sales_links)
    counts, additions = assistant_identity(source, targets)
    result["medical_record_assistants"]["identity_links"] = counts
    profiles = missing_profiles(source["user_rh"], targets["user_rh"])
    result["user_rh"]["verified_empty_profiles"] = len(profiles)
    if args.check_profiles or args.fill_profiles:
        fill_profiles(command, profiles, args.fill_profiles)
    unlinked = json.loads(subprocess.check_output(command, input="""SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT medical_record_id,full_name,citizen_id FROM medical_record_unlinked_assistants WHERE resolved_user_id IS NULL) x;""", text=True))
    result["medical_record_assistants"]["team_order"] = assistant_order(source, targets, unlinked)
    history = historical_assistants(source, targets, unlinked)
    result["medical_record_assistants"]["missing_historical_names"] = len(history)
    if args.check_history or args.restore_history:
        restore_history(command, history, args.restore_history)
    if args.apply_assistant_links or args.check_assistant_links:
        restore_assistants(command, additions, args.apply_assistant_links)
    print(json.dumps(result, indent=2))
    # Differences can reflect legitimate independent writes and require review.
    return int(any(row["missing_ids"] or row["field_differences"] for row in result.values()))


if __name__ == "__main__":
    raise SystemExit(main())

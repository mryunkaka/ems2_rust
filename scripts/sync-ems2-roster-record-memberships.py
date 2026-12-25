#!/usr/bin/env python3
"""Refresh source roster membership and verified medical team assignments."""
import argparse
import json
import os
from pathlib import Path
import subprocess
from ems2_staff_identity import medic_links

ROOT = Path(__file__).resolve().parents[1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true")
    parser.add_argument("--container", default="ems2-rust-postgres")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    export = json.loads(subprocess.check_output(
        ["php", str(ROOT / "scripts/export-ems2-roster-record-memberships.php")], text=True))
    command = ["docker", "exec", "-i", args.container, "sh", "-c",
               'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq']

    def read(sql):
        return json.loads(subprocess.check_output(command, text=True, input=sql))

    if not read("SELECT to_json(to_regclass('ems2_roster_record_assignments') IS NOT NULL);"):
        print("Roster assignment migration has not run yet")
        return

    target = read("""BEGIN READ ONLY; SELECT json_build_object(
      'users',(SELECT coalesce(json_agg(u),'[]') FROM (SELECT id,full_name,citizen_id,unit_code,
        kode_nomor_induk_rs,tanggal_masuk,tanggal_lahir_ic,no_hp_ic FROM user_rh) u),
      'members',(SELECT coalesce(json_agg(m),'[]') FROM (SELECT source_id,record_code,doctor_user_id,
        operation_type FROM ems2_roster_record_memberships) m),
      'center_records',(SELECT coalesce(json_agg(r),'[]') FROM
        (SELECT record_code,patient_name FROM medical_records WHERE source_provider='medical_center'
          AND coalesce(visibility_scope,'standard')='standard') r),
      'assignments',(SELECT coalesce(json_agg(a),'[]') FROM
        (SELECT source_id,user_id,role FROM ems2_roster_record_assignments) a)); ROLLBACK;""")
    links = medic_links(export["users"], target["users"])
    center_records = {row["record_code"]: row for row in target["center_records"] if row["record_code"]}
    members = {}
    codes = set()
    unresolved = 0
    for row in export["records"]:
        sid, code = int(row["id"]), row["record_code"]
        if sid in members or not code or not code.strip() or code in codes:
            raise ValueError("Invalid source roster record membership")
        if code in center_records and (row["patient_name"] or "").strip().casefold() != (
                center_records[code]["patient_name"] or "").strip().casefold():
            raise ValueError("Source roster patient identity mismatch; mapping preserved")
        codes.add(code)
        doctor = int(row["doctor_id"]) if row["doctor_id"] is not None else None
        mapped = links.get(doctor)
        unresolved += int(doctor is not None and mapped is None)
        members[sid] = {"source_id": sid, "record_code": code, "doctor_user_id": mapped,
                        "operation_type": row["operasi_type"]}
    if not members:
        raise ValueError("Empty source roster")
    assignments = set()
    for sid, member in members.items():
        if member["doctor_user_id"] is not None:
            assignments.add((sid, member["doctor_user_id"], "dpjp"))
    for row in export["assistants"]:
        sid, user = int(row["medical_record_id"]), int(row["assistant_user_id"])
        if sid not in members:
            continue
        if user not in links:
            unresolved += 1
            continue
        assignments.add((sid, links[user], "assistant"))
    current = {int(r["source_id"]): r for r in target["members"]}
    previous = {(int(r["source_id"]), int(r["user_id"]), r["role"]) for r in target["assignments"]}
    if current and len(members) < len(current) * .8:
        raise ValueError("Source roster membership decreased by more than 20 percent")
    changed = sum(current.get(key) != row for key, row in members.items())
    print(f"Roster memberships source={len(members)} changed={changed} removed={len(current.keys()-members.keys())} "
          f"assignments={len(assignments)} unresolved={unresolved} "
          f"assignment_changes={len(assignments ^ previous)}")
    if not args.apply or (not changed and current.keys() == members.keys() and assignments == previous):
        return
    if unresolved:
        raise ValueError("Unresolved source medical team identities; existing roster mapping preserved")
    payload = json.dumps({"members": list(members.values()), "assignments": [
        {"source_id": sid, "user_id": uid, "role": role} for sid, uid, role in sorted(assignments)
    ]}, ensure_ascii=True).replace("'", "''")
    sql = f"""SET standard_conforming_strings=on; BEGIN;
      SELECT pg_advisory_xact_lock(1804202623);
      CREATE TEMP TABLE incoming ON COMMIT DROP AS SELECT * FROM jsonb_to_recordset(
        '{payload}'::jsonb->'members') AS x(source_id integer,record_code text,doctor_user_id integer,operation_type text);
      DELETE FROM ems2_roster_record_memberships m WHERE NOT EXISTS
        (SELECT 1 FROM incoming i WHERE i.source_id=m.source_id AND i.record_code=m.record_code);
      INSERT INTO ems2_roster_record_memberships(source_id,record_code,doctor_user_id,operation_type)
        SELECT source_id,record_code,doctor_user_id,operation_type FROM incoming WHERE true
        ON CONFLICT(source_id) DO UPDATE SET doctor_user_id=excluded.doctor_user_id,
          operation_type=excluded.operation_type,captured_at=CURRENT_TIMESTAMP
          WHERE (ems2_roster_record_memberships.doctor_user_id,ems2_roster_record_memberships.operation_type)
            IS DISTINCT FROM (excluded.doctor_user_id,excluded.operation_type);
      DELETE FROM ems2_roster_record_assignments;
      INSERT INTO ems2_roster_record_assignments(source_id,user_id,role)
        SELECT source_id,user_id,role FROM jsonb_to_recordset('{payload}'::jsonb->'assignments')
        AS x(source_id integer,user_id integer,role text);
      COMMIT;"""
    subprocess.run(command, input=sql, text=True, check=True, stdout=subprocess.DEVNULL)


if __name__ == "__main__":
    main()

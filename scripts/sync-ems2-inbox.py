#!/usr/bin/env python3
"""Restore source inbox entries for verified matching accounts, preserving local read state."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess


def unit_code(value):
    value = (value or "").lower()
    return value if value in ("roxwood", "alta") else "roxwood"


def same_account(source, target):
    if not target or unit_code(source.get("unit_code")) != unit_code(target.get("unit_code")):
        return False
    citizen = source.get("citizen_id")
    return bool(citizen and citizen == target.get("citizen_id")) or (
        source.get("full_name") == target.get("full_name")
        and citizen == target.get("citizen_id")
    )


def resolve_account(source, targets_by_id, targets_by_citizen):
    if not source:
        return None
    same_id = targets_by_id.get(int(source["id"]))
    if same_account(source, same_id):
        return same_id
    citizen = source.get("citizen_id")
    matches = [
        target for target in targets_by_citizen.get(citizen, []) if citizen
        if target.get("full_name") == source.get("full_name")
        and unit_code(target.get("unit_code")) == unit_code(source.get("unit_code"))
    ]
    if matches:
        return matches[0] if len(matches) == 1 else None
    fields = ("full_name", "tanggal_lahir_ic", "no_hp_ic", "kode_nomor_induk_rs")
    if not all(source.get(field) for field in fields):
        return None
    corroborated = [
        target for target in targets_by_id.values()
        if unit_code(target.get("unit_code")) == unit_code(source.get("unit_code"))
        and all(target.get(field) == source[field] for field in fields)
    ]
    return corroborated[0] if len(corroborated) == 1 else None


def quarantine_entry(row, user):
    identity = [row["user_id"], (user or {}).get("full_name"), (user or {}).get("citizen_id"),
                (user or {}).get("unit_code")]
    digest = hashlib.sha256(json.dumps(identity, ensure_ascii=True).encode()).hexdigest()
    return dict(row, identity_digest=digest,
                reason="account_mismatch" if user else "missing_source_account")


def reconciliation_sql(rows, apply, quarantined=()):
    payload = json.dumps(rows, ensure_ascii=True).replace("'", "''")
    quarantine = json.dumps(quarantined, ensure_ascii=True).replace("'", "''")
    finish = "COMMIT" if apply else "ROLLBACK"
    insert = """DO $$ DECLARE item record; new_id integer;
      BEGIN
        FOR item IN SELECT i.* FROM incoming i WHERE NOT EXISTS
          (SELECT 1 FROM ems2_inbox_imports m WHERE m.source_id=i.id) ORDER BY i.id LOOP
          INSERT INTO user_inbox(user_id,title,message,type,is_read,created_at)
            VALUES(item.user_id,item.title,item.message,item.type,item.is_read,item.created_at) RETURNING id INTO new_id;
          INSERT INTO ems2_inbox_imports(source_id,inbox_id) VALUES(item.id,new_id);
        END LOOP;
      END $$;""" if apply else """
      SELECT 'would_insert=' || count(*) FROM incoming i WHERE NOT EXISTS
        (SELECT 1 FROM ems2_inbox_imports m WHERE m.source_id=i.id);"""
    return f"""SET standard_conforming_strings=on; BEGIN;
      SELECT pg_advisory_xact_lock(1804202621) IS NOT NULL;
      CREATE TEMP TABLE incoming ON COMMIT DROP AS SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
        AS x(id bigint,user_id integer,title text,message text,type text,is_read smallint,created_at timestamp,
             expected_name text,expected_citizen text,expected_unit text,verify_extended boolean,
             expected_dob date,expected_phone text,expected_employee text);
      CREATE TEMP TABLE quarantined ON COMMIT DROP AS SELECT * FROM jsonb_to_recordset('{quarantine}'::jsonb)
        AS x(id bigint,user_id bigint,title text,message text,type text,is_read smallint,created_at timestamp,
             identity_digest text,reason text);
      DO $$ BEGIN
        IF EXISTS (SELECT 1 FROM incoming i LEFT JOIN user_rh u ON u.id=i.user_id
          WHERE u.id IS NULL OR (u.full_name,u.citizen_id,
            CASE WHEN lower(u.unit_code) IN ('roxwood','alta') THEN lower(u.unit_code) ELSE 'roxwood' END)
            IS DISTINCT FROM (i.expected_name,i.expected_citizen,i.expected_unit))
        THEN RAISE EXCEPTION 'Account identity changed during import'; END IF;
        IF EXISTS (SELECT 1 FROM incoming i JOIN user_rh u ON u.id=i.user_id
          WHERE i.verify_extended AND (u.tanggal_lahir_ic,u.no_hp_ic,u.kode_nomor_induk_rs)
            IS DISTINCT FROM (i.expected_dob,i.expected_phone,i.expected_employee))
        THEN RAISE EXCEPTION 'Corroborated account identity changed during import'; END IF;
        IF EXISTS (SELECT 1 FROM incoming i JOIN ems2_inbox_imports m ON m.source_id=i.id
          JOIN user_inbox u ON u.id=m.inbox_id WHERE u.user_id IS DISTINCT FROM i.user_id)
        THEN RAISE EXCEPTION 'Existing inbox mapping belongs to a different account'; END IF;
      END $$;
      CREATE TEMP TABLE matches ON COMMIT DROP AS
        WITH src AS (
          SELECT i.*,row_number() OVER (PARTITION BY user_id,title,message,type,created_at ORDER BY id) AS n
          FROM incoming i WHERE NOT EXISTS (SELECT 1 FROM ems2_inbox_imports m WHERE m.source_id=i.id)
        ), dst AS (
          SELECT u.*,row_number() OVER (PARTITION BY user_id,title,message,type,created_at ORDER BY id) AS n
          FROM user_inbox u WHERE NOT EXISTS (SELECT 1 FROM ems2_inbox_imports m WHERE m.inbox_id=u.id)
        )
        SELECT s.id AS source_id,d.id AS inbox_id FROM src s JOIN dst d
          ON (s.user_id,s.title,s.message,s.type,s.created_at,s.n)
             IS NOT DISTINCT FROM (d.user_id,d.title,d.message,d.type,d.created_at,d.n);
      WITH linked AS (INSERT INTO ems2_inbox_imports(source_id,inbox_id)
        SELECT source_id,inbox_id FROM matches RETURNING source_id)
        SELECT 'linked=' || count(*) FROM linked;
      {insert}
      INSERT INTO ems2_inbox_quarantine
        (source_id,source_user_id,identity_digest,reason,title,message,type,is_read,created_at)
        SELECT id,user_id,identity_digest,reason,title,message,type,is_read,created_at FROM quarantined
        ON CONFLICT (source_id) DO UPDATE SET source_user_id=EXCLUDED.source_user_id,
          identity_digest=EXCLUDED.identity_digest,reason=EXCLUDED.reason,title=EXCLUDED.title,
          message=EXCLUDED.message,type=EXCLUDED.type,is_read=EXCLUDED.is_read,created_at=EXCLUDED.created_at,
          resolved_at=NULL,captured_at=CURRENT_TIMESTAMP
        WHERE (ems2_inbox_quarantine.source_user_id,ems2_inbox_quarantine.identity_digest,
          ems2_inbox_quarantine.reason,ems2_inbox_quarantine.title,ems2_inbox_quarantine.message,
          ems2_inbox_quarantine.type,ems2_inbox_quarantine.is_read,ems2_inbox_quarantine.created_at,
          ems2_inbox_quarantine.resolved_at) IS DISTINCT FROM
          (EXCLUDED.source_user_id,EXCLUDED.identity_digest,EXCLUDED.reason,EXCLUDED.title,
           EXCLUDED.message,EXCLUDED.type,EXCLUDED.is_read,EXCLUDED.created_at,NULL);
      UPDATE ems2_inbox_quarantine q SET resolved_at=CURRENT_TIMESTAMP
        FROM incoming i JOIN ems2_inbox_imports m ON m.source_id=i.id
        LEFT JOIN user_inbox u ON u.id=m.inbox_id
        WHERE q.source_id=i.id AND q.resolved_at IS NULL AND (m.inbox_id IS NULL OR u.user_id=i.user_id);
      SELECT 'covered=' || count(*) FROM incoming i JOIN ems2_inbox_imports m ON m.source_id=i.id;
      SELECT 'quarantined=' || count(*) FROM quarantined;
      {finish};"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    source = json.loads(subprocess.check_output(
        ["php", str(Path(__file__).with_suffix(".php").with_name("export-ems2-inbox.php"))], text=True))
    command = ["docker", "exec", "-i", args.container, "sh", "-c",
               'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq']
    def query(sql):
        result = subprocess.run(command, input=sql, text=True, capture_output=True)
        if result.returncode:
            raise RuntimeError("PostgreSQL inbox reconciliation failed")
        return result.stdout
    users = json.loads(query("SELECT coalesce(json_agg(x),'[]') FROM (SELECT id,full_name,citizen_id,unit_code,tanggal_lahir_ic,no_hp_ic,kode_nomor_induk_rs FROM user_rh) x;"))
    target = {int(u["id"]): u for u in users}
    by_citizen = {}
    for user in users:
        if user.get("citizen_id"):
            by_citizen.setdefault(user["citizen_id"], []).append(user)
    source_users = {int(u["id"]): u for u in source["users"]}
    verified = {}
    for user in source["users"]:
        uid = int(user["id"])
        other = resolve_account(user, target, by_citizen)
        if other:
            verified[uid] = other
    rows = []
    quarantined = []
    for row in source["inbox"]:
        if int(row["user_id"]) not in verified:
            quarantined.append(quarantine_entry(row, source_users.get(int(row["user_id"]))))
            continue
        account = verified[int(row["user_id"])]
        rows.append(dict(row, user_id=account["id"], expected_name=account["full_name"], expected_citizen=account["citizen_id"],
                         expected_unit=unit_code(account["unit_code"]),
                         verify_extended=not same_account(source_users[int(row["user_id"])], account),
                         expected_dob=account.get("tanggal_lahir_ic"), expected_phone=account.get("no_hp_ic"),
                         expected_employee=account.get("kode_nomor_induk_rs")))
    if len({int(r["id"]) for r in rows}) != len(rows):
        raise ValueError("Duplicate source inbox IDs")
    result = query(reconciliation_sql(rows, args.apply, quarantined))
    print(f"Source={len(source['inbox'])} verified={len(rows)} unresolved_accounts={len(quarantined)}")
    print(result.strip())
    print("Committed" if args.apply else "Dry run rolled back")


if __name__ == "__main__":
    main()

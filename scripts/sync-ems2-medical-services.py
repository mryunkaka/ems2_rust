#!/usr/bin/env python3
"""Synchronize EMS2 service sales while preserving local changes and deleted records."""
import argparse
import collections
import json
import os
from pathlib import Path
import re
import subprocess

from ems2_staff_identity import medic_links

ROOT = Path(__file__).resolve().parents[1]
FIELDS = ("service_type", "service_detail", "operasi_tingkat", "medicine_usage", "patient_name",
          "location", "qty", "price", "total", "payment_type", "medic_name", "medic_jabatan",
          "created_at", "unit_code")
EXCLUDED = "ARRAY['id','billing_amount','cash_amount','doctor_share','team_share']"


def service_name(value):
    name = (value or "").split(",", 1)[0].strip().casefold()
    return re.sub(r"^(dr|dokter)\.?\s+", "", name)


def historical_members(sales, source_users, local_users, aliases=()):
    accounts = medic_links(source_users, local_users)
    by_name = collections.defaultdict(list)
    by_alias = collections.defaultdict(set)
    def exact_name(value):
        return " ".join((value or "").casefold().split())

    def unit(value):
        return (value or "roxwood").strip().casefold()

    for alias in aliases:
        if exact_name(alias["medic_name"]) and alias["user_id"]:
            by_alias[(exact_name(alias["medic_name"]), unit(alias["unit_code"]))].add(int(alias["user_id"]))
    for user in source_users:
        name = service_name(user["full_name"])
        if name:
            by_name[(name, unit(user["unit_code"]))].append(user)
    members = []
    for sale in sales:
        key = (service_name(sale["medic_name"]), unit(sale["unit_code"]))
        matches = by_name[key]
        candidates = {int(user["id"]) for user in matches}
        candidates.update(by_alias[(exact_name(sale["medic_name"]), unit(sale["unit_code"]))])
        if len(candidates) != 1:
            continue
        source_id = next(iter(candidates))
        if source_id not in accounts:
            continue
        role = {"dpjp": "doctor", "tim operasi": "team"}.get(
            (sale["medic_jabatan"] or "").strip().casefold(), "recorder")
        members.append((int(sale["id"]), accounts[source_id], role))
    return members


def member_sql(members):
    if not members:
        return ""
    values = ",".join(f"({int(sale)},{int(user)},'{role}')" for sale, user, role in members
                      if role in ("doctor", "team", "recorder"))
    if not values:
        return ""
    return f"""
    WITH inserted AS (
    INSERT INTO ems_service_team_members (sale_id,user_id,member_role,share_amount)
      SELECT s.id,m.user_id,m.role,CASE WHEN s.payment_type='cash' THEN s.total ELSE 0 END
      FROM (VALUES {values}) AS m(source_id,user_id,role)
      JOIN ems2_medical_service_links l ON l.source_id=m.source_id AND NOT l.source_deleted
      JOIN ems_sales s ON s.id=l.local_sale_id
      WHERE to_jsonb(s) - {EXCLUDED}=l.source_snapshot
        AND NOT EXISTS (SELECT 1 FROM ems_service_team_members t WHERE t.sale_id=s.id)
    ON CONFLICT (sale_id,user_id) DO NOTHING RETURNING sale_id
    ) SELECT 'historical_members_added='||count(*) FROM inserted;
    """


def payment_columns_sql():
    return f"""
    WITH repaired AS (
      UPDATE ems_sales s SET
        cash_amount=CASE WHEN s.payment_type='cash' THEN s.total ELSE 0 END,
        billing_amount=CASE WHEN s.payment_type='billing' THEN s.total ELSE 0 END
      FROM ems2_medical_service_links l
      WHERE l.local_sale_id=s.id AND NOT l.source_deleted
        AND to_jsonb(s) - {EXCLUDED}=l.source_snapshot
        AND s.payment_type IN ('cash','billing') AND s.total>0
        AND coalesce(s.cash_amount,0)=0 AND coalesce(s.billing_amount,0)=0
      RETURNING s.id
    ) SELECT 'payment_columns_repaired='||count(*) FROM repaired;
    """


def postgres(container, sql):
    result = subprocess.run(["docker", "exec", "-i", container, "sh", "-c",
                             'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
                            input=sql, text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError("Medical service synchronization failed; inspect the database privately")
    return result.stdout


def synchronization_sql(rows, members=()):
    ids = [int(row["id"]) for row in rows]
    if not ids or len(set(ids)) != len(ids):
        raise ValueError("Empty or duplicate source IDs")
    encoded = json.dumps(rows, ensure_ascii=False).encode().hex()
    fields = ",".join(FIELDS)
    values = ",".join("r." + field for field in FIELDS)
    assignments = ",".join(field + "=r." + field for field in FIELDS)
    return f"""SET standard_conforming_strings=on; BEGIN;
    SELECT pg_advisory_xact_lock(1804202622) IS NOT NULL;
    CREATE TEMP TABLE incoming_services ON COMMIT DROP AS
      SELECT (v->>'id')::integer AS source_id,
        to_jsonb(jsonb_populate_record(NULL::ems_sales,v)) - {EXCLUDED} AS snapshot
      FROM jsonb_array_elements(convert_from(decode('{encoded}','hex'),'UTF8')::jsonb) v;
    ALTER TABLE incoming_services ADD PRIMARY KEY(source_id);
    DO $sync$
    DECLARE item record; link record; current_data jsonb; patch jsonb; conflicts text[];
      candidates integer[]; chosen integer; merged jsonb;
    BEGIN
      FOR item IN SELECT * FROM incoming_services ORDER BY source_id LOOP
        SELECT * INTO link FROM ems2_medical_service_links WHERE source_id=item.source_id FOR UPDATE;
        IF NOT FOUND THEN
          SELECT array_agg(s.id ORDER BY (s.id=item.source_id) DESC,s.id) INTO candidates
            FROM ems_sales s WHERE to_jsonb(s) - {EXCLUDED}=item.snapshot
              AND NOT EXISTS (SELECT 1 FROM ems2_medical_service_links l WHERE l.local_sale_id=s.id);
          chosen := NULL;
          IF cardinality(candidates)=1 OR candidates[1]=item.source_id THEN chosen := candidates[1]; END IF;
          IF chosen IS NULL THEN
            INSERT INTO ems_sales ({fields},cash_amount,billing_amount)
              SELECT {values},CASE WHEN r.payment_type='cash' THEN r.total ELSE 0 END,
                CASE WHEN r.payment_type='billing' THEN r.total ELSE 0 END
              FROM jsonb_populate_record(NULL::ems_sales,item.snapshot) r RETURNING id INTO chosen;
          END IF;
          INSERT INTO ems2_medical_service_links(source_id,local_sale_id,source_snapshot)
            VALUES(item.source_id,chosen,item.snapshot);
          CONTINUE;
        END IF;
        IF link.local_sale_id IS NULL THEN CONTINUE; END IF;
        SELECT to_jsonb(s) - {EXCLUDED} INTO current_data FROM ems_sales s
          WHERE id=link.local_sale_id FOR UPDATE;
        SELECT array_agg(e.key ORDER BY e.key) INTO conflicts FROM jsonb_each(item.snapshot) e
          WHERE e.value IS DISTINCT FROM link.source_snapshot->e.key
            AND current_data->e.key IS DISTINCT FROM link.source_snapshot->e.key
            AND current_data->e.key IS DISTINCT FROM e.value;
        IF conflicts IS NOT NULL THEN
          UPDATE ems2_medical_service_links SET conflict_fields=conflicts,source_deleted=false
            WHERE source_id=item.source_id;
          CONTINUE;
        END IF;
        SELECT coalesce(jsonb_object_agg(e.key,e.value),'{{}}'::jsonb) INTO patch
          FROM jsonb_each(item.snapshot) e WHERE e.value IS DISTINCT FROM link.source_snapshot->e.key;
        IF patch <> '{{}}'::jsonb THEN
          merged := current_data || patch;
          UPDATE ems_sales s SET {assignments},
            cash_amount=CASE WHEN r.payment_type='cash' THEN r.total ELSE 0 END,
            billing_amount=CASE WHEN r.payment_type='billing' THEN r.total ELSE 0 END
            FROM jsonb_populate_record(NULL::ems_sales,merged) r WHERE s.id=link.local_sale_id;
        END IF;
        UPDATE ems2_medical_service_links SET source_snapshot=item.snapshot,source_deleted=false,
          conflict_fields='{{}}' WHERE source_id=item.source_id;
      END LOOP;
      UPDATE ems2_medical_service_links l SET
        source_deleted=(to_jsonb(s) - {EXCLUDED}=l.source_snapshot),
        conflict_fields=CASE WHEN to_jsonb(s) - {EXCLUDED}=l.source_snapshot THEN '{{}}'::text[]
          ELSE ARRAY['source_deleted'] END
        FROM ems_sales s WHERE s.id=l.local_sale_id
          AND NOT EXISTS (SELECT 1 FROM incoming_services i WHERE i.source_id=l.source_id);
    END $sync$;
    {payment_columns_sql()}
    {member_sql(members)}
    SELECT 'linked='||count(*)||' deleted='||count(*) FILTER(WHERE source_deleted)||
      ' conflicts='||count(*) FILTER(WHERE cardinality(conflict_fields)>0) FROM ems2_medical_service_links;
    COMMIT;"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    source = json.loads(subprocess.check_output(
        ["php", str(ROOT / "scripts/export-ems2-medical-services.php"), "--with-users"], text=True))
    rows = source["sales"]
    if not rows:
        raise ValueError("Empty source; refusing to mark all records deleted")
    users = json.loads(postgres(args.container, """SELECT coalesce(json_agg(x),'[]') FROM
      (SELECT id,full_name,citizen_id,unit_code,kode_nomor_induk_rs,tanggal_masuk,
        tanggal_lahir_ic,no_hp_ic FROM user_rh) x;"""))
    members = historical_members(rows, source["users"], users, source["aliases"])
    print(f"Verified historical member candidates={len(members)} of {len(rows)}")
    sql = synchronization_sql(rows, members)
    if not args.apply:
        sql = sql.removesuffix("COMMIT;") + "ROLLBACK;"
    print(postgres(args.container, sql).strip())


if __name__ == "__main__":
    main()

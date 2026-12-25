#!/usr/bin/env python3
"""Synchronize EMS2 configuration while retaining independently edited local fields."""
import argparse
from collections import Counter
import importlib.util
import json
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("leave_sync", ROOT / "scripts/sync-ems2-leave.py")
leave_sync = importlib.util.module_from_spec(spec)
spec.loader.exec_module(leave_sync)

TABLES = {
    "packages": (("name", "bandage_qty", "ifaks_qty", "painkiller_qty", "price", "unit_code"), ("name", "unit_code")),
    "position_promotion_requirements": (("from_position", "to_position", "min_days_since_join", "min_operations",
        "min_operations_minor", "min_operations_major", "dpjp_minor", "dpjp_major", "required_documents",
        "operation_type", "operation_role", "notes", "is_active", "updated_by"), ("from_position", "to_position")),
    "medical_regulations": (("category", "code", "name", "location", "price_type", "price_min", "price_max",
        "cash_amount", "cash_max_amount", "billing_amount", "billing_max_amount", "payment_type", "duration_minutes",
        "notes", "is_active"), ("code",)),
    "restaurant_settings": (("restaurant_name", "price_per_packet", "tax_percentage", "is_active"), ("restaurant_name",)),
    "sertifikat_heli_settings": (("start_datetime", "end_datetime", "max_slots", "min_jabatan"), ("start_datetime", "end_datetime")),
    "recruitment_portal_settings": (("track", "is_open", "closed_message", "current_batch", "updated_by_user_id"), ("track",)),
    "farmasi_online_settings": (("max_online_medics", "max_duty_minutes", "cooldown_minutes", "updated_by"), ("id",)),
}


def json_sql(value):
    data = json.dumps(value, ensure_ascii=True, separators=(",", ":")).encode().hex()
    return f"convert_from(decode('{data}','hex'),'UTF8')::jsonb"


def prepare(source, users):
    result = {}
    for table, (fields, _) in TABLES.items():
        rows = []
        for row in source[table]:
            payload = {key: row.get(key) for key in fields}
            payload["id"] = int(row["id"])
            unresolved = False
            for key in ("updated_by", "updated_by_user_id"):
                if key in payload and payload[key] is not None:
                    mapped = users.get(int(payload[key]))
                    if mapped is None:
                        unresolved = True
                    payload[key] = mapped
            rows.append({"id": int(row["id"]), "payload": payload, "unresolved": unresolved})
        keys = TABLES[table][1]
        identities = Counter(json.dumps([row["payload"].get(key) for key in keys], sort_keys=True) for row in rows)
        for row in rows:
            row["ambiguous"] = identities[json.dumps([row["payload"].get(key) for key in keys], sort_keys=True)] > 1
        result[table] = rows
    return result


def reconcile_sql(incoming, apply):
    statements = ["""BEGIN;
      SET LOCAL TIME ZONE 'Asia/Jakarta';
      SELECT pg_advisory_xact_lock(hashtextextended('ems2-configuration-sync',0));
      CREATE TEMP TABLE config_sync_counts(kind text,result text) ON COMMIT DROP;
      CREATE FUNCTION pg_temp.config_project(obj jsonb,fields text[]) RETURNS jsonb
        LANGUAGE sql IMMUTABLE AS $$ SELECT coalesce(jsonb_object_agg(k,obj->k),'{}'::jsonb) FROM unnest(fields) k $$;
    """]
    statements.append("LOCK TABLE " + ",".join(TABLES) + ",ems2_configuration_sync_links IN SHARE ROW EXCLUSIVE MODE;")
    for table, (fields, keys) in TABLES.items():
        def array(names):
            return "ARRAY[" + ",".join("'" + key + "'" for key in names) + "]::text[]"
        names, key_names = array(fields), array(keys)
        columns = ",".join(fields)
        values = ",".join("p." + key for key in fields)
        assignments = ",".join(f"{key}=p.{key}" for key in fields)
        rows = json_sql(incoming[table])
        statements.append(f"""
        DO $sync$ DECLARE item jsonb; typed jsonb; identity_data jsonb; current_data jsonb;
          previous jsonb; merged jsonb; link ems2_configuration_sync_links%ROWTYPE;
          candidate bigint; matches integer; new_id bigint; field text; conflict boolean;
        BEGIN
          FOR item IN SELECT value FROM jsonb_array_elements({rows}) LOOP
            BEGIN
              IF (item->>'ambiguous')::boolean THEN
                INSERT INTO config_sync_counts VALUES ('{table}','identity_conflict'); CONTINUE;
              END IF;
              IF (item->>'unresolved')::boolean THEN
                INSERT INTO config_sync_counts VALUES ('{table}','unresolved_user'); CONTINUE;
              END IF;
              SELECT to_jsonb(p) INTO identity_data FROM jsonb_populate_record(NULL::{table},item->'payload') p;
              typed := pg_temp.config_project(identity_data,{names});
              SELECT * INTO link FROM ems2_configuration_sync_links WHERE kind='{table}' AND source_id=(item->>'id')::bigint;
              IF FOUND THEN
                SELECT pg_temp.config_project(to_jsonb(t),{names}) INTO current_data FROM {table} t WHERE id=link.local_id;
                IF current_data IS NULL THEN
                  INSERT INTO config_sync_counts VALUES ('{table}','missing_local'); CONTINUE;
                END IF;
                IF typed=link.source_payload THEN
                  INSERT INTO config_sync_counts VALUES ('{table}',CASE WHEN current_data=typed THEN 'unchanged' ELSE 'local_changes' END); CONTINUE;
                END IF;
                merged := current_data; conflict := false;
                FOREACH field IN ARRAY {names} LOOP
                  IF typed->field IS DISTINCT FROM link.source_payload->field THEN
                    IF current_data->field IS DISTINCT FROM link.source_payload->field
                      AND current_data->field IS DISTINCT FROM typed->field THEN conflict := true; EXIT; END IF;
                    merged := jsonb_set(merged,ARRAY[field],typed->field);
                  END IF;
                END LOOP;
                IF conflict THEN INSERT INTO config_sync_counts VALUES ('{table}','local_conflict'); CONTINUE; END IF;
                IF merged<>current_data THEN
                  UPDATE {table} t SET {assignments} FROM jsonb_populate_record(NULL::{table},merged) p WHERE t.id=link.local_id;
                END IF;
                UPDATE ems2_configuration_sync_links SET source_payload=typed WHERE kind='{table}' AND source_id=link.source_id;
                INSERT INTO config_sync_counts VALUES ('{table}','updated'); CONTINUE;
              END IF;
              SELECT count(*),min(t.id) INTO matches,candidate FROM {table} t
                WHERE pg_temp.config_project(to_jsonb(t),{key_names})=pg_temp.config_project(identity_data,{key_names})
                  AND NOT EXISTS (SELECT 1 FROM ems2_configuration_sync_links l WHERE l.kind='{table}' AND l.local_id=t.id);
              IF matches=1 THEN
                INSERT INTO ems2_configuration_sync_links VALUES ('{table}',(item->>'id')::bigint,candidate,typed);
                SELECT pg_temp.config_project(to_jsonb(t),{names}) INTO current_data FROM {table} t WHERE t.id=candidate;
                INSERT INTO config_sync_counts VALUES ('{table}',CASE WHEN current_data=typed THEN 'linked' ELSE 'linked_with_local_changes' END);
              ELSIF matches>1 OR EXISTS (SELECT 1 FROM {table} t
                WHERE pg_temp.config_project(to_jsonb(t),{key_names})=pg_temp.config_project(identity_data,{key_names})) THEN
                INSERT INTO config_sync_counts VALUES ('{table}','identity_conflict');
              ELSE
                {f"IF EXISTS (SELECT 1 FROM {table} WHERE id=(item->>'id')::bigint) THEN INSERT INTO config_sync_counts VALUES ('{table}','identity_conflict'); CONTINUE; END IF;" if table == "recruitment_portal_settings" else ""}
                INSERT INTO {table} ({"id," if table == "recruitment_portal_settings" else ""}{columns})
                  SELECT {"(item->>'id')::bigint," if table == "recruitment_portal_settings" else ""}{values}
                  FROM jsonb_populate_record(NULL::{table},typed) p RETURNING id INTO new_id;
                INSERT INTO ems2_configuration_sync_links VALUES ('{table}',(item->>'id')::bigint,new_id,typed);
                INSERT INTO config_sync_counts VALUES ('{table}','inserted');
              END IF;
            EXCEPTION WHEN unique_violation OR check_violation OR not_null_violation OR string_data_right_truncation
              OR invalid_text_representation OR datetime_field_overflow THEN
              INSERT INTO config_sync_counts VALUES ('{table}','invalid_or_conflicting');
            END;
          END LOOP;
          INSERT INTO config_sync_counts SELECT '{table}','source_missing' FROM ems2_configuration_sync_links l
            WHERE l.kind='{table}' AND NOT EXISTS
              (SELECT 1 FROM jsonb_array_elements({rows}) r WHERE (r->>'id')::bigint=l.source_id);
        END $sync$;
        """)
    statements.append("SELECT kind || ' ' || result || '=' || count(*) FROM config_sync_counts GROUP BY kind,result ORDER BY kind,result;")
    statements.append("COMMIT;" if apply else "ROLLBACK;")
    return "\n".join(statements)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    source = json.loads(subprocess.check_output(["php", str(ROOT / "scripts/export-ems2-configuration.php")]))
    if any(not source[table] for table in TABLES):
        raise RuntimeError("An EMS2 configuration table is empty; review source before synchronizing.")
    local = json.loads(leave_sync.postgres(args.container, """SELECT coalesce(json_agg(u),'[]') FROM
      (SELECT id,full_name,citizen_id,unit_code FROM user_rh) u;"""))
    users = leave_sync.user_mapping(source["users"], local)
    print(leave_sync.postgres(args.container, reconcile_sql(prepare(source, users), args.apply)))
    print("Committed" if args.apply else "Rolled back")


if __name__ == "__main__":
    main()

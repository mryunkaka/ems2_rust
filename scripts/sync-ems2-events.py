#!/usr/bin/env python3
"""Reconcile EMS2 events and their children, preserving conflicting local changes."""
import argparse
import importlib.util
import json
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("leave_sync", ROOT / "scripts/sync-ems2-leave.py")
leave_sync = importlib.util.module_from_spec(spec)
spec.loader.exec_module(leave_sync)

FIELDS = {
    "events": ("nama_event", "tanggal_event", "lokasi", "keterangan", "is_active", "created_at"),
    "event_participants": ("event_id", "user_id", "registered_at"),
    "event_groups": ("event_id", "group_name", "locked", "created_at"),
    "event_group_members": ("event_group_id", "user_id"),
    "event_registration_history": ("event_id", "user_id", "action", "reason", "created_at"),
}
PARENTS = {"event_id": "events", "event_group_id": "event_groups"}
KEYS = {
    "events": ("nama_event", "tanggal_event"),
    "event_participants": ("event_id", "user_id"),
    "event_groups": ("event_id", "group_name"),
    "event_group_members": ("event_group_id", "user_id"),
    "event_registration_history": ("event_id", "user_id", "action", "created_at"),
}


def json_sql(value):
    data = json.dumps(value, ensure_ascii=True, separators=(",", ":")).encode().hex()
    return f"convert_from(decode('{data}','hex'),'UTF8')::jsonb"


def prepare(source, users):
    result = {}
    for table, fields in FIELDS.items():
        rows = []
        for row in source[table]:
            payload = {key: row.get(key) for key in fields}
            if "user_id" in fields:
                payload["user_id"] = users.get(int(row["user_id"]))
            rows.append({"id": int(row["id"]), "payload": payload})
        result[table] = rows
    return result


def reconcile_sql(incoming, apply):
    statements = ["""BEGIN;
      SET LOCAL TIME ZONE 'Asia/Jakarta';
      SELECT pg_advisory_xact_lock(hashtextextended('ems2-event-sync',0));
      LOCK TABLE events,event_participants,event_groups,event_group_members,
        event_registration_history,ems2_event_sync_links,ems2_event_sync_archives IN SHARE ROW EXCLUSIVE MODE;
      CREATE TEMP TABLE event_sync_counts(kind text, result text) ON COMMIT DROP;
      CREATE FUNCTION pg_temp.event_project(obj jsonb, fields text[]) RETURNS jsonb
      LANGUAGE sql IMMUTABLE AS $$ SELECT coalesce(jsonb_object_agg(k,obj->k),'{}'::jsonb) FROM unnest(fields) k $$;
    """]
    for table, fields in FIELDS.items():
        columns = ",".join(fields)
        names = "ARRAY[" + ",".join("'" + key + "'" for key in fields) + "]::text[]"
        keys = "ARRAY[" + ",".join("'" + key + "'" for key in KEYS[table]) + "]::text[]"
        parent_updates = []
        for key in fields:
            if key in PARENTS:
                parent_updates.append(f"""
                  SELECT local_id INTO parent_id FROM ems2_event_sync_links
                    WHERE kind='{PARENTS[key]}' AND source_id=(payload->>'{key}')::integer;
                  IF parent_id IS NULL THEN
                    INSERT INTO event_sync_counts VALUES ('{table}','unresolved_parent');
                    CONTINUE;
                  END IF;
                  payload := jsonb_set(payload,'{{{key}}}',to_jsonb(parent_id));
                """)
        # Each parent lookup needs to skip the entire row when unresolved.
        parents = "\n".join(parent_updates)
        assignments = ",".join(f"{key}=p.{key}" for key in fields)
        values = ",".join(f"p.{key}" for key in fields)
        rows = json_sql(incoming[table])
        statements.append(f"""
        DO $sync$ DECLARE item jsonb; payload jsonb; typed jsonb; link ems2_event_sync_links%ROWTYPE;
          current_payload jsonb; candidate integer; matches integer; parent_id integer; new_id integer;
        BEGIN
          FOR item IN SELECT value FROM jsonb_array_elements({rows}) LOOP
            BEGIN
              payload := item->'payload';
              IF {str('user_id' in fields).lower()} AND payload->>'user_id' IS NULL THEN
                INSERT INTO event_sync_counts VALUES ('{table}','unresolved_user'); CONTINUE;
              END IF;
              {parents}
              SELECT pg_temp.event_project(to_jsonb(p),{names}) INTO typed
                FROM jsonb_populate_record(NULL::{table},payload) p;
              SELECT * INTO link FROM ems2_event_sync_links
                WHERE kind='{table}' AND source_id=(item->>'id')::integer;
              IF FOUND THEN
                SELECT pg_temp.event_project(to_jsonb(t),{names}) INTO current_payload FROM {table} t WHERE id=link.local_id;
                IF current_payload IS NULL THEN
                  INSERT INTO event_sync_counts VALUES ('{table}','missing_local'); CONTINUE;
                END IF;
                IF typed=link.source_payload THEN
                  INSERT INTO event_sync_counts VALUES ('{table}','unchanged'); CONTINUE;
                END IF;
                IF current_payload<>link.local_payload THEN
                  INSERT INTO event_sync_counts VALUES ('{table}','local_conflict'); CONTINUE;
                END IF;
                UPDATE {table} t SET {assignments}
                  FROM jsonb_populate_record(NULL::{table},typed) p WHERE t.id=link.local_id;
                UPDATE ems2_event_sync_links SET source_payload=typed,local_payload=typed
                  WHERE kind='{table}' AND source_id=link.source_id;
                INSERT INTO event_sync_counts VALUES ('{table}','updated');
                CONTINUE;
              END IF;
              SELECT count(*),min(t.id) INTO matches,candidate FROM {table} t
                WHERE pg_temp.event_project(to_jsonb(t),{names})=typed
                  AND NOT EXISTS (SELECT 1 FROM ems2_event_sync_links l WHERE l.kind='{table}' AND l.local_id=t.id);
              IF matches=1 THEN
                INSERT INTO ems2_event_sync_links VALUES ('{table}',(item->>'id')::integer,candidate,typed,typed);
                INSERT INTO event_sync_counts VALUES ('{table}','linked');
              ELSIF matches>1 OR EXISTS (SELECT 1 FROM {table} t
                WHERE pg_temp.event_project(to_jsonb(t),{keys})=pg_temp.event_project(typed,{keys})) THEN
                INSERT INTO event_sync_counts VALUES ('{table}','identity_conflict');
              ELSE
                INSERT INTO {table} ({columns}) SELECT {values} FROM jsonb_populate_record(NULL::{table},typed) p RETURNING id INTO new_id;
                INSERT INTO ems2_event_sync_links VALUES ('{table}',(item->>'id')::integer,new_id,typed,typed);
                INSERT INTO event_sync_counts VALUES ('{table}','inserted');
              END IF;
            EXCEPTION WHEN unique_violation OR check_violation OR not_null_violation OR string_data_right_truncation
              OR invalid_text_representation OR datetime_field_overflow THEN
              INSERT INTO event_sync_counts VALUES ('{table}','invalid_or_conflicting');
            END;
          END LOOP;
          INSERT INTO event_sync_counts
            SELECT '{table}','source_missing' FROM ems2_event_sync_links l
            WHERE l.kind='{table}' AND NOT EXISTS
              (SELECT 1 FROM jsonb_array_elements({rows}) r WHERE (r->>'id')::integer=l.source_id);
        END $sync$;
        """)
    for table, fields in reversed(tuple(FIELDS.items())):
        names = "ARRAY[" + ",".join("'" + key + "'" for key in fields) + "]::text[]"
        rows = json_sql(incoming[table])
        dependencies = {
            "events": """EXISTS (SELECT 1 FROM event_participants WHERE event_id=link.local_id)
              OR EXISTS (SELECT 1 FROM event_groups WHERE event_id=link.local_id)
              OR EXISTS (SELECT 1 FROM event_registration_history WHERE event_id=link.local_id)""",
            "event_groups": "EXISTS (SELECT 1 FROM event_group_members WHERE event_group_id=link.local_id)",
        }.get(table, "false")
        statements.append(f"""
        DO $remove$ DECLARE link ems2_event_sync_links%ROWTYPE; current_payload jsonb;
        BEGIN
          FOR link IN SELECT l.* FROM ems2_event_sync_links l WHERE l.kind='{table}'
            AND NOT EXISTS (SELECT 1 FROM jsonb_array_elements({rows}) r WHERE (r->>'id')::integer=l.source_id)
          LOOP
            SELECT pg_temp.event_project(to_jsonb(t),{names}) INTO current_payload FROM {table} t WHERE t.id=link.local_id;
            IF current_payload IS NULL OR current_payload<>link.local_payload THEN
              INSERT INTO event_sync_counts VALUES ('{table}','delete_conflict'); CONTINUE;
            END IF;
            IF {dependencies} THEN
              INSERT INTO event_sync_counts VALUES ('{table}','dependent_local'); CONTINUE;
            END IF;
            INSERT INTO ems2_event_sync_archives(kind,source_id,local_id,source_payload,local_payload)
              VALUES(link.kind,link.source_id,link.local_id,link.source_payload,link.local_payload);
            DELETE FROM {table} WHERE id=link.local_id;
            DELETE FROM ems2_event_sync_links WHERE kind='{table}' AND source_id=link.source_id;
            INSERT INTO event_sync_counts VALUES ('{table}','deleted');
          END LOOP;
        END $remove$;
        """)
    statements.append("SELECT kind || ' ' || result || '=' || count(*) FROM event_sync_counts GROUP BY kind,result ORDER BY kind,result;")
    statements.append("COMMIT;" if apply else "ROLLBACK;")
    return "\n".join(statements)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    source = json.loads(subprocess.check_output(["php", str(ROOT / "scripts/export-ems2-events.php")]))
    if not source["events"]:
        print("Source has no events; synchronization skipped to preserve existing records.")
        return
    target = json.loads(leave_sync.postgres(args.container, """SELECT coalesce(json_agg(u),'[]') FROM
      (SELECT id,full_name,citizen_id,unit_code FROM user_rh) u;"""))
    users = leave_sync.user_mapping(source["users"], target)
    sql = reconcile_sql(prepare(source, users), args.apply)
    print(leave_sync.postgres(args.container, sql))
    print("Committed" if args.apply else "Rolled back")


if __name__ == "__main__":
    main()

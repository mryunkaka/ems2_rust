#!/usr/bin/env python3
"""Synchronize EMS2 announcements and dismissals without overwriting local edits."""
import argparse
import collections
import datetime
import importlib.util
import json
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("leave_sync", ROOT / "scripts/sync-ems2-leave.py")
leave = importlib.util.module_from_spec(spec)
spec.loader.exec_module(leave)
FIELDS = ("unit_code", "title", "message", "target_type", "target_scope", "target_user_id",
          "target_user_name_snapshot", "frequency", "is_active", "created_by",
          "created_by_name_snapshot", "created_at")


def payload(row):
    result = {key: row.get(key) for key in FIELDS}
    for key in ("target_user_id", "created_by", "is_active"):
        if result[key] is not None:
            result[key] = int(result[key])
    if result["created_at"]:
        result["created_at"] = datetime.datetime.fromisoformat(str(result["created_at"])).isoformat()
    return result


def plan(source, local, links, users):
    by_id = {int(row["id"]): payload(row) for row in local}
    links = {int(row["source_id"]): row for row in links}
    claimed = {int(row["local_id"]) for row in links.values()}
    seen = {int(row["id"]) for row in source}
    actions, counts = [], collections.Counter()
    for row in source:
        sid = int(row["id"])
        value = payload(row)
        if (value["target_type"] == "user" and value["target_user_id"] is None) or any(
            value[key] is not None and value[key] not in users for key in ("target_user_id", "created_by")
        ):
            counts["unresolved_target"] += 1
            continue
        for key in ("target_user_id", "created_by"):
            value[key] = users.get(value[key]) if value[key] is not None else None
        link = links.get(sid)
        if not link:
            matches = [i for i, p in by_id.items() if i not in claimed and
                       all(p[k] == value[k] for k in ("unit_code", "title", "message"))]
            if len(matches) > 1:
                counts["ambiguous"] += 1
                continue
            if matches:
                lid = matches[0]
                if by_id[lid]["created_at"] != value["created_at"]:
                    counts["identity_conflict"] += 1
                    continue
                claimed.add(lid)
                actions.append(dict(action="link", source_id=sid, local_id=lid,
                                    source=value, local=by_id[lid]))
            else:
                actions.append(dict(action="insert", source_id=sid, source=value))
            continue
        lid = int(link["local_id"])
        current = by_id.get(lid)
        if current is None:
            counts["missing_local"] += 1
            continue
        previous, baseline = link["source_payload"], link["local_payload"]
        changes = {k: value[k] for k in FIELDS if value[k] != previous.get(k)}
        if not link["source_present"]:
            changes["is_active"] = value["is_active"]
        if changes and current != baseline:
            counts["local_conflict"] += 1
            continue
        if changes or not link["source_present"]:
            actions.append(dict(action="update", source_id=sid, local_id=lid, expected=current,
                                patch=changes, source=value, local=current | changes))
        else:
            counts["unchanged"] += 1
    for sid, link in links.items():
        if sid in seen or not link["source_present"]:
            continue
        lid = int(link["local_id"])
        current = by_id.get(lid)
        if current is None or current != link["local_payload"]:
            counts["delete_conflict"] += 1
            continue
        actions.append(dict(action="archive", source_id=sid, local_id=lid, expected=current,
                            patch={"is_active": 0}, local=current | {"is_active": 0}))
    return actions, counts


def sql_json(value):
    raw = json.dumps(value, ensure_ascii=True, separators=(",", ":")).encode().hex()
    return f"convert_from(decode('{raw}','hex'),'UTF8')::jsonb"


def apply_sql(actions, dismissals, apply, provenance=()):
    fields = ",".join(FIELDS)
    values = ",".join("p." + field for field in FIELDS)
    projection = "ARRAY[" + ",".join("'" + field + "'" for field in FIELDS) + "]"
    return f"""BEGIN;
      SET LOCAL TIME ZONE 'Asia/Jakarta';
      SELECT pg_advisory_xact_lock(hashtextextended('ems2-announcement-sync',0));
      LOCK TABLE announcements,announcement_dismissals,ems2_announcement_sync_links,
        ems2_announcement_dismissal_sources IN SHARE ROW EXCLUSIVE MODE;
      DO $sync$ DECLARE item jsonb; current_data jsonb; lid integer; sid integer;
      BEGIN
        FOR item IN SELECT value FROM jsonb_array_elements({sql_json(actions)}) LOOP
          sid := (item->>'source_id')::integer;
          lid := (item->>'local_id')::integer;
          IF item->>'action' = 'insert' THEN
            INSERT INTO announcements ({fields})
              SELECT {values} FROM jsonb_populate_record(NULL::announcements,item->'source') p RETURNING id INTO lid;
            INSERT INTO ems2_announcement_sync_links VALUES (sid,lid,item->'source',item->'source',true);
          ELSE
            SELECT coalesce(jsonb_object_agg(k,to_jsonb(a)->k),'{{}}'::jsonb) INTO current_data
              FROM announcements a CROSS JOIN unnest({projection}) k WHERE a.id=lid;
            IF item->>'action' = 'link' THEN
              IF current_data IS DISTINCT FROM item->'local' THEN RAISE EXCEPTION 'Announcement changed during sync'; END IF;
              INSERT INTO ems2_announcement_sync_links VALUES (sid,lid,item->'source',current_data,true);
            ELSE
              IF current_data IS DISTINCT FROM item->'expected' THEN RAISE EXCEPTION 'Announcement changed during sync'; END IF;
              UPDATE announcements a SET
                (unit_code,title,message,target_type,target_scope,target_user_id,target_user_name_snapshot,
                 frequency,is_active,created_by,created_by_name_snapshot,created_at) =
                (SELECT {values} FROM jsonb_populate_record(NULL::announcements,item->'local') p)
                WHERE a.id=lid;
              UPDATE ems2_announcement_sync_links SET local_payload=item->'local',
                source_payload=coalesce(item->'source',source_payload),source_present=(item->>'action'<>'archive')
                WHERE source_id=sid AND local_id=lid;
            END IF;
          END IF;
        END LOOP;
      END $sync$;
      INSERT INTO announcement_dismissals (announcement_id,user_id,dismissed_at)
        SELECT l.local_id,d.user_id,d.dismissed_at FROM
          jsonb_to_recordset({sql_json(dismissals)}) AS d(source_id integer,user_id integer,dismissed_at timestamp)
          JOIN ems2_announcement_sync_links l ON l.source_id=d.source_id
          JOIN announcements a ON a.id=l.local_id
        ON CONFLICT (announcement_id,user_id) DO NOTHING;
      INSERT INTO ems2_announcement_dismissal_sources
        (source_id,source_announcement_id,source_user_id,local_user_id,dismissed_at)
        SELECT source_id,source_announcement_id,source_user_id,local_user_id,dismissed_at
        FROM jsonb_to_recordset({sql_json(provenance)}) AS p(
          source_id integer,source_announcement_id integer,source_user_id integer,
          local_user_id integer,dismissed_at timestamp)
        ON CONFLICT (source_id) DO UPDATE SET
          source_announcement_id=EXCLUDED.source_announcement_id,source_user_id=EXCLUDED.source_user_id,
          local_user_id=EXCLUDED.local_user_id,dismissed_at=EXCLUDED.dismissed_at;
      {'COMMIT' if apply else 'ROLLBACK'};"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    source = json.loads(subprocess.check_output(["php", str(ROOT / "scripts/export-ems2-announcements.php")]))
    if not source["announcements"]:
        print("Source empty; synchronization skipped.")
        return
    def rows(query):
        return json.loads(leave.postgres(args.container, "SELECT coalesce(json_agg(x),'[]') FROM (" + query + ") x;"))
    users = leave.user_mapping(source["users"], rows("SELECT id,full_name,citizen_id,unit_code FROM user_rh"))
    actions, counts = plan(source["announcements"], rows("SELECT * FROM announcements"),
                           rows("SELECT * FROM ems2_announcement_sync_links"), users)
    known = {int(row["id"]) for row in source["announcements"]}
    dismissals = [{"source_id": int(d["announcement_id"]), "user_id": users[int(d["user_id"])],
                   "dismissed_at": d["dismissed_at"]} for d in source["dismissals"]
                  if int(d["announcement_id"]) in known and int(d["user_id"]) in users]
    provenance = [{"source_id": int(d["id"]), "source_announcement_id": int(d["announcement_id"]),
                   "source_user_id": int(d["user_id"]), "local_user_id": users.get(int(d["user_id"])),
                   "dismissed_at": d["dismissed_at"]} for d in source["dismissals"]]
    counts.update(a["action"] for a in actions)
    counts["unresolved_dismissal_user"] = len(source["dismissals"]) - len(dismissals)
    leave.postgres(args.container, apply_sql(actions, dismissals, args.apply, provenance))
    print(json.dumps(dict(counts), sort_keys=True), "committed" if args.apply else "rolled back")


if __name__ == "__main__":
    main()

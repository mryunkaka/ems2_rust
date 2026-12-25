#!/usr/bin/env python3
"""Import verified EMS2 leave requests and reconcile source-only changes."""
import argparse
import collections
import datetime
import json
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
KINDS = ("cuti_requests", "resign_requests")
COMMON = ("user_id", "request_code", "reason_ic", "reason_ooc", "status", "approved_by",
          "approved_at", "rejection_reason", "status_change_reason", "status_changed_by",
          "status_changed_at", "created_at", "updated_at")
LEAVE = ("start_date", "end_date", "actual_end_date", "days_total", "actual_days_used",
         "manager_approval_reply", "returned_to_work_at", "returned_to_work_by")
REFERENCES = {"user_id", "approved_by", "status_changed_by", "returned_to_work_by"}
TIMES = {"approved_at", "status_changed_at", "created_at", "updated_at", "returned_to_work_at"}
NUMBERS = REFERENCES | {"days_total", "actual_days_used"}


def normalize(row, fields):
    result = {}
    for key in fields:
        value = row.get(key)
        if value is not None and key in NUMBERS:
            value = int(value)
        if value and key in TIMES:
            value = datetime.datetime.fromisoformat(str(value).replace(" ", "T")).isoformat()
        result[key] = value
    return result


def user_mapping(source, target):
    by_citizen = collections.defaultdict(list)
    by_id = {int(u["id"]): u for u in target}
    def norm(value):
        return (value or "").strip().casefold()
    for user in target:
        if norm(user["citizen_id"]):
            by_citizen[(norm(user["citizen_id"]), norm(user["unit_code"]))].append(user)
    mapping = {}
    for user in source:
        citizen, unit = norm(user["citizen_id"]), norm(user["unit_code"])
        matches = by_citizen[(citizen, unit)] if citizen else []
        if not citizen:
            candidate = by_id.get(int(user["id"]))
            if candidate and not norm(candidate["citizen_id"]) and (
                norm(candidate["full_name"]), norm(candidate["unit_code"])
            ) == (norm(user["full_name"]), unit):
                matches = [candidate]
        if len(matches) == 1:
            mapping[int(user["id"])] = int(matches[0]["id"])
    counts = collections.Counter(mapping.values())
    return {source_id: target_id for source_id, target_id in mapping.items() if counts[target_id] == 1}


def plan(kind, source, local, links, users):
    fields = COMMON + (LEAVE if kind == "cuti_requests" else ())
    by_code = collections.defaultdict(list)
    by_id = {int(row["id"]): row for row in local}
    code_counts = collections.Counter(row.get("request_code") for row in source)
    for row in local:
        by_code[row.get("request_code")].append(row)
    links = {int(link["source_id"]): link for link in links}
    claimed = {int(link["local_id"]): int(link["source_id"]) for link in links.values()}
    actions, counts = [], collections.Counter()
    for row in source:
        sid, code = int(row["id"]), row.get("request_code")
        if not code or code_counts[code] != 1 or row.get("status") not in ("pending", "approved", "rejected"):
            counts["invalid"] += 1
            continue
        payload = normalize(row, fields)
        refs = [k for k in fields if k in REFERENCES and payload[k] is not None]
        if payload["user_id"] is None or any(payload[k] not in users for k in refs):
            counts["unresolved_user"] += 1
            continue
        for key in refs:
            payload[key] = users[payload[key]]
        link = links.get(sid)
        matches = by_code[code]
        if len(matches) > 1:
            counts["ambiguous"] += 1
            continue
        current = by_id.get(int(link["local_id"])) if link else (matches[0] if matches else None)
        if link and (not current or not matches or int(matches[0]["id"]) != int(link["local_id"])):
            counts["identity_conflict"] += 1
            continue
        if current and (int(current["user_id"]) != payload["user_id"] or
                        claimed.get(int(current["id"]), sid) != sid):
            counts["identity_conflict"] += 1
            continue
        if not current:
            actions.append({"action": "insert", "source_id": sid, "payload": payload})
            counts["insert"] += 1
            continue
        local_fields = normalize(current, fields)
        if not link:
            actions.append({"action": "link", "source_id": sid, "local_id": int(current["id"]),
                            "expected": current, "payload": payload})
            counts["link"] += 1
            continue
        previous_source = link["source_payload"]
        previous_local = normalize(link["local_payload"], fields)
        if payload == previous_source:
            counts["unchanged"] += 1
            continue
        changed = [k for k in fields if k not in ("created_at", "updated_at") and payload[k] != previous_source.get(k)]
        if any(local_fields[k] != previous_local[k] or local_fields[k] != previous_source.get(k) for k in changed):
            counts["local_conflict"] += 1
            continue
        patch = {k: payload[k] for k in changed}
        if changed:
            patch["updated_at"] = payload["updated_at"]
        actions.append({"action": "update", "source_id": sid, "local_id": int(current["id"]),
                        "expected": current, "payload": payload, "patch": patch})
        counts["update"] += 1
    return actions, counts




def approval_effect(kind, action, source_users, local_users):
    """Project confirmed approval or reversal without overwriting independent account changes."""
    if action["action"] not in ("insert", "update"):
        return None
    payload = action["payload"]
    previous = action.get("expected", {"status": "pending"})
    local = local_users.get(payload["user_id"])
    source = source_users.get(payload["user_id"])
    if not local or not source:
        return None
    if previous["status"] == "approved" and payload["status"] in ("pending", "rejected"):
        if kind == "cuti_requests":
            if (source.get("cuti_status") != "inactive" or local.get("cuti_status") != "active"
                    or local.get("cuti_start_date") != previous.get("start_date")
                    or local.get("cuti_end_date") != previous.get("end_date")
                    or local.get("cuti_approved_by") != previous.get("approved_by")):
                return None
            changes = dict.fromkeys(("cuti_start_date", "cuti_end_date", "cuti_days_total",
                                     "cuti_approved_by", "cuti_approved_at"))
            changes["cuti_status"] = "inactive"
        else:
            reason = "IC: " + (previous.get("reason_ic") or "") + "\nOOC: " + (previous.get("reason_ooc") or "")
            if (str(source.get("is_active")) != "1" or source.get("resigned_at") is not None
                    or int(local["is_active"]) != 0 or local.get("resigned_by") != previous.get("approved_by")
                    or local.get("resign_reason") != reason):
                return None
            changes = {"is_active": 1, "resigned_at": None, "resigned_by": None, "resign_reason": None}
        guard = {k: local.get(k) for k in ("is_active", "cuti_status", "cuti_start_date", "cuti_end_date",
                                          "cuti_approved_by", "resigned_at", "resigned_by", "resign_reason")}
        return {"user_id": payload["user_id"], "changes": changes, "guard": guard}
    if previous["status"] != "pending":
        return None
    if payload["status"] != "approved" or not payload["approved_by"] or not payload["approved_at"]:
        return None
    if int(local["is_active"]) != 1:
        return None
    if kind == "cuti_requests":
        if (source.get("cuti_status") != "active" or str(source.get("is_active")) != "1"
                or source.get("cuti_start_date") != payload["start_date"]
                or source.get("cuti_end_date") != payload["end_date"]
                or str(source.get("cuti_approved_by")) != str(action.get("source_approved_by"))
                or local.get("cuti_status") == "active"):
            return None
        changes = {"cuti_status": "active", "cuti_start_date": payload["start_date"],
                   "cuti_end_date": payload["end_date"], "cuti_days_total": payload["days_total"],
                   "cuti_approved_by": payload["approved_by"], "cuti_approved_at": payload["approved_at"]}
    else:
        if (str(source.get("is_active")) != "0" or not source.get("resigned_at")
                or not payload["approved_by"] or source.get("resigned_by") is None
                or str(source["resigned_by"]) != str(action.get("source_approved_by"))
                or local.get("resigned_at")):
            return None
        changes = {"is_active": 0, "resigned_at": source["resigned_at"],
                   "resigned_by": payload["approved_by"], "remember_token": None,
                   "resign_reason": "IC: " + (payload["reason_ic"] or "") + "\nOOC: " + (payload["reason_ooc"] or "")}
    guard = {k: local.get(k) for k in ("is_active", "cuti_status", "cuti_start_date", "cuti_end_date",
                                      "cuti_approved_by", "resigned_at", "resigned_by", "resign_reason")}
    return {"user_id": payload["user_id"], "changes": changes, "guard": guard}


def needs_live_approval_review(kind, action, source_users, local_users):
    if action["action"] != "insert" or action["payload"]["status"] != "approved":
        return False
    payload = action["payload"]
    source = source_users.get(payload["user_id"], {})
    local = local_users.get(payload["user_id"], {})
    actor = action.get("source_approved_by")
    if kind == "cuti_requests":
        live = (source.get("cuti_status") == "active" and source.get("cuti_start_date") == payload["start_date"]
                and source.get("cuti_end_date") == payload["end_date"] and actor is not None
                and str(source.get("cuti_approved_by")) == str(actor))
        already_applied = (local.get("cuti_status") == "active" and local.get("cuti_start_date") == payload["start_date"]
                           and local.get("cuti_end_date") == payload["end_date"]
                           and local.get("cuti_approved_by") == payload["approved_by"])
    else:
        live = (str(source.get("is_active")) == "0" and source.get("resigned_at") is not None
                and actor is not None and str(source.get("resigned_by")) == str(actor))
        already_applied = (str(local.get("is_active")) == "0" and local.get("resigned_at") is not None
                           and local.get("resigned_by") == payload["approved_by"])
    return live and not already_applied

def differences(kind, local, links):
    fields = COMMON + (LEAVE if kind == "cuti_requests" else ())
    by_id = {int(row["id"]): row for row in local}
    result = collections.Counter()
    for link in links:
        row = by_id.get(int(link["local_id"]))
        if not row:
            result["missing_local"] += 1
            continue
        actual = normalize(row, fields)
        source = link["source_payload"]
        for key in fields:
            if actual[key] != source.get(key):
                result[key] += 1
    return result


def drift_origins(kind, local, links):
    fields = COMMON + (LEAVE if kind == "cuti_requests" else ())
    by_id = {int(row["id"]): row for row in local}
    counts = collections.Counter()
    for link in links:
        row = by_id.get(int(link["local_id"]))
        if not row:
            counts["missing_local"] += 1
            continue
        current = normalize(row, fields)
        baseline = normalize(link["local_payload"], fields)
        source = normalize(link["source_payload"], fields)
        for field in fields:
            if current[field] == source[field]:
                continue
            origin = "local_changed_since_sync" if current[field] != baseline[field] else "baseline_divergence"
            counts[origin] += 1
    return counts


def drift_recency(kind, local, links):
    fields = COMMON + (LEAVE if kind == "cuti_requests" else ())
    by_id = {int(row["id"]): row for row in local}
    counts = collections.Counter()
    for link in links:
        row = by_id.get(int(link["local_id"]))
        if not row:
            continue
        current = normalize(row, fields)
        source = normalize(link["source_payload"], fields)
        if current == source:
            continue
        try:
            local_time = datetime.datetime.fromisoformat(current["updated_at"])
            source_time = datetime.datetime.fromisoformat(source["updated_at"])
            origin = "local_newer" if local_time > source_time else (
                "source_newer" if source_time > local_time else "same_time")
        except (TypeError, ValueError):
            origin = "unknown_time"
        counts[origin] += 1
    return counts

def postgres(container, sql):
    result = subprocess.run(["docker", "exec", "-i", container, "sh", "-c",
        'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=sql, text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError("Leave synchronization PostgreSQL operation failed")
    return result.stdout.strip()


def literal(value):
    return "'" + json.dumps(value, ensure_ascii=True).replace("'", "''") + "'::jsonb"


def projection_ctes(effect, kind, status):
    uid = int(effect["user_id"])
    allowed = {"cuti_status", "cuti_start_date", "cuti_end_date", "cuti_days_total",
               "cuti_approved_by", "cuti_approved_at", "is_active", "resigned_at",
               "resigned_by", "remember_token", "resign_reason"}
    if not set(effect["changes"]) <= allowed:
        raise ValueError("Invalid account projection")
    updates = ",".join(f"{key}=v.{key}" for key in effect["changes"])
    sql = f""", account AS (
      UPDATE user_rh u SET {updates}
      FROM jsonb_populate_record(NULL::user_rh,{literal(effect["changes"])}) v
      WHERE u.id={uid} AND EXISTS (SELECT 1 FROM changed) RETURNING u.id
    )"""
    if kind == "resign_requests" and status == "approved":
        sql += """, sessions_removed AS (
          DELETE FROM sessions s USING account a WHERE s.user_id=a.id RETURNING s.id
        ), tokens_removed AS (
          DELETE FROM remember_tokens t USING account a WHERE t.user_id=a.id RETURNING t.id
        ), devices_expired AS (
          UPDATE login_devices d SET expires_at=CURRENT_TIMESTAMP FROM account a
          WHERE d.user_id=a.id RETURNING d.user_id
        )"""
    return sql


def decision_ctes(kind, payload):
    uid = int(payload["user_id"])
    label = "cuti" if kind == "cuti_requests" else "resign"
    outcome = {"approved": "disetujui", "rejected": "ditolak", "pending": "dikembalikan ke status pending"}[payload["status"]]
    message = f"Pengajuan {label} Anda telah {outcome}."
    return f""", audit AS (
      INSERT INTO account_logs (user_id,full_name_after,position_after,pin_changed,created_at)
      SELECT u.id,u.full_name,coalesce(u.position,''),0,CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
      FROM user_rh u WHERE u.id={uid} AND EXISTS (SELECT 1 FROM changed) RETURNING id
    ), notification AS (
      INSERT INTO user_inbox (user_id,title,message,type,is_read,created_at)
      SELECT {uid},'Hasil Pengajuan',{literal(message)} #>> '{{}}','leave_request',0,
      CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' FROM changed RETURNING id
    )"""


def apply(container, kind, actions, commit, identities):
    if kind not in KINDS:
        raise ValueError("Invalid request kind")
    if not actions:
        return
    fields = COMMON + (LEAVE if kind == "cuti_requests" else ())
    columns = ",".join(fields)
    referenced = {action["payload"][key] for action in actions for key in REFERENCES
                  if key in action["payload"] and action["payload"][key] is not None}
    if any(user_id not in identities for user_id in referenced):
        raise ValueError("Missing verified account identity")
    expected_users = [{key: identities[user_id][key] for key in ("id", "full_name", "citizen_id", "unit_code")}
                      for user_id in sorted(referenced)]
    identity_guard = f"""NOT EXISTS (
        SELECT 1 FROM jsonb_to_recordset({literal(expected_users)})
          AS e(id integer,full_name text,citizen_id text,unit_code text)
        LEFT JOIN user_rh u ON u.id=e.id
        WHERE u.id IS NULL OR u.full_name IS DISTINCT FROM e.full_name
          OR u.citizen_id IS DISTINCT FROM e.citizen_id OR u.unit_code IS DISTINCT FROM e.unit_code
    )"""
    statements = ["SET standard_conforming_strings=on; BEGIN;",
                  "SELECT pg_advisory_xact_lock(1804202621);",
                  f"LOCK TABLE {kind} IN SHARE ROW EXCLUSIVE MODE;"]
    if referenced:
        ids = ",".join(str(int(user_id)) for user_id in sorted(referenced))
        statements.append(f"SELECT id FROM user_rh WHERE id IN ({ids}) ORDER BY id FOR UPDATE;")
    for action in actions:
        sid = int(action["source_id"])
        payload = literal(action["payload"])
        if action["action"] == "insert":
            effect = action.get("effect")
            guard = ""
            extra = ""
            if effect:
                uid = int(effect["user_id"])
                guard = f" AND EXISTS (SELECT 1 FROM user_rh u WHERE u.id={uid} AND to_jsonb(u) @> {literal(effect['guard'])})"
                if kind == "cuti_requests":
                    guard += (f" AND NOT EXISTS (SELECT 1 FROM cuti_requests r WHERE r.user_id={uid} "
                              "AND r.status='approved' AND r.start_date<=p.end_date "
                              "AND coalesce(r.actual_end_date,r.end_date)>=p.start_date)")
                extra = projection_ctes(effect, kind, action["payload"]["status"]) + decision_ctes(kind, action["payload"])
            sql = f"""WITH changed AS (
              INSERT INTO {kind} ({columns}) SELECT {','.join('p.' + k for k in fields)}
              FROM jsonb_populate_record(NULL::{kind},{payload}) p
              WHERE {identity_guard} AND NOT EXISTS (SELECT 1 FROM {kind} WHERE request_code=({payload}->>'request_code')) {guard}
              RETURNING id,to_jsonb({kind})-'id' AS local_payload){extra}
              INSERT INTO ems2_leave_sync_links(kind,source_id,local_id,source_payload,local_payload)
              SELECT '{kind}',{sid},id,{payload},local_payload FROM changed;"""
        else:
            lid = int(action["local_id"])
            expected = literal(action["expected"])
            condition = f"r.id={lid} AND to_jsonb(r)={expected} AND {identity_guard}"
            if action["action"] == "link":
                sql = f"""INSERT INTO ems2_leave_sync_links(kind,source_id,local_id,source_payload,local_payload)
                  SELECT '{kind}',{sid},r.id,{payload},to_jsonb(r)-'id' FROM {kind} r WHERE {condition}
                  ON CONFLICT DO NOTHING;"""
            elif action["action"] == "update":
                patch = action["patch"]
                keys = [k for k in fields if k in patch]
                if keys:
                    assignments = ",".join(f"{k}=p.{k}" for k in keys)
                    change = f"UPDATE {kind} r SET {assignments} FROM jsonb_populate_record(NULL::{kind},{literal(patch)}) p WHERE {condition} RETURNING r.id,to_jsonb(r)-'id' AS local_payload"
                else:
                    change = f"SELECT r.id,to_jsonb(r)-'id' AS local_payload FROM {kind} r WHERE {condition}"
                extra = ""
                effect = action.get("effect")
                if effect:
                    uid = int(effect["user_id"])
                    guard = literal(effect["guard"])
                    condition += f" AND EXISTS (SELECT 1 FROM user_rh u WHERE u.id={uid} AND to_jsonb(u) @> {guard})"
                    if kind == "cuti_requests" and action["payload"]["status"] == "approved":
                        start = "p.start_date" if "start_date" in patch else "r.start_date"
                        end = "p.end_date" if "end_date" in patch else "r.end_date"
                        condition += (" AND NOT EXISTS (SELECT 1 FROM cuti_requests other "
                                      f"WHERE other.user_id={uid} AND other.id<>r.id AND other.status='approved' "
                                      f"AND other.start_date<={end} AND coalesce(other.actual_end_date,other.end_date)>={start})")
                    change = f"UPDATE {kind} r SET {assignments} FROM jsonb_populate_record(NULL::{kind},{literal(patch)}) p WHERE {condition} RETURNING r.id,to_jsonb(r)-'id' AS local_payload"
                    extra = projection_ctes(effect, kind, action["payload"]["status"])
                if effect or (action["expected"]["status"] == "pending" and action["payload"]["status"] == "rejected"):
                    extra += decision_ctes(kind, action["payload"])
                sql = f"""WITH changed AS ({change}){extra} UPDATE ems2_leave_sync_links l
                  SET source_payload={payload},local_payload=c.local_payload,checked_at=CURRENT_TIMESTAMP
                  FROM changed c WHERE l.kind='{kind}' AND l.source_id={sid} AND l.local_id=c.id;"""
            else:
                raise ValueError("Invalid action")
        statements.append(sql)
    statements.append("COMMIT;" if commit else "ROLLBACK;")
    postgres(container, "\n".join(statements))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--apply", action="store_true")
    mode.add_argument("--check", action="store_true", help="Execute and roll back")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    source = json.loads(subprocess.check_output(["php", str(ROOT / "scripts/export-ems2-leave.php")], text=True))
    target = json.loads(postgres(args.container, """SELECT json_build_object(
      'users',(SELECT coalesce(json_agg(u),'[]') FROM (SELECT id,full_name,citizen_id,unit_code,is_active,
        cuti_status,cuti_start_date,cuti_end_date,cuti_days_total,cuti_approved_by,cuti_approved_at,
        resigned_at,resigned_by,resign_reason FROM user_rh) u),
      'links',(SELECT coalesce(json_agg(l),'[]') FROM ems2_leave_sync_links l),
      'cuti_requests',(SELECT coalesce(json_agg(r),'[]') FROM cuti_requests r),
      'resign_requests',(SELECT coalesce(json_agg(r),'[]') FROM resign_requests r));"""))
    users = user_mapping(source["users"], target["users"])
    all_actions = {}
    source_users = {int(u["id"]): u for u in source["users"]}
    mapped_source_users = {local_id: source_users[source_id] for source_id, local_id in users.items()}
    local_users = {int(u["id"]): u for u in target["users"]}
    for kind in KINDS:
        links = [l for l in target["links"] if l["kind"] == kind]
        actions, counts = plan(kind, source[kind], target[kind], links, users)
        source_rows = {int(r["id"]): r for r in source[kind]}
        review = 0
        ready = []
        for action in actions:
            action["source_approved_by"] = source_rows[action["source_id"]].get("approved_by")
            effect = approval_effect(kind, action, mapped_source_users, local_users)
            if effect:
                action["effect"] = effect
            if (not effect and needs_live_approval_review(kind, action, mapped_source_users, local_users)) or (
                action["action"] == "update" and not effect and (
                    (action["expected"]["status"] == "pending" and action["payload"]["status"] == "approved")
                    or (action["expected"]["status"] == "approved" and action["payload"]["status"] != "approved")
                    or (action["expected"]["status"] == "approved" and any(
                        key in action["patch"] for key in ("start_date", "end_date", "days_total", "approved_by"))))):
                review += 1
                continue
            ready.append(action)
        all_actions[kind] = ready
        print(kind, json.dumps(counts, sort_keys=True), "account_projections",
              sum("effect" in action for action in ready), "approval_review", review)
        print(kind, "field_differences", json.dumps(differences(kind, target[kind], links), sort_keys=True))
        print(kind, "drift_origins", json.dumps(drift_origins(kind, target[kind], links), sort_keys=True))
        print(kind, "drift_recency", json.dumps(drift_recency(kind, target[kind], links), sort_keys=True))
    if args.apply or args.check:
        identities = {int(user["id"]): user for user in target["users"]}
        for kind in KINDS:
            apply(args.container, kind, all_actions[kind], args.apply, identities)
        print("Committed" if args.apply else "Rolled back")


if __name__ == "__main__":
    main()

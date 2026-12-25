#!/usr/bin/env python3
"""Import public staff chat from an authorized Firebase JSON export. Dry-run by default."""
import argparse
import json
import heapq
import os
import re
import subprocess
from pathlib import Path

DEFAULT_PATH = "ems_live_chat/global_room/messages"


def text(value):
    return value.strip() if isinstance(value, str) else ""


def candidates(document, path):
    node = document
    for part in path.strip("/").split("/"):
        if not isinstance(node, dict) or part not in node:
            raise ValueError("Firebase export does not contain the requested path")
        node = node[part]
    if not isinstance(node, dict):
        raise ValueError("Firebase messages must be an object")
    rows = []
    skipped = 0
    for key, value in node.items():
        if not re.fullmatch(r"[-_A-Za-z0-9]{1,128}", key) or not isinstance(value, dict):
            skipped += 1
            continue
        sender = text(value.get("senderId"))
        role = text(value.get("senderRole"))
        name = text(value.get("senderName"))
        body = text(value.get("text"))
        reply = text(value.get("replyToMessageId"))
        reply_sender = text(value.get("replyToSenderId"))
        created = value.get("createdAt")
        edited = value.get("editedAt")
        if (not re.fullmatch(r"[0-9]{1,10}", sender) or not name or not role
                or role.casefold() == "calon pelamar"
                or text(value.get("recipientSenderId"))
                or text(value.get("recipientName"))
                or (reply_sender and not re.fullmatch(r"[0-9]{1,10}", reply_sender))
                or (reply_sender and not reply)
                or not 1 <= len(body) <= 500
                or any("\x00" in x for x in (name, role, body, reply, reply_sender, text(value.get("senderUnit"))))
                or type(created) is not int or not 946684800000 <= created < 4133980800000):
            skipped += 1
            continue
        rows.append({"key": key, "sender": int(sender), "name": name, "role": role,
                     "unit": text(value.get("senderUnit")), "body": body, "reply": reply or None,
                     "reply_sender": int(reply_sender) if reply_sender else None,
                     "created": created,
                     "edited": edited if type(edited) is int and created <= edited < 4133980800000 else None})
    return sorted(rows, key=lambda row: (row["created"], row["key"])), skipped


def verify_accounts(rows, users):
    accounts = {int(user["id"]): user for user in users}
    verified = []
    for row in rows:
        account = accounts.get(row["sender"])
        if (not account or not text(account.get("citizen_id"))
                or text(account.get("full_name")).casefold() != row["name"].casefold()):
            continue
        verified.append(dict(row, citizen=text(account["citizen_id"])))
    return verified


def ordered_rows(rows):
    by_key = {row["key"]: row for row in rows}
    children = {}
    ready = []
    for row in rows:
        parent = row["reply"]
        if parent in by_key:
            children.setdefault(parent, []).append(row)
        else:
            heapq.heappush(ready, (row["created"], row["key"]))
    ordered = []
    while ready:
        _, key = heapq.heappop(ready)
        ordered.append(dict(by_key[key], sequence=len(ordered)))
        for child in children.get(key, []):
            heapq.heappush(ready, (child["created"], child["key"]))
    return ordered, len(rows) - len(ordered)


def query(container, sql):
    result = subprocess.run(
        ["docker", "exec", "-i", container, "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=sql, text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError("PostgreSQL chat import failed; transaction rolled back")
    return result.stdout


def import_chat(rows, container, namespace, apply=False):
    if not re.fullmatch(r"[-_A-Za-z0-9/]{1,200}", namespace):
        raise ValueError("Invalid source path")
    rows, cyclic = ordered_rows(rows)
    if cyclic:
        raise ValueError("Cyclic message replies in Firebase export")
    payload = json.dumps(rows, ensure_ascii=True).replace("'", "''")
    namespace = namespace.replace("'", "''")
    finish = "COMMIT" if apply else "ROLLBACK"
    action = """
      INSERT INTO live_chat_messages(user_id,sender_name,sender_role,sender_unit,message,
          reply_to_id,reply_name,reply_text,created_at,edited_at)
      VALUES (item.sender,item.name,item.role,item.unit,item.body,parent_id,parent_name,parent_text,
          to_timestamp(item.created / 1000.0),
          CASE WHEN item.edited IS NULL THEN NULL ELSE to_timestamp(item.edited / 1000.0) END)
      RETURNING id INTO new_id;
      INSERT INTO firebase_chat_imports(source_key,message_id) VALUES (source_id,new_id);
      inserted := inserted + 1;
    """ if apply else "new_id := -inserted - 1; inserted := inserted + 1;"
    return query(container, f"""
      SET standard_conforming_strings=on;
      BEGIN;
      SELECT pg_advisory_xact_lock(1804202622) IS NOT NULL;
      CREATE TEMP TABLE incoming_chat ON COMMIT DROP AS
        SELECT * FROM jsonb_to_recordset('{payload}'::jsonb) AS x(
          key text,sender bigint,name text,role text,unit text,body text,reply text,citizen text,
          reply_sender bigint,created bigint,edited bigint,sequence bigint);
      CREATE TEMP TABLE chat_import_preview (
        source_key text PRIMARY KEY, message_id bigint, sender bigint, name text, body text
      ) ON COMMIT DROP;
      INSERT INTO chat_import_preview
        SELECT f.source_key,m.id,m.user_id,m.sender_name,m.message FROM firebase_chat_imports f
        JOIN live_chat_messages m ON m.id=f.message_id;
      DO $import$ DECLARE item record; source_id text; new_id bigint; parent_id bigint;
        parent_name text; parent_text text; parent_user bigint;
        inserted integer := 0; existing integer := 0; skipped integer := 0;
      BEGIN
        FOR item IN SELECT * FROM incoming_chat ORDER BY sequence LOOP
          source_id := '{namespace}/' || item.key;
          IF EXISTS (SELECT 1 FROM firebase_chat_imports WHERE source_key=source_id) THEN
            existing := existing + 1; CONTINUE;
          END IF;
          IF NOT EXISTS (SELECT 1 FROM user_rh WHERE id=item.sender
              AND lower(btrim(full_name))=lower(btrim(item.name))
              AND btrim(citizen_id)=item.citizen) THEN
            skipped := skipped + 1; CONTINUE;
          END IF;
          parent_id := NULL; parent_name := NULL; parent_text := NULL; parent_user := NULL;
          IF item.reply IS NOT NULL THEN
            SELECT message_id,name,body,sender
              INTO parent_id,parent_name,parent_text,parent_user
              FROM chat_import_preview
              WHERE source_key='{namespace}/' || item.reply;
            IF parent_id IS NULL OR (item.reply_sender IS NOT NULL AND parent_user IS DISTINCT FROM item.reply_sender) THEN
              skipped := skipped + 1; CONTINUE;
            END IF;
          END IF;
          {action}
          INSERT INTO chat_import_preview(source_key,message_id,sender,name,body)
            VALUES (source_id,new_id,item.sender,item.name,item.body);
        END LOOP;
        RAISE NOTICE 'inserted=%, existing=%, skipped=%',inserted,existing,skipped;
        CREATE TEMP TABLE chat_import_counts ON COMMIT DROP AS
          SELECT inserted,existing,skipped;
      END $import$;
      SELECT json_build_object('inserted',inserted,'existing',existing,'skipped',skipped)
        FROM chat_import_counts;
      {finish};
    """)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("export", type=Path, help="Authorized Firebase JSON export")
    parser.add_argument("--path", default=DEFAULT_PATH, help="Path within the full Firebase export")
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT is required for identity verification")
    rows, skipped = candidates(json.loads(args.export.read_text()), args.path)
    users = json.loads(subprocess.check_output(
        ["php", str(Path(__file__).with_name("export-ems2-chat-identities.php"))], text=True))
    verified = verify_accounts(rows, users)
    skipped += len(rows) - len(verified)
    result = import_chat(verified, args.container, args.path.strip("/"), args.apply)
    print(result.strip())
    print(f"Excluded before import: {skipped}. " + ("Committed." if args.apply else "Dry run only."))


if __name__ == "__main__":
    main()

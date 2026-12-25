#!/usr/bin/env python3
"""Import missing, owner-verified Roxy conversations without changing local chats."""
import argparse
import base64
from collections import defaultdict
import importlib.util
import json
from pathlib import Path
import subprocess

spec = importlib.util.spec_from_file_location("roxy_audit", Path(__file__).with_name("audit-ems2-roxy-history.py"))
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)


def plan(source, target):
    owners = audit.identity.reviewer_mapping(source["users"], target["users"])
    users = {str(u["id"]): u for u in target["users"]}
    conversations = {str(c["id"]): c for c in target["conversations"]}
    messages = defaultdict(list)
    for message in source["messages"]:
        messages[str(message["conversation_id"])].append(message)
    result = []
    for c in source["conversations"]:
        owner = owners.get(str(c["user_id"]))
        if not owner:
            continue
        user = users[owner]
        unit = str(c.get("unit_code") or "").lower()
        if not unit or unit != str(user.get("unit_code") or "").lower():
            continue
        existing = conversations.get(str(c["id"]))
        if existing and str(existing["user_id"]) == owner and str(existing["unit_code"]).lower() == unit:
            continue
        if any(str(x["user_id"]) == owner and str(x["unit_code"]).lower() == unit
               and x.get("title") == c.get("title") and audit.timestamp(x.get("created_at")) == audit.timestamp(c.get("created_at"))
               for x in target["conversations"]):
            continue
        rows = sorted(messages[str(c["id"])], key=lambda m: int(m["id"]))
        if not rows or any(str(m["user_id"]) != str(c["user_id"]) or m["sender"] not in ("user", "bot") for m in rows):
            continue
        if any(str(m["user_id"]) == owner and m["sender"] == row["sender"] and m["content"] == row["content"]
               for m in target["messages"] for row in rows):
            continue
        result.append({"conversation": c, "owner": int(owner), "identity": {
            field: user.get(field) for field in ("full_name", "citizen_id", "unit_code")}, "messages": rows})
    return result


def apply(query, rows):
    payload = base64.b64encode(json.dumps(rows, ensure_ascii=True).encode()).decode()
    return query("""BEGIN;
    SELECT pg_advisory_xact_lock(837222);
    DO $body$
    DECLARE item jsonb; c jsonb; m jsonb; owner_id integer; new_id integer;
      message_id integer; ids jsonb; original_id text; reply_id text; entry record;
    BEGIN
      FOR item IN SELECT value FROM jsonb_array_elements(convert_from(decode('""" + payload + """','base64'),'UTF8')::jsonb) LOOP
        c := item->'conversation'; owner_id := (item->>'owner')::integer;
        IF EXISTS (SELECT 1 FROM ems2_roxy_conversation_imports WHERE source_id=(c->>'id')::integer) THEN CONTINUE; END IF;
        PERFORM 1 FROM user_rh u WHERE u.id=owner_id
          AND u.full_name IS NOT DISTINCT FROM item->'identity'->>'full_name'
          AND u.citizen_id IS NOT DISTINCT FROM item->'identity'->>'citizen_id'
          AND u.unit_code IS NOT DISTINCT FROM item->'identity'->>'unit_code'
          AND lower(u.unit_code)=lower(c->>'unit_code') FOR SHARE;
        IF NOT FOUND THEN CONTINUE; END IF;
        IF EXISTS (SELECT 1 FROM bot_conversations b WHERE b.user_id=owner_id
          AND lower(b.unit_code)=lower(c->>'unit_code') AND
          (b.id=(c->>'id')::integer OR (b.title IS NOT DISTINCT FROM c->>'title'
            AND b.created_at=(c->>'created_at')::timestamp))) THEN CONTINUE; END IF;
        IF EXISTS (SELECT 1 FROM bot_messages b JOIN jsonb_array_elements(item->'messages') s
          ON b.sender=s->>'sender' AND b.content=s->>'content' WHERE b.user_id=owner_id) THEN CONTINUE; END IF;
        INSERT INTO bot_conversations(unit_code,user_id,title,status,created_at,updated_at,last_message_at)
          VALUES (c->>'unit_code',owner_id,c->>'title',c->>'status',(c->>'created_at')::timestamp,
            (c->>'updated_at')::timestamp,(c->>'last_message_at')::timestamp) RETURNING id INTO new_id;
        ids := '{}'::jsonb;
        FOR m IN SELECT value FROM jsonb_array_elements(item->'messages') LOOP
          INSERT INTO bot_messages(conversation_id,user_id,sender,content,answer_source,expression_tag,created_at)
            VALUES (new_id,owner_id,m->>'sender',m->>'content',nullif(m->>'answer_source',''),
              m->>'expression_tag',(m->>'created_at')::timestamp) RETURNING id INTO message_id;
          ids := ids || jsonb_build_object(m->>'id',message_id);
        END LOOP;
        FOR m IN SELECT value FROM jsonb_array_elements(item->'messages') LOOP
          original_id := m->>'id'; reply_id := m->>'reply_to_message_id';
          IF reply_id IS NOT NULL AND ids ? reply_id THEN
            UPDATE bot_messages SET reply_to_message_id=(ids->>reply_id)::integer WHERE id=(ids->>original_id)::integer;
          END IF;
        END LOOP;
        INSERT INTO ems2_roxy_conversation_imports(source_id,conversation_id) VALUES ((c->>'id')::integer,new_id);
      END LOOP;
    END $body$;
    SELECT 'imported=' || count(*) FROM ems2_roxy_conversation_imports;
    COMMIT;""")
    

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    source, target = audit.load_data(args.container)
    rows = plan(source, target)
    print(f"verified missing conversations={len(rows)} messages={sum(len(r['messages']) for r in rows)}", flush=True)
    if args.apply:
        command = ["docker", "exec", "-i", args.container, "sh", "-c",
                   'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq']
        print(apply(lambda sql: subprocess.check_output(command, input=sql, text=True), rows).strip().splitlines()[-1])


if __name__ == "__main__":
    main()

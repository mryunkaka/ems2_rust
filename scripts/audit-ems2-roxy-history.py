#!/usr/bin/env python3
"""Compare private Roxy history by verified owner without printing chat content."""
import argparse
from datetime import datetime
from collections import Counter, defaultdict
import importlib.util
import json
import os
from pathlib import Path
import subprocess

spec = importlib.util.spec_from_file_location("interview_audit", Path(__file__).with_name("audit-ems2-interview-history.py"))
identity = importlib.util.module_from_spec(spec)
spec.loader.exec_module(identity)


def timestamp(value):
    try:
        return datetime.fromisoformat(str(value)).isoformat()
    except ValueError:
        return str(value or "")


def audit(source, target):
    owners = identity.reviewer_mapping(source["users"], target["users"])
    target_conversations = {str(c["id"]): c for c in target["conversations"]}
    imported = {str(row["source_id"]): str(row["conversation_id"]) for row in target.get("imports", [])
                if row["conversation_id"] is not None}
    target_messages = defaultdict(list)
    for message in target["messages"]:
        target_messages[str(message["conversation_id"])].append(message)
    source_messages = defaultdict(list)
    for message in source["messages"]:
        source_messages[str(message["conversation_id"])].append(message)

    counts = Counter()
    for conversation in source["conversations"]:
        owner = owners.get(str(conversation["user_id"]))
        if owner is None:
            counts["unverified_owner"] += 1
            continue
        local = target_conversations.get(imported.get(str(conversation["id"]), str(conversation["id"])))
        if not local or str(local["user_id"]) != owner or str(local["unit_code"]).lower() != str(conversation["unit_code"]).lower():
            alternatives = [c for c in target["conversations"] if str(c["user_id"]) == owner
                and str(c["unit_code"]).lower() == str(conversation["unit_code"]).lower()
                and c.get("title") == conversation.get("title") and timestamp(c.get("created_at")) == timestamp(conversation.get("created_at"))]
            if len(alternatives) != 1:
                counts["missing_or_owner_conflict"] += 1
                unmatched = source_messages[str(conversation["id"])]
                counts["messages_in_unmatched_conversation"] += len(unmatched)
                for message in unmatched:
                    if str(message["user_id"]) != str(conversation["user_id"]):
                        counts["source_message_owner_conflict"] += 1
                        continue
                    if any(str(m["user_id"]) == owner and m["sender"] == message["sender"] and m["content"] == message["content"]
                           for m in target["messages"]):
                        counts["unmatched_conversation_content_already_present"] += 1
                    else:
                        counts["unmatched_conversation_missing_content"] += 1
                continue
            local = alternatives[0]
            counts["matched_conversation_by_owner_title_date"] += 1
        counts["verified_conversation"] += 1
        fields = ("sender", "content", "created_at", "answer_source", "expression_tag")
        def signature(message, selected):
            return tuple(timestamp(message.get(f)) if f == "created_at" else str(message.get(f) or "") for f in selected)
        local_messages = [m for m in target_messages[str(local["id"])] if str(m["user_id"]) == owner]
        available = Counter(signature(m, fields) for m in local_messages)
        content_only = Counter(signature(m, ("sender", "content")) for m in local_messages)
        for message in source_messages[str(conversation["id"])]:
            if str(message["user_id"]) != str(conversation["user_id"]):
                counts["source_message_owner_conflict"] += 1
                continue
            key = signature(message, fields)
            if available[key]:
                counts["matching_message"] += 1
                available[key] -= 1
            elif content_only[signature(message, ("sender", "content"))]:
                counts["matching_content_different_metadata"] += 1
                matches = [m for m in local_messages if signature(m, ("sender", "content")) == signature(message, ("sender", "content"))]
                if len(matches) == 1:
                    for field in fields:
                        if signature(matches[0], (field,)) != signature(message, (field,)):
                            counts["different_" + field] += 1
            else:
                counts["missing_content"] += 1
    return dict(counts)


def load_data(container):
    source = json.loads(subprocess.check_output(["php", str(Path(__file__).with_suffix(".php"))], text=True))
    command = ["docker", "exec", "-i", container, "sh", "-c",
               'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq']
    sql = """SELECT json_build_object(
      'imports',(SELECT coalesce(json_agg(x),'[]') FROM (SELECT source_id,conversation_id FROM ems2_roxy_conversation_imports) x),
      'users',(SELECT coalesce(json_agg(x),'[]') FROM (SELECT id,full_name,citizen_id,unit_code FROM user_rh) x),
      'conversations',(SELECT coalesce(json_agg(x),'[]') FROM (SELECT id,user_id,unit_code,title,status,created_at,updated_at,last_message_at FROM bot_conversations) x),
      'messages',(SELECT coalesce(json_agg(x),'[]') FROM (SELECT id,conversation_id,user_id,sender,content,reply_to_message_id,answer_source,expression_tag,created_at FROM bot_messages) x));"""
    target = json.loads(subprocess.check_output(command, input=sql, text=True))
    return source, target


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    source, target = load_data(args.container)
    print(json.dumps(audit(source, target), indent=2))


if __name__ == "__main__":
    main()

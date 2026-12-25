import importlib.util
import json
import os
from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[2]
spec = importlib.util.spec_from_file_location("chat_import", ROOT / "scripts/import-firebase-live-chat.py")
chat = importlib.util.module_from_spec(spec)
spec.loader.exec_module(chat)
CONTAINER = os.environ.get("EMS2_QA_POSTGRES_CONTAINER", "")


def export(messages):
    return {"ems_live_chat": {"global_room": {"messages": messages}}}


def message(**changes):
    return dict(senderId="1", senderName="QA O'Brien", senderRole="Staff", senderUnit="roxwood",
                text="Hello", createdAt=1700000000000, **changes)


class FirebaseChatImportTests(unittest.TestCase):
    def test_private_and_unverified_messages_are_excluded(self):
        private = message()
        private.update(senderId="applicant:abc", senderRole="Calon Pelamar")
        reply = message()
        reply.update(recipientSenderId="applicant:abc")
        other = message()
        other.update(senderId="guest:abc")
        rows, skipped = chat.candidates(export({"a": message(), "b": private, "c": reply, "d": other}), chat.DEFAULT_PATH)
        self.assertEqual((len(rows), skipped), (1, 3))
        self.assertEqual(chat.verify_accounts(rows, [{"id": 1, "full_name": "QA O'Brien", "citizen_id": ""}]), [])
        verified = chat.verify_accounts(rows, [{"id": 1, "full_name": "QA O'Brien", "citizen_id": "QA123456"}])
        self.assertEqual(verified[0]["citizen"], "QA123456")

    def test_replies_are_ordered_before_import_even_with_equal_timestamps(self):
        parent = message()
        child = message()
        child.update(replyToMessageId="z-parent", replyToSenderId="1")
        rows, _ = chat.candidates(export({"a-child": child, "z-parent": parent}), chat.DEFAULT_PATH)
        ordered, cyclic = chat.ordered_rows(rows)
        self.assertEqual([row["key"] for row in ordered], ["z-parent", "a-child"])
        self.assertEqual(cyclic, 0)
        ordered[0]["reply"] = "a-child"
        self.assertEqual(chat.ordered_rows(ordered)[1], 2)


@unittest.skipUnless(CONTAINER.startswith("ems2-qa-chat-"), "Dedicated QA container required")
class FirebaseChatPostgresTests(unittest.TestCase):
    def test_import_replies_dry_run_and_deletion(self):
        chat.query(CONTAINER, "CREATE TABLE user_rh(id bigint PRIMARY KEY, full_name text, citizen_id text);"
                   "INSERT INTO user_rh VALUES (1,'QA O''Brien','QA123456'),(2,'Other','OTHER123');")
        for name in ["2026_12_18_000023_create_live_chat_messages.rs",
                     "2026_12_18_000031_create_firebase_chat_imports.rs"]:
            sql = re.search(r'r#"(.*?)"#', (ROOT / "database/migrations" / name).read_text(), re.S)[1]
            chat.query(CONTAINER, sql + ";")
        first = message()
        reply = message()
        reply.update(text="Reply", createdAt=1700000001000, replyToMessageId="first", replyToSenderId="1")
        wrong = message()
        wrong.update(senderId="2", senderName="Other")
        rows, _ = chat.candidates(export({"first": first, "reply": reply, "wrong": wrong}), chat.DEFAULT_PATH)
        rows = chat.verify_accounts(rows, [
            {"id": 1, "full_name": "QA O'Brien", "citizen_id": "QA123456"},
            {"id": 2, "full_name": "Other", "citizen_id": "MISMATCH"},
        ])

        def counts(apply):
            result = chat.import_chat(rows, CONTAINER, chat.DEFAULT_PATH, apply)
            return json.loads(result.strip().splitlines()[-1])

        self.assertEqual(counts(False), {"inserted": 2, "existing": 0, "skipped": 1})
        self.assertEqual(chat.query(CONTAINER, "SELECT count(*) FROM live_chat_messages;").strip(), "0")
        self.assertEqual(counts(True), {"inserted": 2, "existing": 0, "skipped": 1})
        self.assertEqual(counts(True), {"inserted": 0, "existing": 2, "skipped": 1})
        self.assertEqual(chat.query(CONTAINER, "SELECT count(*) FROM live_chat_messages WHERE reply_to_id IS NOT NULL;").strip(), "1")
        chat.query(CONTAINER, "DELETE FROM live_chat_messages WHERE reply_to_id IS NOT NULL;")
        self.assertEqual(counts(True), {"inserted": 0, "existing": 2, "skipped": 1})

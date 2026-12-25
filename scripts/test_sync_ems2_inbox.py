import importlib.util
import os
from pathlib import Path
import subprocess
import time
import unittest
import uuid

spec = importlib.util.spec_from_file_location(
    "inbox_sync", Path(__file__).with_name("sync-ems2-inbox.py")
)
inbox_sync = importlib.util.module_from_spec(spec)
spec.loader.exec_module(inbox_sync)


class InboxAccountMatchingTests(unittest.TestCase):
    def test_matching_citizen_in_same_unit_allows_name_changes(self):
        source = {"full_name": "Old", "citizen_id": "ABC", "unit_code": "Roxwood"}
        target = {"full_name": "New", "citizen_id": "ABC", "unit_code": "roxwood"}
        self.assertTrue(inbox_sync.same_account(source, target))

    def test_same_citizen_in_different_unit_is_rejected(self):
        source = {"full_name": "Same", "citizen_id": "ABC", "unit_code": "alta"}
        target = {"full_name": "Same", "citizen_id": "ABC", "unit_code": "roxwood"}
        self.assertFalse(inbox_sync.same_account(source, target))

    def test_missing_citizen_requires_matching_name(self):
        source = {"full_name": "Name", "citizen_id": None, "unit_code": None}
        self.assertTrue(inbox_sync.same_account(source, dict(source)))
        self.assertFalse(inbox_sync.same_account(source, dict(source, full_name="Other")))
        self.assertFalse(inbox_sync.same_account(source, None))

    def test_remapped_id_requires_unique_citizen_name_and_unit(self):
        source = dict(id=7, full_name="QA Name", citizen_id="QA-ID", unit_code="roxwood")
        collision = dict(id=7, full_name="Other", citizen_id="OTHER", unit_code="roxwood")
        match = dict(source, id=42)
        by_id = {7: collision, 42: match}
        self.assertEqual(inbox_sync.resolve_account(source, by_id, {"QA-ID": [match]}), match)
        self.assertIsNone(inbox_sync.resolve_account(source, by_id, {"QA-ID": [match, dict(match, id=43)]}))
        self.assertIsNone(inbox_sync.resolve_account(source, by_id, {"QA-ID": [dict(match, unit_code="alta")]}))
        self.assertIsNone(inbox_sync.resolve_account(dict(source, citizen_id=None), by_id, {}))

    def test_quarantine_keeps_message_without_raw_identity(self):
        row = dict(id=10, user_id=1, title="QA", message="Private", type="info", is_read=0,
                   created_at="2026-01-01 12:00:00")
        result = inbox_sync.quarantine_entry(row, dict(full_name="Name", citizen_id="QA-ID", unit_code="roxwood"))
        self.assertEqual(result["reason"], "account_mismatch")
        self.assertEqual(len(result["identity_digest"]), 64)
        self.assertNotIn("QA-ID", str(result))
        self.assertEqual(inbox_sync.quarantine_entry(row, None)["reason"], "missing_source_account")

    def test_changed_citizen_requires_unique_corroborating_identity(self):
        source = dict(id=7, full_name="QA Name", citizen_id="OLD", unit_code="roxwood",
                      tanggal_lahir_ic="1990-01-01", no_hp_ic="12345", kode_nomor_induk_rs="QA-7")
        target = dict(source, id=42, citizen_id="NEW")
        self.assertEqual(inbox_sync.resolve_account(source, {42: target}, {"NEW": [target]}), target)
        self.assertIsNone(inbox_sync.resolve_account(source, {42: target, 43: dict(target, id=43)}, {}))
        for field in ("tanggal_lahir_ic", "no_hp_ic", "kode_nomor_induk_rs"):
            self.assertIsNone(inbox_sync.resolve_account(source, {42: dict(target, **{field: None})}, {}))
        self.assertIsNone(inbox_sync.resolve_account(source, {42: dict(target, unit_code="alta")}, {}))


@unittest.skipUnless(os.environ.get("EMS2_INBOX_PG_TEST") == "1", "requires isolated PostgreSQL")
class InboxPostgresTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.container = "ems2-inbox-qa-" + uuid.uuid4().hex[:10]
        subprocess.run(
            ["docker", "run", "--rm", "-d", "--name", cls.container,
             "-e", "POSTGRES_PASSWORD=qa-only", "postgres:18-alpine"],
            check=True, stdout=subprocess.DEVNULL,
        )
        try:
            for _ in range(60):
                ready = subprocess.run(
                    ["docker", "exec", cls.container, "pg_isready", "-U", "postgres"],
                    stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                )
                if ready.returncode == 0:
                    break
                time.sleep(1)
            else:
                raise RuntimeError("PostgreSQL did not start")
            cls.sql("""CREATE TABLE user_rh(id integer PRIMARY KEY,full_name text,citizen_id text,unit_code text,
                  tanggal_lahir_ic date,no_hp_ic text,kode_nomor_induk_rs text);
                CREATE TABLE user_inbox(id serial PRIMARY KEY,user_id integer REFERENCES user_rh(id),
                  title text,message text,type text,is_read smallint,created_at timestamp);
                CREATE TABLE ems2_inbox_imports(source_id bigint PRIMARY KEY,
                  inbox_id integer UNIQUE REFERENCES user_inbox(id) ON DELETE SET NULL);
                CREATE TABLE ems2_inbox_quarantine(source_id bigint PRIMARY KEY,source_user_id bigint NOT NULL,
                  identity_digest text NOT NULL,reason text NOT NULL,title text,message text,type text,is_read smallint,
                  created_at timestamp,resolved_at timestamptz,captured_at timestamptz DEFAULT CURRENT_TIMESTAMP);
                INSERT INTO user_rh(id,full_name,citizen_id,unit_code) VALUES (1,'QA Name','QA-ID','roxwood');""")
        except BaseException:
            cls.tearDownClass()
            raise

    @classmethod
    def tearDownClass(cls):
        subprocess.run(["docker", "stop", cls.container], stdout=subprocess.DEVNULL,
                       stderr=subprocess.DEVNULL)

    def setUp(self):
        self.sql("TRUNCATE ems2_inbox_imports,user_inbox,ems2_inbox_quarantine RESTART IDENTITY")

    @classmethod
    def sql(cls, statement, check=True):
        return subprocess.run(
            ["docker", "exec", "-i", cls.container, "psql", "-U", "postgres",
             "-v", "ON_ERROR_STOP=1", "-Atq"],
            input=statement, text=True, capture_output=True, check=check,
        )

    def test_import_repeat_delete_and_identity_change(self):
        row = dict(id=10, user_id=1, title="QA", message="It's a test", type="info",
                   is_read=0, created_at="2026-01-01 12:00:00",
                   expected_name="QA Name", expected_citizen="QA-ID", expected_unit="roxwood")
        self.sql(inbox_sync.reconciliation_sql([row], True))
        self.sql(inbox_sync.reconciliation_sql([row], True))
        self.assertEqual(self.sql("SELECT count(*) FROM user_inbox").stdout.strip(), "1")
        self.sql("DELETE FROM user_inbox")
        self.sql(inbox_sync.reconciliation_sql([row], True))
        self.assertEqual(self.sql("SELECT count(*) FROM user_inbox").stdout.strip(), "0")
        self.assertEqual(self.sql("SELECT count(*) FROM ems2_inbox_imports WHERE inbox_id IS NULL").stdout.strip(), "1")
        changed = dict(row, id=11, expected_unit="alta")
        result = self.sql(inbox_sync.reconciliation_sql([changed], True), check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(self.sql("SELECT count(*) FROM ems2_inbox_imports").stdout.strip(), "1")

    def test_quarantine_is_private_and_resolves_after_verified_import(self):
        row = dict(id=20, user_id=1, title="QA", message="Private", type="info",
                   is_read=0, created_at="2026-01-02 12:00:00")
        entry = inbox_sync.quarantine_entry(row, dict(full_name="Different", citizen_id="OTHER", unit_code="roxwood"))
        self.sql(inbox_sync.reconciliation_sql([], True, [entry]))
        self.assertEqual(self.sql("SELECT count(*) FROM user_inbox WHERE id > 0 AND title='QA'").stdout.strip(), "0")
        self.assertEqual(self.sql("SELECT count(*) FROM ems2_inbox_quarantine WHERE resolved_at IS NULL").stdout.strip(), "1")
        verified = dict(row, expected_name="QA Name", expected_citizen="QA-ID", expected_unit="roxwood")
        self.sql(inbox_sync.reconciliation_sql([verified], True))
        self.assertEqual(self.sql("SELECT count(*) FROM ems2_inbox_quarantine WHERE resolved_at IS NOT NULL").stdout.strip(), "1")
        self.assertEqual(self.sql("SELECT count(*) FROM ems2_inbox_imports WHERE source_id=20").stdout.strip(), "1")

    def test_remapped_account_cannot_reassign_existing_import(self):
        self.sql("INSERT INTO user_rh(id,full_name,citizen_id,unit_code) VALUES (2,'Other Name','OTHER-ID','roxwood')")
        row = dict(id=30, user_id=1, title="Remapped QA", message="Private", type="info", is_read=0,
                   created_at="2026-01-03 12:00:00", expected_name="QA Name",
                   expected_citizen="QA-ID", expected_unit="roxwood")
        self.sql(inbox_sync.reconciliation_sql([row], True))
        changed = dict(row, user_id=2, expected_name="Other Name", expected_citizen="OTHER-ID")
        self.assertNotEqual(self.sql(inbox_sync.reconciliation_sql([changed], True), check=False).returncode, 0)
        self.assertEqual(self.sql("SELECT user_id FROM user_inbox WHERE title='Remapped QA'").stdout.strip(), "1")

    def test_corroborated_identity_is_rechecked_before_import(self):
        self.sql("UPDATE user_rh SET tanggal_lahir_ic='1990-01-01',no_hp_ic='12345',kode_nomor_induk_rs='QA-1'")
        row = dict(id=40, user_id=1, title="Corroborated", message="Private", type="info",
                   is_read=0, created_at="2026-01-04 12:00:00", expected_name="QA Name",
                   expected_citizen="QA-ID", expected_unit="roxwood", verify_extended=True,
                   expected_dob="1990-01-01", expected_phone="12345", expected_employee="QA-1")
        changed = dict(row, expected_phone="different")
        self.assertNotEqual(self.sql(inbox_sync.reconciliation_sql([changed], True), check=False).returncode, 0)
        self.sql(inbox_sync.reconciliation_sql([row], True))
        self.assertEqual(self.sql("SELECT count(*) FROM user_inbox WHERE title='Corroborated'").stdout.strip(), "1")


if __name__ == "__main__":
    unittest.main()

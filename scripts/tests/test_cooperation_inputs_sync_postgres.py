import importlib.util
import os
from pathlib import Path
import subprocess
import sys
import unittest

spec = importlib.util.spec_from_file_location(
    "cooperation_sync", Path(__file__).resolve().parents[1] / "sync-ems2-cooperation-inputs.py")
sync = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sync)
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
copy_spec = importlib.util.spec_from_file_location(
    "cooperation_kta", Path(__file__).resolve().parents[1] / "copy-cooperation-kta.py")
kta = importlib.util.module_from_spec(copy_spec)
copy_spec.loader.exec_module(kta)
CONTAINER = os.environ.get("EMS2_QA_POSTGRES_CONTAINER", "")


@unittest.skipUnless(CONTAINER.startswith("ems2-qa-cooperation-"), "Dedicated QA container required")
class CooperationSyncTests(unittest.TestCase):
    def sql(self, sql):
        result = subprocess.run(
            ["docker", "exec", "-i", CONTAINER, "sh", "-c",
             'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
            input="SET search_path TO qa_cooperation_sync,public;\n" + sql, text=True, capture_output=True)
        if result.returncode:
            self.fail(result.stderr)
        return result.stdout

    def setUp(self):
        sync.postgres(CONTAINER, """
          DROP SCHEMA IF EXISTS qa_cooperation_sync CASCADE;
          CREATE SCHEMA qa_cooperation_sync;
          SET search_path TO qa_cooperation_sync,public;
          CREATE TABLE user_rh(id integer PRIMARY KEY,full_name text,citizen_id text);
          CREATE TABLE general_affair_cooperations(id bigint PRIMARY KEY,unit_code text,institution_name text);
          CREATE TABLE secretary_file_records(id bigserial PRIMARY KEY,file_code text UNIQUE,file_category text,
            reference_number text,title text,counterparty_name text,document_date date,document_time time,
            status text,keywords text,description text,created_by integer,owner_division text,paid_by integer,
            paid_at timestamp,updated_at timestamp);
          CREATE TABLE secretary_file_record_attachments(id bigserial PRIMARY KEY,record_id bigint,
            file_path text,file_name text,sort_order integer);
          CREATE TABLE general_affair_cooperation_inputs(id bigserial PRIMARY KEY,source_id bigint UNIQUE,
            code text UNIQUE,unit_code text,cooperation_id bigint,document_at timestamp,input_by integer,
            input_by_name text,setting_snapshot jsonb,quota_snapshot text,medicine_total integer,status text,
            notes text,updated_by integer,updated_at timestamp,kta_path text);
          CREATE TABLE ems2_cooperation_input_source_links(source_id bigint PRIMARY KEY,
            input_id bigint UNIQUE REFERENCES general_affair_cooperation_inputs(id) ON DELETE SET NULL,
            source_snapshot jsonb,conflict_fields text[] NOT NULL DEFAULT '{}',
            source_deleted boolean NOT NULL DEFAULT false,synced_at timestamptz DEFAULT CURRENT_TIMESTAMP);
          INSERT INTO user_rh VALUES (1,'QA User','QA1');
          INSERT INTO general_affair_cooperations VALUES (1,'roxwood','QA Institution');
        """)
        self.row = dict(id=10,file_code="QA-1",title="QA User",document_date="2026-12-20",
                        document_time="10:00:00",status="draft",description=None,paid_at=None,
                        paid_by=None,created_by=1,creator_name="QA User",creator_citizen="QA1",
                        payer_name=None,payer_citizen=None,institution="QA Institution",unit="roxwood",
                        kta_path="storage/general_affair/qa.png")

    def tearDown(self):
        sync.postgres(CONTAINER, "DROP SCHEMA IF EXISTS qa_cooperation_sync CASCADE;")

    def run_sync(self, rows):
        return self.sql(sync.synchronization_sql(rows, True))

    def test_copied_kta_links_both_records_without_overwriting(self):
        self.run_sync([dict(self.row, kta_path=None)])
        path = "cooperation-kta/" + "a" * 64 + ".png"
        copied = [{"id": 10, "attachments": [{"status": "copied", "path": path}]}]
        self.assertIn("linked=0", self.sql(kta.link_sql(copied, "alta")))
        self.assertIn("linked=1", self.sql(kta.link_sql(copied, "roxwood")))
        self.assertEqual(self.sql("SELECT kta_path FROM general_affair_cooperation_inputs;").strip(), path)
        self.assertEqual(self.sql("SELECT file_path FROM secretary_file_record_attachments WHERE file_name='KTA';").strip(), path)
        self.assertIn("linked=0", self.sql(kta.link_sql(copied, "roxwood")))
        self.sql("UPDATE general_affair_cooperation_inputs SET kta_path=NULL;")
        self.assertIn("linked=0", self.sql(kta.link_sql(copied, "roxwood")))
        with self.assertRaises(ValueError):
            kta.link_sql(copied, "roxwood'; DELETE")

    def test_updates_conflicts_and_tombstones(self):
        self.assertIn("initialized=1", self.run_sync([self.row]))
        self.assertIn("conflicts=0", self.run_sync([self.row]))
        self.assertEqual(self.sql("SELECT count(*) FROM secretary_file_record_attachments;").strip(), "1")
        self.row["kta_path"] = "storage/general_affair/updated.png"
        self.run_sync([self.row])
        self.assertEqual(self.sql("SELECT file_path FROM secretary_file_record_attachments;").strip(),
                         "storage/general_affair/updated.png")
        self.row["description"] = "source edit"
        self.run_sync([self.row])
        self.assertEqual(self.sql("SELECT description FROM secretary_file_records;").strip(), "source edit")
        self.sql("UPDATE secretary_file_records SET description='local edit';")
        self.row["description"] = "second source edit"
        self.assertIn("conflicts=1", self.run_sync([self.row]))
        self.assertEqual(self.sql("SELECT description FROM secretary_file_records;").strip(), "local edit")
        self.row["description"] = "source edit"
        self.assertIn("conflicts=0", self.run_sync([self.row]))
        self.sql("DELETE FROM general_affair_cooperation_inputs;")
        self.assertIn("initialized=1", self.run_sync([self.row]))
        self.assertEqual(self.sql("SELECT count(*) FROM general_affair_cooperation_inputs;").strip(), "0")

    def test_mapping_retry_and_rollback(self):
        self.row["institution"] = "Missing"
        self.assertIn("conflicts=1", self.run_sync([self.row]))
        self.row["institution"] = "QA Institution"
        self.assertIn("initialized=1", self.run_sync([self.row]))
        self.row["status"] = "review"
        self.sql(sync.synchronization_sql([self.row], False))
        self.assertEqual(self.sql("SELECT status FROM secretary_file_records;").strip(), "draft")
        self.run_sync([self.row])
        self.assertEqual(self.sql("SELECT status FROM secretary_file_records;").strip(), "review")
        other = dict(self.row, id=11, file_code="QA-2")
        self.run_sync([other])
        self.assertEqual(self.sql("SELECT count(*) FROM secretary_file_records;").strip(), "2")
        self.assertEqual(self.sql("SELECT count(*) FROM ems2_cooperation_input_source_links WHERE source_deleted;").strip(), "1")

    def test_initial_institution_repair_requires_shared_tag_and_no_local_edit(self):
        self.run_sync([self.row])
        self.sql("""
          INSERT INTO general_affair_cooperations VALUES (2,'roxwood','Other');
          UPDATE general_affair_cooperation_inputs SET cooperation_id=2,updated_by=1;
          UPDATE ems2_cooperation_input_source_links SET source_snapshot=NULL;
        """)
        self.assertIn("conflicts=1", self.run_sync([self.row]))
        self.assertEqual(self.sql("SELECT cooperation_id FROM general_affair_cooperation_inputs;").strip(), "2")
        self.sql("UPDATE general_affair_cooperation_inputs SET updated_by=NULL;")
        self.assertIn("conflicts=0", self.run_sync([self.row]))
        self.assertEqual(self.sql("SELECT cooperation_id FROM general_affair_cooperation_inputs;").strip(), "1")

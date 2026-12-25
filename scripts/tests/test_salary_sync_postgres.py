import importlib.util
import os
from pathlib import Path
import subprocess
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
spec = importlib.util.spec_from_file_location("salary_sync", Path(__file__).resolve().parents[1] / "sync-ems2-salaries.py")
sync = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sync)
CONTAINER = os.environ.get("EMS2_QA_POSTGRES_CONTAINER", "")


def sql(statement):
    result = subprocess.run(
        ["docker", "exec", "-i", CONTAINER, "psql", "-U", "qa", "-d", "ems2_qa", "-v", "ON_ERROR_STOP=1", "-Atq"],
        input="SET search_path TO qa_salary,public;\n" + statement, text=True, capture_output=True)
    if result.returncode:
        raise AssertionError(result.stderr[-2000:])
    return result.stdout.strip()


@unittest.skipUnless(CONTAINER.startswith("ems2-qa-salary-"), "Dedicated QA container required")
class SalarySyncTests(unittest.TestCase):
    def setUp(self):
        sql("""
          DROP SCHEMA IF EXISTS qa_salary CASCADE;
          CREATE SCHEMA qa_salary;
          SET search_path TO qa_salary,public;
          CREATE TABLE ems2_salary_snapshots (
            source_id integer PRIMARY KEY,source_medic_id integer,medic_user_id integer,medic_name text,
            medic_jabatan text,period_start date,period_end date,total_transaksi integer,total_item integer,
            total_rupiah integer,bonus_40 integer,status text,paid_by text,paid_at timestamp,unit_code text,
            captured_at timestamptz DEFAULT CURRENT_TIMESTAMP,source_present boolean NOT NULL DEFAULT true,
            source_missing_at timestamptz);
          CREATE VIEW ems2_current_salary_snapshots AS SELECT * FROM ems2_salary_snapshots WHERE source_present;
        """)
        self.original = sync.postgres
        sync.postgres = sql

    def tearDown(self):
        sync.postgres = self.original
        sql("DROP SCHEMA IF EXISTS qa_salary CASCADE")

    def row(self, id, status="pending"):
        return dict(source_id=id, source_medic_id=None, medic_user_id=None, medic_name="QA O'Brien",
                    medic_jabatan=None, period_start="2026-01-05", period_end="2026-01-11",
                    total_transaksi=1, total_item=2, total_rupiah=100, bonus_40=40, status=status,
                    paid_by=None, paid_at=None, unit_code="roxwood")

    def test_missing_rows_are_archived_and_restored(self):
        sync.write_snapshots([self.row(1, "paid"), self.row(2)])
        sync.write_snapshots([self.row(2)])
        self.assertEqual(sql("SELECT count(*) FROM ems2_current_salary_snapshots"), "1")
        self.assertEqual(sql("SELECT status || ',' || (source_missing_at IS NOT NULL)::text FROM ems2_salary_snapshots WHERE source_id=1"), "paid,true")
        sync.write_snapshots([self.row(1, "paid"), self.row(2)])
        self.assertEqual(sql("SELECT count(*) FROM ems2_current_salary_snapshots"), "2")
        self.assertEqual(sql("SELECT source_missing_at IS NULL FROM ems2_salary_snapshots WHERE source_id=1"), "t")
        self.assertEqual(sql("SELECT medic_name FROM ems2_salary_snapshots WHERE source_id=1"), "QA O'Brien")

    def test_empty_and_duplicate_exports_are_rejected(self):
        with self.assertRaises(ValueError):
            sync.write_snapshots([])
        with self.assertRaises(ValueError):
            sync.write_snapshots([self.row(1), self.row(1)])

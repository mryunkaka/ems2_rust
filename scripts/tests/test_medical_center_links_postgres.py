import importlib.util
import os
from pathlib import Path
import subprocess
import unittest

spec = importlib.util.spec_from_file_location("links", Path(__file__).resolve().parents[1] / "sync-ems2-medical-center-links.py")
links = importlib.util.module_from_spec(spec)
spec.loader.exec_module(links)
CONTAINER = os.environ.get("EMS2_QA_POSTGRES_CONTAINER")


def sql(statement):
    result = subprocess.run(["docker", "exec", "-i", CONTAINER, "psql", "-U", "qa", "-d", "ems2_qa",
                             "-v", "ON_ERROR_STOP=1", "-Atq"], input=statement, text=True, capture_output=True)
    if result.returncode:
        raise AssertionError(result.stderr[-2000:])
    return result.stdout.strip()


def fixture():
    return dict(source_medical_record_id=42, remote_record_id="remote-1", hospital_code="roxwood",
                record_code="MR-test", patient_name="QA Patient", visibility_scope="standard")


@unittest.skipUnless(CONTAINER, "Disposable PostgreSQL container required")
class MedicalCenterLinksTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        sql("""
          CREATE TABLE medical_records(id integer PRIMARY KEY,source_provider text,source_hospital text,
            remote_record_id text,record_code text,patient_name text,visibility_scope text);
          CREATE TABLE ems2_medical_integration_source_snapshots(provider text,hospital_code text,remote_record_id text);
          CREATE TABLE ems2_medical_center_mirror_links(hospital_code text,remote_record_id text,
            source_medical_record_id integer,medical_record_id integer UNIQUE REFERENCES medical_records(id),
            source_record_code text,PRIMARY KEY(hospital_code,remote_record_id),
            UNIQUE(hospital_code,source_medical_record_id));
        """)

    def setUp(self):
        sql("""TRUNCATE ems2_medical_center_mirror_links,medical_records,ems2_medical_integration_source_snapshots;
          INSERT INTO medical_records VALUES(10,'ems2','roxwood','42','MR-test','QA Patient','standard');
          INSERT INTO ems2_medical_integration_source_snapshots VALUES('medical_center','roxwood','remote-1');""")

    def test_verified_link_is_idempotent_and_dry_run_does_not_write(self):
        self.assertIn("verified=1", sql(links.sql_for([fixture()], False)))
        self.assertEqual(sql("SELECT count(*) FROM ems2_medical_center_mirror_links"), "0")
        self.assertIn("inserted=1", sql(links.sql_for([fixture()], True)))
        self.assertIn("inserted=0", sql(links.sql_for([fixture()], True)))

    def test_identity_or_visibility_mismatch_does_not_link(self):
        for key, value in [("source_medical_record_id", 43), ("patient_name", "Other"),
                           ("record_code", "Other"), ("visibility_scope", "forensic_private")]:
            row = fixture()
            row[key] = value
            self.assertIn("verified=0", sql(links.sql_for([row], True)))
        self.assertEqual(sql("SELECT count(*) FROM ems2_medical_center_mirror_links"), "0")

    def test_duplicate_source_is_rejected(self):
        with self.assertRaises(ValueError):
            links.sql_for([fixture(), fixture()], True)


if __name__ == "__main__":
    unittest.main()

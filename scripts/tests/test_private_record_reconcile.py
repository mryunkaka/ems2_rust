import importlib.util
import os
from pathlib import Path
import subprocess
import sys
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
spec = importlib.util.spec_from_file_location("private_reconcile", ROOT / "reconcile-ems2-private-records.py")
reconcile = importlib.util.module_from_spec(spec)
spec.loader.exec_module(reconcile)
CONTAINER = os.environ.get("EMS2_QA_POSTGRES_CONTAINER", "")


@unittest.skipUnless(CONTAINER.startswith("ems2-qa-private-"), "Dedicated QA container required")
class PrivateReconcileTests(unittest.TestCase):
    def query(self, sql):
        return subprocess.check_output(
            ["docker", "exec", "-i", CONTAINER, "sh", "-c",
             'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
            input=sql, text=True).strip()

    def test_three_way_merge_preserves_local_edits_and_deletions(self):
        columns = (*reconcile.IDENTITY, *reconcile.CLINICAL)
        self.query("CREATE TABLE medical_records (id int PRIMARY KEY,visibility_scope text,updated_at timestamp," +
                   ",".join(field + " text" for field in columns) + ");"
                   "CREATE TABLE ems2_private_record_links (source_id int PRIMARY KEY,"
                   "local_record_id int REFERENCES medical_records(id) ON DELETE SET NULL,"
                   "source_hashes jsonb,conflict_fields text[] NOT NULL DEFAULT '{}');"
                   "INSERT INTO medical_records(id,visibility_scope,record_code,patient_name,patient_citizen_id,"
                   "remote_diagnosis) VALUES (1,'forensic_private','QA','Patient QA','P1','baseline');"
                   "INSERT INTO ems2_private_record_links(source_id,local_record_id) VALUES (10,1);")
        source = {"id": 10, "record_code": "QA", "patient_name": "Patient QA",
                  "patient_citizen_id": "P1", "remote_diagnosis": "baseline"}
        self.assertEqual(reconcile.reconcile(CONTAINER, [source], False)["initialized"], 1)
        self.assertEqual(self.query("SELECT source_hashes IS NULL FROM ems2_private_record_links;"), "t")
        self.assertEqual(reconcile.reconcile(CONTAINER, [source], True)["initialized"], 1)
        source["remote_diagnosis"] = "source $body$ update"
        self.assertEqual(reconcile.reconcile(CONTAINER, [source], True)["updated"], 1)
        self.assertEqual(self.query("SELECT remote_diagnosis FROM medical_records;"), "source $body$ update")
        self.query("UPDATE medical_records SET remote_diagnosis='local edit';")
        source["remote_diagnosis"] = "another source update"
        self.assertEqual(reconcile.reconcile(CONTAINER, [source], True)["conflicts"], 1)
        self.assertEqual(self.query("SELECT remote_diagnosis FROM medical_records;"), "local edit")
        self.assertEqual(self.query("SELECT conflict_fields FROM ems2_private_record_links;"), "{remote_diagnosis}")
        self.query("UPDATE medical_records SET remote_diagnosis='source $body$ update';")
        self.assertEqual(reconcile.reconcile(CONTAINER, [source], True)["updated"], 1)
        self.assertEqual(self.query("SELECT conflict_fields FROM ems2_private_record_links;"), "{}")
        source["doctor_id"] = 99
        source["ktp_file_path"] = "storage/private/new.png"
        self.assertEqual(reconcile.reconcile(CONTAINER, [source], True)["conflicts"], 1)
        self.assertEqual(self.query("SELECT conflict_fields FROM ems2_private_record_links;"), "{_team,_attachments}")
        source.pop("doctor_id")
        source.pop("ktp_file_path")
        self.assertEqual(reconcile.reconcile(CONTAINER, [source], True)["conflicts"], 0)
        source["patient_citizen_id"] = "different"
        self.assertEqual(reconcile.reconcile(CONTAINER, [source], True)["conflicts"], 1)
        self.assertEqual(self.query("SELECT patient_citizen_id FROM medical_records;"), "P1")
        self.query("DELETE FROM medical_records;")
        self.assertEqual(reconcile.reconcile(CONTAINER, [source], True)["updated"], 0)
        self.assertEqual(self.query("SELECT count(*) FROM medical_records;"), "0")

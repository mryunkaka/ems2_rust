import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location("archive", Path(__file__).with_name("archive-ems2-dump-assistants.py"))
archive = importlib.util.module_from_spec(spec)
spec.loader.exec_module(archive)


class AssistantArchiveTest(unittest.TestCase):
    def setUp(self):
        self.record = {"id": 1, "record_code": "R1", "patient_name": "Patient", "patient_citizen_id": "P1"}
        self.user = {"id": 2, "full_name": "Staff", "citizen_id": None, "unit_code": "roxwood"}
        self.link = {"id": 3, "medical_record_id": 1, "assistant_user_id": 2, "sort_order": 1, "created_at": None}
        self.target = self.record | {"id": 8, "visibility_scope": "standard"}

    def prepare(self, targets):
        return archive.prepare([self.link], [self.record], [self.user], targets)[0]

    def test_matches_only_unique_standard_patient_identity(self):
        self.assertEqual(self.prepare([self.target])["medical_record_id"], 8)
        self.assertIsNone(self.prepare([self.target | {"patient_citizen_id": "other"}])["medical_record_id"])
        self.assertIsNone(self.prepare([self.target | {"visibility_scope": "forensic_private"}])["medical_record_id"])
        self.assertIsNone(self.prepare([self.target, self.target | {"id": 9}])["medical_record_id"])

    def test_private_source_only_matches_private_target(self):
        self.record["visibility_scope"] = "forensic_private"
        self.assertIsNone(self.prepare([self.target])["medical_record_id"])
        row = self.prepare([self.target | {"visibility_scope": "forensic_private"}])
        self.assertEqual(row["medical_record_id"], 8)
        self.assertEqual(row["record_scope"], "forensic_private")
        self.record["visibility_scope"] = "standard"
        self.assertIsNone(self.prepare([self.target | {"visibility_scope": "forensic_private"}])["medical_record_id"])

    def test_retains_unmatched_source_without_linking(self):
        row = self.prepare([])
        self.assertIsNone(row["medical_record_id"])
        self.assertEqual(row["full_name"], "Staff")
        self.assertEqual(row["source_user_id"], 2)

    def test_missing_citizen_requires_matching_id_demographics_and_timestamp(self):
        fields = {"patient_dob": "1995-11-11", "patient_gender": "Laki-laki", "created_at": "2026-01-01 10:00:00"}
        self.record.update(fields | {"patient_citizen_id": "-"})
        target = self.record | fields | {"visibility_scope": "standard", "patient_citizen_id": "P1"}
        self.assertEqual(self.prepare([target])["medical_record_id"], 1)
        self.assertIsNone(self.prepare([target | {"id": 8}])["medical_record_id"])
        self.assertIsNone(self.prepare([target | {"patient_dob": "1996-11-11"}])["medical_record_id"])
        self.assertIsNone(self.prepare([target | {"created_at": "2026-01-01 10:00:01"}])["medical_record_id"])
        self.record["patient_citizen_id"] = "P2"
        self.assertIsNone(self.prepare([target])["medical_record_id"])

    def test_rejects_orphans_and_duplicate_ids(self):
        with self.assertRaises(ValueError):
            archive.prepare([self.link], [], [self.user], [])
        with self.assertRaises(ValueError):
            archive.prepare([self.link, self.link], [self.record], [self.user], [])

    def test_verification_does_not_write_archive_and_checks_record_fingerprint(self):
        rows = [self.prepare([self.target])]
        verify = archive.archive_sql(rows)
        self.assertNotIn("INSERT INTO ems2_dump_assistant_archive", verify)
        self.assertNotIn("UPDATE ems2_dump_assistant_archive", verify)
        self.assertNotIn("LOCK TABLE", verify)
        self.assertIn("a.record_identity_hash IS DISTINCT FROM", verify)
        self.assertIn("r.record_code=i.record_code", verify)
        self.assertIn("INSERT INTO ems2_dump_assistant_archive", archive.archive_sql(rows, apply=True))


if __name__ == "__main__":
    unittest.main()

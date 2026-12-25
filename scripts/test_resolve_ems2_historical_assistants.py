import importlib.util
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
spec = importlib.util.spec_from_file_location("resolve", Path(__file__).with_name("resolve-ems2-historical-assistants.py"))
resolve = importlib.util.module_from_spec(spec)
spec.loader.exec_module(resolve)


class HistoricalAssistantResolutionTest(unittest.TestCase):
    def setUp(self):
        user = dict(id=2, full_name="Medic", citizen_id="OLD", unit_code="roxwood",
                    kode_nomor_induk_rs="N1", tanggal_masuk="2020-01-01",
                    tanggal_lahir_ic="1990-01-01", no_hp_ic="123")
        self.source = {"user_rh": [user], "medical_records": [
            dict(id=1, record_code="R1", patient_name="Patient", patient_citizen_id="P1", visibility_scope="standard")],
            "medical_record_assistants": [dict(medical_record_id=1, assistant_user_id=2)]}
        self.users = [{**user, "citizen_id": "NEW", "fingerprint": "user"}]
        self.records = [dict(id=10, record_code="R1", patient_name="Patient", patient_citizen_id="P1", fingerprint="record")]
        self.history = [dict(id=20, medical_record_id=10, full_name="Medic", citizen_id="OLD",
                             sort_order=1, resolved_user_id=None, fingerprint="history")]

    def test_corroborated_changed_citizen_preserves_snapshot(self):
        actions = resolve.plan(self.source, self.users, self.records, self.history)
        self.assertEqual(len(actions), 1)
        self.assertEqual(actions[0]["user_id"], 2)
        self.assertEqual(self.history[0]["citizen_id"], "OLD")
        self.history[0]["resolved_user_id"] = 2
        self.assertEqual(resolve.plan(self.source, self.users, self.records, self.history), [])

    def test_missing_evidence_and_patient_mismatch_are_rejected(self):
        self.users[0]["no_hp_ic"] = ""
        self.assertEqual(resolve.plan(self.source, self.users, self.records, self.history), [])
        self.users[0]["no_hp_ic"] = "123"
        self.records[0]["patient_citizen_id"] = "OTHER"
        self.assertEqual(resolve.plan(self.source, self.users, self.records, self.history), [])

    def test_ambiguous_record_and_private_scope_are_rejected(self):
        self.records.append({**self.records[0], "id": 11})
        self.assertEqual(resolve.plan(self.source, self.users, self.records, self.history), [])
        self.records.pop()
        self.source["medical_records"][0]["visibility_scope"] = "forensic_private"
        self.assertEqual(resolve.plan(self.source, self.users, self.records, self.history), [])


if __name__ == "__main__":
    unittest.main()

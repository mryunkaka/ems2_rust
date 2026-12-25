import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location(
    "reconcile", Path(__file__).with_name("reconcile-ems2-record-assistants.py")
)
reconcile = importlib.util.module_from_spec(spec)
spec.loader.exec_module(reconcile)


class AssistantReconciliationTests(unittest.TestCase):
    def setUp(self):
        self.source = [{
            "id": 10, "record_code": "MR-10", "patient": ["Patient", "P1"],
            "team": [{"role": "Asisten Operasi", "name": "Medic", "citizen_id": "C1"}],
        }]
        self.target = [{
            "id": 50, "source_provider": "medical_center", "remote_record_id": "external",
            "record_code": "MR-10", "patient_name": "Patient", "patient_citizen_id": "P1",
            "assistants": [], "unlinked": [],
        }]
        self.users = [{"id": 7, "full_name": "Medic", "citizen_id": "C1"}]

    def test_verified_link_and_repeat(self):
        counts, additions, unlinked, verified = reconcile.plan(self.source, self.target, self.users)
        self.assertEqual(counts["missing_verified_links"], 1)
        self.assertEqual(additions[0]["user_id"], 7)
        self.assertEqual(verified[0]["user_id"], 7)
        self.target[0]["assistants"] = [7]
        counts, additions, unlinked, verified = reconcile.plan(self.source, self.target, self.users)
        self.assertEqual(counts["linked_assistants"], 1)
        self.assertFalse(additions)
        self.assertEqual(verified[0]["record_id"], 50)

    def test_identity_mismatch_and_ambiguous_citizen(self):
        self.target[0]["patient_citizen_id"] = "P2"
        self.assertFalse(reconcile.plan(self.source, self.target, self.users)[1])
        self.target[0]["patient_citizen_id"] = "P1"
        self.users.append({"id": 8, "full_name": "Other", "citizen_id": "C1"})
        counts, additions, unlinked, verified = reconcile.plan(self.source, self.target, self.users)
        self.assertEqual(counts["unresolved_assistants"], 1)
        self.assertFalse(additions)
        self.assertFalse(verified)

    def test_missing_source_patient_id_requires_exact_source_and_clinical_evidence(self):
        self.source[0]["patient"] = ["Patient", None, "1990-01-01", "Male"]
        self.source[0]["created_at"] = "2026-01-01 10:00:00"
        self.target[0].update(source_provider="ems2", remote_record_id="10",
                              patient_dob="1990-01-01", patient_gender="Male",
                              created_at="2026-01-01 10:00:00")
        counts, additions, _, _ = reconcile.plan(self.source, self.target, self.users)
        self.assertEqual(counts["verified_records"], 1)
        self.assertEqual(additions[0]["citizen"], "P1")
        for field, value in (("remote_record_id", "11"), ("source_provider", "medical_center"),
                             ("patient_dob", None), ("patient_gender", "Other"),
                             ("created_at", "2026-01-02 10:00:00")):
            with self.subTest(field=field):
                changed = {**self.target[0], field: value}
                self.assertFalse(reconcile.patient_matches(self.source[0], changed))
        self.source[0]["patient"][1] = "P2"
        self.assertFalse(reconcile.patient_matches(self.source[0], self.target[0]))

    def test_unlinked_name_is_preserved(self):
        self.target[0]["unlinked"] = [{"name": "Medic", "citizen": None}]
        counts, additions, unlinked, verified = reconcile.plan(self.source, self.target, self.users)
        self.assertEqual(counts["existing_unlinked_assistants"], 1)
        self.assertFalse(additions)

    def test_verified_baseline_wins_over_same_code_medical_center(self):
        baseline = {**self.target[0], "id": 51, "source_provider": None, "baseline_source_id": 10}
        counts, additions, unlinked, verified = reconcile.plan(self.source, [self.target[0], baseline], self.users)
        self.assertEqual(counts["verified_records"], 1)
        self.assertEqual(additions[0]["record_id"], 51)
        self.assertFalse(verified)

    def test_linked_baseline_with_changed_identity_is_not_used(self):
        baseline = {**self.target[0], "id": 51, "source_provider": None, "baseline_source_id": 10,
                    "patient_citizen_id": "OTHER"}
        counts, additions, unlinked, verified = reconcile.plan(self.source, [self.target[0], baseline], self.users)
        self.assertEqual(counts["identity_mismatch"], 1)
        self.assertFalse(additions)

    def test_unknown_name_is_preserved_without_linking_an_account(self):
        self.source[0]["team"][0] = {
            "role": "Asisten Operasi", "name": "Remote Medic", "citizen_id": None,
        }
        counts, additions, unlinked, verified = reconcile.plan(self.source, self.target, self.users)
        self.assertEqual(counts["missing_source_names"], 1)
        self.assertFalse(additions)
        self.assertEqual(unlinked[0]["name"], "Remote Medic")

    def test_unique_name_without_citizen_is_not_an_account_identity(self):
        self.source[0]["team"][0]["citizen_id"] = None
        _, additions, unlinked, verified = reconcile.plan(self.source, self.target, self.users)
        self.assertFalse(additions)
        self.assertFalse(verified)
        self.assertEqual(unlinked[0]["name"], "Medic")

    def test_formatted_name_does_not_duplicate_linked_assistant(self):
        self.source[0]["team"][0] = {
            "role": "Asisten Operasi", "name": "dr. Medic", "citizen_id": None,
        }
        self.target[0]["linked_names"] = ["Medic, S. Ked"]
        counts, additions, unlinked, verified = reconcile.plan(self.source, self.target, self.users)
        self.assertFalse(additions)
        self.assertFalse(unlinked)


if __name__ == "__main__":
    unittest.main()

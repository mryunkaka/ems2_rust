import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location(
    "conflicts", Path(__file__).with_name("sync-ems2-snapshot-identity-conflicts.py")
)
conflicts = importlib.util.module_from_spec(spec)
spec.loader.exec_module(conflicts)


class SnapshotConflictTests(unittest.TestCase):
    def setUp(self):
        self.snapshot = {"source_id": 12, "record_code": "MR-QA", "identity_conflict": False,
                         "data_hash": "hash", "data": {"cells": ["date", "MR-QA", "QA", "job", "C1"]}}
        self.source = {"id": 12, "record_code": "MR-QA", "patient_name": "QA",
                       "patient_citizen_id": "C1", "scope": "standard", "unit": "roxwood"}

    def test_quarantines_changed_identity_and_restores_only_matching_source(self):
        changed = {**self.source, "patient_citizen_id": "C2"}
        result = conflicts.plan([self.snapshot], [changed], "roxwood")
        self.assertEqual((result[0]["quarantined"], result[0]["reason"]), (True, "identity_changed"))
        held = {**self.snapshot, "identity_conflict": True}
        self.assertEqual(conflicts.plan([held], [changed], "roxwood"), [])
        result = conflicts.plan([held], [self.source], "roxwood")
        self.assertEqual((result[0]["quarantined"], result[0]["reason"]), (False, "source_restored"))

    def test_missing_scope_unit_and_duplicate_sources(self):
        for source, reason in [([], "missing_source"), ([{**self.source, "scope": "forensic_private"}], "scope_changed"),
                               ([{**self.source, "unit": "alta"}], "unit_changed")]:
            self.assertEqual(conflicts.plan([self.snapshot], source, "roxwood")[0]["reason"], reason)
        with self.assertRaises(ValueError):
            conflicts.plan([self.snapshot], [self.source, self.source], "roxwood")

    def test_missing_citizen_markers_restore_only_matching_name(self):
        self.snapshot["data"]["cells"][4] = "-"
        held = {**self.snapshot, "identity_conflict": True}
        source = {**self.source, "patient_citizen_id": None}
        self.assertFalse(conflicts.plan([held], [source], "roxwood")[0]["quarantined"])
        changed = {**source, "patient_name": "Other"}
        self.assertEqual(conflicts.plan([held], [changed], "roxwood"), [])


if __name__ == "__main__":
    unittest.main()

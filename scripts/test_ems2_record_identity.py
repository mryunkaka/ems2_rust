import unittest

from ems2_record_identity import corrected_name, identity_status


class SnapshotIdentityTests(unittest.TestCase):
    def setUp(self):
        self.snapshot = {"record_code": "MR-QA", "data": {
            "cells": ["date", "MR-QA", "Old Name", "job", "QA1"],
            "info": [["Nama Pasien", "Old Name"], ["Citizen ID", "QA1"]],
            "attachments": [{"status": "copied"}]}}

    def test_name_correction_preserves_original_and_attachments(self):
        self.assertEqual(identity_status(self.snapshot, "MR-QA", ["New Name", "QA1"]), "name_corrected")
        updated = corrected_name(self.snapshot["data"], "New Name")
        self.assertEqual(updated["cells"][2], "New Name")
        self.assertEqual(updated["info"][0][1], "New Name")
        self.assertEqual(self.snapshot["data"]["cells"][2], "Old Name")
        self.assertEqual(updated["attachments"], self.snapshot["data"]["attachments"])

    def test_changed_citizen_or_code_never_matches(self):
        self.assertEqual(identity_status(self.snapshot, "MR-QA", ["Old Name", "QA2"]), "conflict")
        self.assertEqual(identity_status(self.snapshot, "OTHER", ["New Name", "QA1"]), "conflict")
        self.snapshot["data"]["cells"][4] = "-"
        self.assertEqual(identity_status(self.snapshot, "MR-QA", ["New Name", "-"]), "conflict")
        self.assertEqual(identity_status(self.snapshot, "MR-QA", ["Old Name", "-"]), "same")

    def test_missing_citizen_markers_match_only_with_same_named_record(self):
        self.snapshot["data"]["cells"][4] = "-"
        for missing in (None, "", " — "):
            self.assertEqual(identity_status(self.snapshot, "MR-QA", ["Old Name", missing]), "same")
            self.assertEqual(identity_status(self.snapshot, "MR-QA", ["Other Name", missing]), "conflict")
            self.assertEqual(identity_status(self.snapshot, "OTHER", ["Old Name", missing]), "conflict")
        self.assertEqual(identity_status(self.snapshot, "MR-QA", ["Old Name", "QA1"]), "conflict")


if __name__ == "__main__":
    unittest.main()

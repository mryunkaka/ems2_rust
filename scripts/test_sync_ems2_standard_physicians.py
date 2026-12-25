import importlib.util
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
spec = importlib.util.spec_from_file_location("physicians", Path(__file__).with_name("sync-ems2-standard-physicians.py"))
physicians = importlib.util.module_from_spec(spec)
spec.loader.exec_module(physicians)


class PhysicianSyncTest(unittest.TestCase):
    def setUp(self):
        self.old = {"record_code": "R1", "source_created_at": "2026-01-01",
                    "data": {"cells": ["", "R1", "Patient", "", "C1"],
                             "team": [{"role": "Dokter DPJP", "name": "Old"},
                                      {"role": "Asisten Operasi", "name": "Assistant"}],
                             "report_html": "unchanged"}}
        self.source = {"id": 1, "provider": "medical_center", "cells": ["", "R1"],
                       "patient": ["Patient", "C1"], "team": [{"role": "Dokter DPJP", "name": "New"}]}

    def test_only_verified_physician_is_updated(self):
        change = physicians.physician_change(self.source, self.old)
        self.assertEqual(change["data"]["team"][0]["name"], "New")
        self.assertEqual(change["data"]["team"][1]["name"], "Assistant")
        self.assertEqual(change["data"]["report_html"], "unchanged")
        self.assertEqual(self.old["data"]["team"][0]["name"], "Old")

    def test_rejects_conflicting_identity_or_ambiguous_doctors(self):
        self.source["patient"][1] = "OTHER"
        self.assertIsNone(physicians.physician_change(self.source, self.old))
        self.source["patient"][1] = "C1"
        self.source["team"] *= 2
        self.assertIsNone(physicians.physician_change(self.source, self.old))


if __name__ == "__main__":
    unittest.main()

import importlib.util
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
spec = importlib.util.spec_from_file_location("team_names", Path(__file__).with_name("sync-ems2-standard-team-names.py"))
team_names = importlib.util.module_from_spec(spec)
spec.loader.exec_module(team_names)


class TeamNamesTest(unittest.TestCase):
    def setUp(self):
        self.old = {"record_code": "R1", "source_created_at": "2026-01-01",
                    "data": {"cells": ["", "R1", "Patient", "", "C1"], "team": [], "report_html": "untouched"}}
        self.source = {"id": 1, "provider": "medical_center", "cells": ["", "R1"],
                       "patient": ["Patient", "C1"], "team": [
                           {"role": "Asisten Operasi", "citizen_id": "STAFF1", "name": "Source Name"}]}
        self.local = [{"role": "Asisten Operasi", "citizen_id": "staff1"}]

    def test_only_verified_names_are_added_without_changing_snapshot(self):
        change = team_names.team_name_change(self.source, self.old, self.local)
        self.assertEqual(change["data"]["verified_team_names"][0]["name"], "Source Name")
        self.assertEqual(change["data"]["report_html"], "untouched")
        self.assertNotIn("verified_team_names", self.old["data"])
        self.old["data"] = change["data"]
        self.assertIsNone(team_names.team_name_change(self.source, self.old, self.local))

    def test_rejects_conflicting_record_and_ambiguous_staff(self):
        self.source["patient"][1] = "OTHER"
        self.assertIsNone(team_names.team_name_change(self.source, self.old, self.local))
        self.source["patient"][1] = "C1"
        self.assertIsNone(team_names.team_name_change(self.source, self.old, self.local * 2))
        self.source["team"] *= 2
        self.assertIsNone(team_names.team_name_change(self.source, self.old, self.local))


if __name__ == "__main__":
    unittest.main()

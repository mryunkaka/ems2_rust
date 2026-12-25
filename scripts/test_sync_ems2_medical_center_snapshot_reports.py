import importlib.util
import os
from pathlib import Path
import subprocess
import unittest

spec = importlib.util.spec_from_file_location(
    "reports", Path(__file__).with_name("sync-ems2-medical-center-snapshot-reports.py")
)
reports = importlib.util.module_from_spec(spec)
spec.loader.exec_module(reports)


class MedicalCenterSnapshotReportTests(unittest.TestCase):
    def setUp(self):
        self.source = {"id": 12, "provider": "medical_center", "record_code": "MR-QA",
                       "patient": ["Patient QA", "QA1"], "fields": {
                           "medical_result_html": "<p>Report QA</p>", "remote_anamnesis": "QA"}}
        self.snapshot = {"source_id": 12, "record_code": "MR-QA", "data": {
            "cells": ["date", "MR-QA", "Patient QA", "job", "QA1"],
            "blocks": [["Anamnesis", "QA"]], "attachments": [{"status": "copied"}], "report_html": ""}}

    def test_updates_report_and_preserves_other_snapshot_data(self):
        changes, counts = reports.plan([self.source], [self.snapshot], "roxwood")
        self.assertEqual(counts["update"], 1)
        updated = changes[0]["new"]
        self.assertEqual(updated["report_html"], "<p>Report QA</p>")
        self.assertEqual(updated["clinical_fields"]["remote_anamnesis"], "QA")
        self.assertEqual(updated["attachments"], self.snapshot["data"]["attachments"])
        self.assertEqual(updated["blocks"], self.snapshot["data"]["blocks"])
        self.assertEqual(reports.plan([self.source], [{**self.snapshot, "data": updated}], "roxwood")[1]["unchanged"], 1)

    def test_skips_changed_identity_empty_report_and_other_providers(self):
        for fields, reason in [({"patient": ["Patient QA", "QA2"]}, "identity_mismatch"),
                               ({"record_code": "OTHER"}, "identity_mismatch"),
                               ({"fields": {}}, "empty_source_report")]:
            changes, counts = reports.plan([{**self.source, **fields}], [self.snapshot], "roxwood")
            self.assertFalse(changes)
            self.assertEqual(counts[reason], 1)
        self.assertFalse(reports.plan([{**self.source, "provider": None}], [self.snapshot], "roxwood")[0])

    def test_name_correction_requires_same_citizen_and_code(self):
        changes, counts = reports.plan([{**self.source, "patient": ["Corrected QA", "QA1"]}],
                                       [self.snapshot], "roxwood")
        self.assertEqual(counts["name_corrected"], 1)
        self.assertEqual(changes[0]["new"]["cells"][2], "Corrected QA")

    def test_structured_fields_are_saved_without_a_source_html_report(self):
        source = {**self.source, "fields": {"remote_diagnosis": "Diagnosis QA"}}
        changes, counts = reports.plan([source], [self.snapshot], "roxwood")
        self.assertEqual(counts["update"], 1)
        self.assertEqual(changes[0]["new"]["clinical_fields"], {"remote_diagnosis": "Diagnosis QA"})
        self.assertEqual(changes[0]["new"]["report_html"], "")

    def test_duplicate_ids_fail_closed(self):
        with self.assertRaises(ValueError):
            reports.plan([self.source, self.source], [self.snapshot], "roxwood")

    @unittest.skipUnless(os.environ.get("EMS2_SNAPSHOT_QA_CONTAINER", "").startswith("ems2-snapshot-qa-"),
                         "Isolated PostgreSQL required")
    def test_postgres_checks_old_snapshot_and_unit(self):
        container = os.environ["EMS2_SNAPSHOT_QA_CONTAINER"]

        def query(sql):
            return subprocess.check_output(["docker", "exec", "-i", container, "psql", "-U", "qa",
                "-d", "qa", "-v", "ON_ERROR_STOP=1", "-Atq"], input=sql, text=True)

        query("""CREATE TABLE medical_record_source_snapshots(unit_code text,source_id integer,
          record_code text,data jsonb,captured_at timestamptz,PRIMARY KEY(unit_code,source_id));
          INSERT INTO medical_record_source_snapshots VALUES
          ('roxwood',12,'MR-QA','{"cells":["date","MR-QA","Patient QA","job","QA1"],"report_html":""}',now()),
          ('alta',12,'MR-QA','{}',now());""")
        changes, _ = reports.plan([self.source], [self.snapshot], "roxwood")
        self.assertIn("updated=0", reports.apply_changes(query, changes, "roxwood"))
        changes[0]["old"] = self.snapshot["data"] | {"attachments": []}
        self.assertIn("updated=0", reports.apply_changes(query, changes, "roxwood"))
        changes[0]["old"] = {"cells": ["date", "MR-QA", "Patient QA", "job", "QA1"], "report_html": ""}
        self.assertIn("updated=1", reports.apply_changes(query, changes, "roxwood"))
        self.assertEqual(query("SELECT data FROM medical_record_source_snapshots WHERE unit_code='alta'").strip(), "{}")
        self.assertIn("updated=0", reports.apply_changes(query, changes, "roxwood"))


if __name__ == "__main__":
    unittest.main()

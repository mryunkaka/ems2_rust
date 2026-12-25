import importlib.util
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location(
    "snapshots", Path(__file__).with_name("sync-ems2-standard-record-snapshots.py")
)
snapshots = importlib.util.module_from_spec(spec)
spec.loader.exec_module(snapshots)


class SnapshotDateTests(unittest.TestCase):
    def test_medical_center_records_are_initialized_without_overwriting_existing_snapshots(self):
        record = {"provider": "medical_center"}
        self.assertTrue(snapshots.needs_initial_snapshot(record, None))
        self.assertFalse(snapshots.needs_initial_snapshot(record, {"data": {"report_html": "saved"}}))
        self.assertTrue(snapshots.needs_initial_snapshot({"provider": None}, {"data": {}}))

    def test_new_medical_center_record_builds_complete_snapshot(self):
        record = {
            "id": 12, "provider": "medical_center", "record_code": "MR-QA",
            "created_at": "2026-01-02 12:00:00",
            "cells": ["02/01/2026 12:00", "MR-QA", "Patient QA", "-", "QA1", "-", "Doctor", "-", "Recorder", "Minor"],
            "patient": ["Patient QA", "QA1", None, None, None, None, None],
            "documents": {"ktp": None, "images": []}, "team": [],
            "fields": {"medical_result_html": "<p>Report QA</p>", "remote_anamnesis": "QA"},
        }

        def output(command, **kwargs):
            return json.dumps([record]) if command[0] == "php" else "[]"

        with tempfile.TemporaryDirectory() as directory, \
                patch.dict(os.environ, {"EMS2_SOURCE_ROOT": directory}), \
                patch.object(snapshots.subprocess, "check_output", side_effect=output), \
                patch.object(snapshots, "apply_changes", return_value="inserted 1") as apply:
            args = type("Options", (), {"container": "qa", "storage_root": directory, "apply": True})()
            snapshots.sync_unit(args, "roxwood")
        change = apply.call_args.args[2][0]
        self.assertIsNone(change["old"])
        self.assertEqual(change["data"]["report_html"], "<p>Report QA</p>")
        self.assertEqual(change["data"]["clinical_fields"]["remote_anamnesis"], "QA")
        self.assertEqual(change["data"]["cells"][1], "MR-QA")
        self.assertEqual(change["data"]["source_provider"], "medical_center")

    def test_timestamp_formats_and_changes(self):
        old = {"data": {"value": "same"}, "source_created_at": "2026-01-02 03:04:05"}
        self.assertFalse(snapshots.snapshot_changed(old, old["data"], "2026-01-02T03:04:05"))
        self.assertTrue(snapshots.snapshot_changed(old, old["data"], "2026-01-02T03:04:06"))
        self.assertTrue(snapshots.snapshot_changed(old, {}, "2026-01-02T03:04:05"))
        self.assertTrue(snapshots.snapshot_changed(None, {}, "2026-01-02T03:04:05"))

    def test_removed_records_and_bulk_guard(self):
        existing = {1: {"source_id": 1}, 2: {"source_id": 2}}
        source = [{"id": 1, "provider": "medical_center"}]
        self.assertEqual(snapshots.removed_snapshots(existing, source), [existing[2]])
        with self.assertRaises(SystemExit):
            snapshots.removed_snapshots(existing, [])

    @unittest.skipUnless(os.environ.get("EMS2_SNAPSHOT_QA_CONTAINER"), "Isolated PostgreSQL required")
    def test_postgres_date_update_and_concurrent_change_guard(self):
        container = os.environ["EMS2_SNAPSHOT_QA_CONTAINER"]
        if not container.startswith("ems2-snapshot-qa-"):
            self.fail("Expected disposable QA container")

        def query(sql):
            return subprocess.check_output(
                ["docker", "exec", "-i", container, "psql", "-U", "qa", "-d", "qa",
                 "-v", "ON_ERROR_STOP=1", "-Atq"], input=sql, text=True)

        query("""CREATE TABLE medical_record_source_snapshots (
            unit_code text,source_id integer,record_code text,source_created_at timestamp,
            data jsonb,captured_at timestamptz DEFAULT now(), PRIMARY KEY(unit_code,source_id));
            INSERT INTO medical_record_source_snapshots VALUES
            ('roxwood',1,'QA','2026-01-01 12:00:00','{}',now());""")
        change = {"id": 1, "code": "QA", "created": "2026-01-02T12:00:00",
                  "old_created": "2026-01-01 12:00:00", "old": {}, "data": {}}
        snapshots.apply_changes(query, "roxwood", [change])
        self.assertEqual(query("SELECT source_created_at::text FROM medical_record_source_snapshots").strip(),
                         "2026-01-02 12:00:00")
        change.update(created="2026-01-03T12:00:00", data={"changed": True})
        snapshots.apply_changes(query, "roxwood", [change])
        self.assertEqual(json.loads(query("SELECT data FROM medical_record_source_snapshots")), {})
        self.assertEqual(query("SELECT source_created_at::text FROM medical_record_source_snapshots").strip(),
                         "2026-01-02 12:00:00")
        removed = [{"source_id": 1, "record_code": "QA", "source_created_at": "2026-01-01 12:00:00", "data": {}}]
        snapshots.apply_changes(query, "roxwood", [], removed)
        self.assertEqual(query("SELECT count(*) FROM medical_record_source_snapshots").strip(), "1")
        removed[0]["source_created_at"] = "2026-01-02 12:00:00"
        snapshots.apply_changes(query, "alta", [], removed)
        self.assertEqual(query("SELECT count(*) FROM medical_record_source_snapshots").strip(), "1")
        snapshots.apply_changes(query, "roxwood", [], removed)
        self.assertEqual(query("SELECT count(*) FROM medical_record_source_snapshots").strip(), "0")


if __name__ == "__main__":
    unittest.main()

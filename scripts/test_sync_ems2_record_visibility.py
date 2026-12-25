import importlib.util
import os
from pathlib import Path
import subprocess
import unittest

spec = importlib.util.spec_from_file_location(
    "visibility", Path(__file__).with_name("sync-ems2-record-visibility.py")
)
visibility = importlib.util.module_from_spec(spec)
spec.loader.exec_module(visibility)


class VisibilityTests(unittest.TestCase):
    def setUp(self):
        self.local = {"id": 7, "remote_record_id": "12", "source_hospital": "roxwood",
                      "record_code": "MR-QA", "visibility_scope": "standard"}
        self.source = {"id": 12, "unit": "roxwood", "record_code": "MR-QA", "scope": "standard"}

    def test_quarantines_changed_or_missing_source_and_restores_verified_source(self):
        self.assertEqual(visibility.plan([self.local], [self.source]), [])
        for source, reason in [([], "missing_source"),
                               ([{**self.source, "scope": "forensic_private"}], "scope_changed"),
                               ([{**self.source, "unit": "alta"}], "unit_changed"),
                               ([{**self.source, "record_code": "OTHER"}], "code_changed")]:
            change = visibility.plan([self.local], source)[0]
            self.assertEqual((change["new_scope"], change["reason"]), ("source_archived", reason))
        archived = {**self.local, "visibility_scope": "source_archived"}
        restored = visibility.plan([archived], [self.source])[0]
        self.assertEqual((restored["new_scope"], restored["reason"]), ("standard", "source_restored"))
        self.assertEqual(visibility.plan([archived], []), [])

    def test_duplicate_source_ids_are_rejected(self):
        with self.assertRaises(ValueError):
            visibility.plan([self.local], [self.source, self.source])

    def test_linked_baseline_requires_matching_patient_for_restoration(self):
        linked = {**self.local, "baseline_link": True, "local_unit": "roxwood",
                  "patient_name": "QA", "patient_citizen_id": "QA1"}
        source = {**self.source, "patient_name": "Other", "patient_citizen_id": "QA1"}
        change = visibility.plan([linked], [source])[0]
        self.assertEqual((change["new_scope"], change["reason"]), ("source_archived", "patient_changed"))
        archived = {**linked, "visibility_scope": "source_archived"}
        self.assertEqual(visibility.plan([archived], [source]), [])
        restored = visibility.plan([archived], [{**source, "patient_name": "QA"}])[0]
        self.assertEqual(restored["new_scope"], "standard")
        moved = visibility.plan([{**linked, "local_unit": "alta"}], [{**source, "patient_name": "QA"}])[0]
        self.assertEqual(moved["reason"], "local_unit_changed")

    def test_imported_record_with_changed_citizen_is_archived(self):
        local = {**self.local, "patient_name": "QA", "patient_citizen_id": "OLD"}
        source = {**self.source, "patient_name": "QA", "patient_citizen_id": "NEW"}
        change = visibility.plan([local], [source])[0]
        self.assertEqual((change["new_scope"], change["reason"]), ("source_archived", "patient_changed"))
        archived = {**local, "visibility_scope": "source_archived"}
        self.assertEqual(visibility.plan([archived], [source]), [])

    def test_missing_citizen_markers_restore_only_matching_patient(self):
        archived = {**self.local, "visibility_scope": "source_archived",
                    "patient_name": "QA", "patient_citizen_id": "-"}
        source = {**self.source, "patient_name": "QA", "patient_citizen_id": None}
        self.assertEqual(visibility.plan([archived], [source])[0]["new_scope"], "standard")
        self.assertEqual(visibility.plan([archived], [{**source, "patient_name": "Other"}]), [])
        self.assertEqual(visibility.plan([archived], [{**source, "patient_citizen_id": "C1"}]), [])

    @unittest.skipUnless(os.environ.get("EMS2_SNAPSHOT_QA_CONTAINER", "").startswith("ems2-snapshot-qa-"),
                         "Isolated PostgreSQL required")
    def test_postgres_archives_restores_and_audits_without_overwriting_changes(self):
        container = os.environ["EMS2_SNAPSHOT_QA_CONTAINER"]

        def query(sql):
            return subprocess.check_output(["docker", "exec", "-i", container, "psql", "-U", "qa",
                "-d", "qa", "-v", "ON_ERROR_STOP=1", "-Atq"], input=sql, text=True)

        query("""CREATE TABLE medical_records(id integer PRIMARY KEY,remote_record_id text,
          source_hospital text,record_code text,visibility_scope text,source_provider text,
          patient_name text,patient_citizen_id text);
          CREATE TABLE ems2_record_baseline_links(medical_record_id bigint,unit_code text,source_id bigint);
          CREATE TABLE ems2_record_visibility_audits(id serial PRIMARY KEY,medical_record_id integer,
          source_id text,unit_code text,previous_scope text,new_scope text,reason text);
          INSERT INTO medical_records VALUES (7,'12','roxwood','MR-QA','standard','ems2',NULL,NULL);""")
        changes = visibility.plan([self.local], [])
        visibility.apply_changes(query, changes)
        self.assertEqual(query("SELECT visibility_scope FROM medical_records").strip(), "source_archived")
        visibility.apply_changes(query, changes)
        self.assertEqual(query("SELECT count(*) FROM ems2_record_visibility_audits").strip(), "1")
        restored = visibility.plan([{**self.local, "visibility_scope": "source_archived"}], [self.source])
        visibility.apply_changes(query, restored)
        self.assertEqual(query("SELECT visibility_scope FROM medical_records").strip(), "standard")
        self.assertEqual(query("SELECT count(*) FROM ems2_record_visibility_audits").strip(), "2")
        query("""INSERT INTO medical_records VALUES (8,NULL,NULL,'MR-B','standard',NULL,'QA','QA1');
          INSERT INTO ems2_record_baseline_links VALUES (8,'roxwood',13);""")
        linked = {"id": 8, "remote_record_id": "13", "source_hospital": "roxwood",
                  "record_code": "MR-B", "visibility_scope": "standard", "baseline_link": True,
                  "patient_name": "QA", "patient_citizen_id": "QA1", "local_unit": "roxwood"}
        visibility.apply_changes(query, visibility.plan([linked], []))
        self.assertEqual(query("SELECT visibility_scope FROM medical_records WHERE id=8").strip(), "source_archived")
        query("UPDATE medical_records SET patient_name='Changed' WHERE id=8")
        visibility.apply_changes(query, visibility.plan([{**linked, "visibility_scope": "source_archived"}],
            [{"id": 13, "unit": "roxwood", "record_code": "MR-B", "scope": "standard",
              "patient_name": "QA", "patient_citizen_id": "QA1"}]))
        self.assertEqual(query("SELECT visibility_scope FROM medical_records WHERE id=8").strip(), "source_archived")


if __name__ == "__main__":
    unittest.main()

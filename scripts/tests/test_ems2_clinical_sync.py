import importlib.util
import os
import pathlib
import subprocess
import sys
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
spec = importlib.util.spec_from_file_location(
    "clinical_sync", ROOT / "scripts/sync-ems2-imported-clinical-fields.py"
)
sync = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sync)


class ClinicalSyncTests(unittest.TestCase):
    def test_initialization_preserves_local_values(self):
        patch, divergent = sync.plan({"remote_diagnosis": "local"}, {"remote_diagnosis": "source"}, None)
        self.assertEqual(patch, {})
        self.assertEqual(divergent, ["remote_diagnosis"])

    def test_only_unchanged_local_fields_follow_source(self):
        previous = {"remote_diagnosis": "old", "remote_anamnesis": "old", "remote_pulse": None}
        local = {"remote_diagnosis": "old", "remote_anamnesis": "edited", "remote_pulse": None}
        source = {"remote_diagnosis": "new", "remote_anamnesis": "new", "remote_pulse": "80"}
        self.assertEqual(sync.plan(local, source, previous),
                         ({"remote_diagnosis": "new", "remote_pulse": "80"}, ["remote_anamnesis"]))

    def test_field_limit_and_unknown_fields(self):
        self.assertEqual(sync.plan({"remote_gcs": "1"}, {"remote_gcs": "a" * 101}, {"remote_gcs": "1"}),
                         ({}, ["remote_gcs"]))
        with self.assertRaises(ValueError):
            sync.plan({}, {"patient_name": "other"}, {})

    def test_missing_source_does_not_clear_local(self):
        self.assertEqual(sync.source_fields({"clinical_fields": {"remote_diagnosis": "x"}}),
                         {"remote_diagnosis": "x"})
        self.assertEqual(sync.source_fields({"report_html": None, "clinical_fields": {}}), {})
        self.assertEqual(sync.source_fields({"report_html": "<p>x</p>"}), {"medical_result_html": "<p>x</p>"})

    def test_generated_report_tracks_source_sections_without_replacing_local_edits(self):
        data = {"report_html": "<article>other format</article>", "info": [["", ""]] * 7,
                "blocks": [["Diagnosis", "A & B"]]}
        generated = "<h2>Diagnosis</h2><p>A &amp; B</p>"
        source, mode = sync.prepared_source(data, {"medical_result_html": generated}, None)
        self.assertEqual((source["medical_result_html"], mode["__report_format"]), (generated, "structured"))
        previous = {**source, **mode}
        data["blocks"] = [["Diagnosis", "new"]]
        source, mode = sync.prepared_source(data, {"medical_result_html": generated}, previous)
        self.assertEqual(sync.plan({"medical_result_html": generated}, source, previous)[0],
                         {"medical_result_html": "<h2>Diagnosis</h2><p>new</p>"})
        self.assertEqual(sync.plan({"medical_result_html": "local edit"}, source, previous)[0], {})
        data["report_html"] = "<article>updated source</article>"
        source, mode = sync.prepared_source(data, {"medical_result_html": generated}, previous)
        self.assertIsNone(mode)
        self.assertEqual(sync.plan({"medical_result_html": generated}, source, previous)[0],
                         {"medical_result_html": "<article>updated source</article>"})

    def test_empty_placeholders_do_not_erase_clinical_values(self):
        self.assertEqual(sync.plan({"remote_pulse": None}, {"remote_pulse": "-"}, None), ({}, []))
        self.assertEqual(sync.plan({"remote_pulse": "80"}, {"remote_pulse": "-"}, {"remote_pulse": "80"}),
                         ({}, ["remote_pulse"]))
        self.assertEqual(sync.plan({"remote_pulse": None}, {"remote_pulse": "80"}, {"remote_pulse": "-"}),
                         ({"remote_pulse": "80"}, []))

    @unittest.skipUnless(os.environ.get("EMS2_CLINICAL_QA_CONTAINER", "").startswith("ems2-clinical-qa-"),
                         "Isolated PostgreSQL required")
    def test_postgres_sync_preserves_edits_and_identity(self):
        container = os.environ["EMS2_CLINICAL_QA_CONTAINER"]

        def query(sql):
            return subprocess.check_output(
                ["docker", "exec", "-i", container, "psql", "-v", "ON_ERROR_STOP=1",
                 "-U", "qa", "-d", "qa", "-Atq"], input=sql, text=True).strip()

        columns = ",".join(f"{field} text" for field in sync.FIELDS)
        query(f"""CREATE TABLE medical_records(id integer PRIMARY KEY,source_provider text,source_hospital text,
          remote_record_id text,record_code text,patient_name text,patient_citizen_id text,visibility_scope text,
          medical_result_html text NOT NULL,updated_at timestamptz,{columns});
          CREATE TABLE medical_record_source_snapshots(unit_code text,source_id integer,record_code text,
          identity_conflict boolean,data jsonb);""")
        migration = (ROOT / "database/migrations/2026_12_20_000009_create_ems2_clinical_sync_baselines.rs").read_text()
        import re
        for statement in re.findall(r'tx.query\(r#"(.*?)"#\)', migration, re.S):
            query(statement)
        query("""INSERT INTO medical_records(id,source_provider,source_hospital,remote_record_id,record_code,
          patient_name,patient_citizen_id,visibility_scope,medical_result_html,remote_diagnosis)
          VALUES (1,'ems2','roxwood','1','R1','Test','CID','standard','old','old');
          INSERT INTO medical_record_source_snapshots VALUES
          ('roxwood',1,'R1',false,'{"cells":["","","Test","","CID"],"report_html":"old",
          "clinical_fields":{"remote_diagnosis":"old"}}');""")

        def run_sync():
            return subprocess.check_output(
                [sys.executable, str(ROOT / "scripts/sync-ems2-imported-clinical-fields.py"),
                 "--container", container, "--apply"], text=True)

        self.assertIn("updated=0", run_sync())
        query("""UPDATE medical_records SET remote_diagnosis='local edit';
          UPDATE medical_record_source_snapshots SET data=jsonb_set(jsonb_set(data,'{report_html}','"new"'),
          '{clinical_fields,remote_diagnosis}','"source edit"');""")
        self.assertIn("updated=1", run_sync())
        self.assertEqual(query("SELECT medical_result_html||'|'||remote_diagnosis FROM medical_records"),
                         "new|local edit")
        self.assertIn("'unchanged': 1", run_sync())
        query("UPDATE medical_record_source_snapshots SET identity_conflict=true;")
        run_sync()
        self.assertEqual(query("SELECT count(*) FROM ems2_clinical_sync_audits"), "2")
        query("""INSERT INTO medical_records(id,source_provider,source_hospital,remote_record_id,record_code,
          patient_name,patient_citizen_id,visibility_scope,medical_result_html)
          VALUES (2,'ems2','roxwood','2','R2','Second QA','-','standard','original');
          INSERT INTO medical_record_source_snapshots VALUES
          ('roxwood',2,'R2',false,'{"cells":["","R2","Second QA","",null],"report_html":"original"}');""")
        self.assertIn("updated=0", run_sync())
        self.assertEqual(query("SELECT count(*) FROM ems2_clinical_sync_baselines WHERE medical_record_id=2"), "1")
        query("""UPDATE medical_record_source_snapshots
          SET data=jsonb_set(data,'{report_html}','"updated"') WHERE source_id=2;""")
        self.assertIn("updated=1", run_sync())
        self.assertEqual(query("SELECT medical_result_html FROM medical_records WHERE id=2"), "updated")
        query("""UPDATE medical_record_source_snapshots
          SET data=jsonb_set(data,'{cells,4}','"OTHER"') WHERE source_id=2;""")
        self.assertEqual(run_sync().strip(), "{}")
        self.assertEqual(query("SELECT medical_result_html FROM medical_records WHERE id=2"), "updated")


if __name__ == "__main__":
    unittest.main()

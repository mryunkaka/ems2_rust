import importlib.util
import os
from pathlib import Path
import subprocess
import unittest

spec = importlib.util.spec_from_file_location(
    "clinical_sync", Path(__file__).with_name("sync-ems2-imported-clinical-fields.py")
)
clinical = importlib.util.module_from_spec(spec)
spec.loader.exec_module(clinical)


class ClinicalSyncTests(unittest.TestCase):
    def test_initial_differences_preserve_local_clinical_values(self):
        patch, divergent = clinical.plan({"medical_result_html": "Local"}, {"medical_result_html": "Source"}, None)
        self.assertEqual(patch, {})
        self.assertEqual(divergent, ["medical_result_html"])

    @unittest.skipUnless(os.environ.get("EMS2_CLINICAL_QA_CONTAINER", "").startswith("ems2-clinical-qa-"),
                         "Isolated PostgreSQL required")
    def test_patient_matching_in_postgres(self):
        container = os.environ["EMS2_CLINICAL_QA_CONTAINER"]
        sql = f"""WITH cases(patient_name,patient_citizen_id,source_name,source_citizen,expected) AS (VALUES
          ('QA','-','QA',NULL,true), ('QA',NULL,'QA','—',true), ('QA','A1','QA','A1',true),
          ('QA','A1','QA','A2',false), ('QA','-','Other',NULL,false), ('-','-','-',NULL,false)
        ) SELECT count(*) FROM cases r CROSS JOIN LATERAL
          (SELECT jsonb_build_object('cells',jsonb_build_array('','','' || r.source_name,'',r.source_citizen)) AS data) s
          WHERE coalesce(({clinical.PATIENT_MATCH_SQL}),false) IS DISTINCT FROM expected;"""
        result = subprocess.check_output(
            ["docker", "exec", "-i", container, "psql", "-U", "qa", "-d", "qa", "-v", "ON_ERROR_STOP=1", "-Atq"],
            input=sql, text=True,
        )
        self.assertEqual(result.strip(), "0")


if __name__ == "__main__":
    unittest.main()

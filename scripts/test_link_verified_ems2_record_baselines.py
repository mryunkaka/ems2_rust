import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location(
    "links", Path(__file__).with_name("link-verified-ems2-record-baselines.py")
)
links = importlib.util.module_from_spec(spec)
spec.loader.exec_module(links)


class VerifiedLinkTests(unittest.TestCase):
    def setUp(self):
        self.local = {"local_id": 1, "unit_code": "roxwood", "source_id": 12, "record_code": "MR-QA",
                      "patient_name": "QA", "patient_citizen_id": "QA1", "local_report": "<p>Report</p>",
                      "snapshot_report": "Report", "local_hash": "a", "snapshot_hash": "b"}
        self.remote = {"id": 12, "unit": "roxwood", "record_code": "MR-QA", "scope": "standard",
                       "source_provider": None, "patient_name": "QA", "patient_citizen_id": "QA1",
                       "report_html": "<div>Report</div>"}

    def test_only_links_matching_live_and_snapshot_reports(self):
        self.assertEqual(len(links.verified_links([self.local], [self.remote])), 1)
        for fields in ({"report_html": "Changed"}, {"report_html": ""}, {"scope": "forensic_private"},
                       {"source_provider": "medical_center"}, {"patient_citizen_id": "OTHER"},
                       {"unit": "alta"}, {"record_code": "OTHER"}):
            self.assertEqual(links.verified_links([self.local], [{**self.remote, **fields}]), [])

    def test_ambiguous_matches_are_skipped(self):
        self.assertEqual(links.verified_links([self.local, self.local], [self.remote]), [])
        with self.assertRaises(ValueError):
            links.verified_links([self.local], [self.remote, self.remote])

    def test_missing_citizen_requires_matching_name_code_unit_and_report(self):
        local = {**self.local, "patient_citizen_id": "-"}
        remote = {**self.remote, "patient_citizen_id": None}
        self.assertEqual(len(links.verified_links([local], [remote])), 1)
        for changes in ({"patient_name": "Other"}, {"record_code": "Other"},
                        {"unit": "alta"}, {"report_html": "Changed"}, {"patient_citizen_id": "QA1"}):
            self.assertEqual(links.verified_links([local], [{**remote, **changes}]), [])
        self.assertEqual(links.verified_links([{**local, "patient_name": "-"}],
                                             [{**remote, "patient_name": "-"}]), [])



if __name__ == "__main__":
    unittest.main()

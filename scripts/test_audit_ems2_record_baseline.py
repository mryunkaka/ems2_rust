import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location(
    "baseline", Path(__file__).with_name("audit-ems2-record-baseline.py")
)
baseline = importlib.util.module_from_spec(spec)
spec.loader.exec_module(baseline)


class BaselineAuditTests(unittest.TestCase):
    def setUp(self):
        self.local = {"unit_code": "roxwood", "source_id": 12, "record_code": "MR-QA",
                      "patient_name": "Test Patient", "patient_citizen_id": "QA123"}
        self.remote = {"id": 12, "unit": "roxwood", "record_code": "MR-QA", "scope": "standard",
                       "patient_name": "Test Patient", "patient_citizen_id": "QA123"}
        self.match = {"unit_code": "roxwood", "source_id": 12, "source_provider": None,
                      "visibility_scope": "standard", "source_report": "<p>Example report</p>",
                      "local_report": "<div>Example report</div>"}

    def test_classifies_without_assuming_unmarked_records_are_imported(self):
        self.assertEqual(baseline.classify([self.local], [self.match], [self.remote]),
                         {"local_unmarked_standard_same_text": 1})
        self.assertEqual(baseline.classify([self.local], [self.match, self.match], [self.remote]),
                         {"ambiguous_local_match": 1})

    def test_source_changes_are_reported_before_local_matches(self):
        for fields, category in [({"scope": "forensic_private"}, "source_scope_changed"),
                                 ({"unit": "alta"}, "source_identity_changed"),
                                 ({"patient_citizen_id": "OTHER"}, "source_patient_changed")]:
            result = baseline.classify([self.local], [self.match], [{**self.remote, **fields}])
            self.assertEqual(result, {category: 1})
        self.assertEqual(baseline.classify([self.local], [], []), {"source_missing": 1})

    def test_duplicate_source_ids_fail_closed(self):
        with self.assertRaises(ValueError):
            baseline.classify([self.local], [], [self.remote, self.remote])

    def test_missing_citizen_markers_do_not_report_a_patient_change(self):
        local = {**self.local, "patient_citizen_id": "-"}
        remote = {**self.remote, "patient_citizen_id": None}
        self.assertEqual(baseline.classify([local], [self.match], [remote]),
                         {"local_unmarked_standard_same_text": 1})
        self.assertEqual(baseline.classify([local], [], [{**remote, "patient_name": "Other"}]),
                         {"source_patient_changed": 1})

    def test_structured_report_is_compared_as_generated_html(self):
        structure = {"info": [["field", "value"]] * 7, "blocks": [["Result", "Finding"]]}
        match = {**self.match, "snapshot_structure": structure,
                 "local_report": baseline.generated_report(structure)}
        self.assertEqual(baseline.classify([self.local], [match], [self.remote]),
                         {"local_unmarked_standard_structured_same": 1})

    def test_report_comparison_distinguishes_missing_and_changed_content(self):
        self.assertEqual(baseline.compare_report("<p>Alpha &amp; beta</p>", "Alpha &amp; beta"), "same_text")
        self.assertEqual(baseline.compare_report("Alpha", "Beta"), "different_text")
        self.assertEqual(baseline.compare_report("<p></p>", "Alpha"), "source_empty")
        self.assertEqual(baseline.compare_report("Alpha", ""), "local_empty")
        self.assertEqual(baseline.compare_report("", ""), "both_empty")


if __name__ == "__main__":
    unittest.main()

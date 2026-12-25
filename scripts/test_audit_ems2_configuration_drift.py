import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location(
    "configuration_drift", Path(__file__).with_name("audit-ems2-configuration-drift.py"))
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)


class ConfigurationDriftTests(unittest.TestCase):
    def test_numeric_and_jakarta_timestamps_compare_equally(self):
        source = [{"id": 1, "price": "800.00", "start": "2026-09-08 22:00:00"}]
        local = [{"id": 1, "price": 800.0, "start": "2026-09-08T15:00:00+00:00"}]
        types = {"price": "numeric", "start": "timestamp with time zone"}
        self.assertEqual(audit.compare(source, local, types)["different_fields"], {})

    def test_reports_changed_fields_and_newer_side_without_values(self):
        source = [{"id": 1, "open": 0, "updated_at": "2026-09-01 12:00:00"}]
        local = [{"id": 1, "open": 1, "updated_at": "2026-09-02 12:00:00"}, {"id": 2}]
        types = {"open": "integer", "updated_at": "timestamp without time zone"}
        result = audit.compare(source, local, types)
        self.assertEqual(result["different_fields"], {"open": 1})
        self.assertEqual(result["changed_rows_by_latest_timestamp"], {"local": 1})
        self.assertEqual(result["local_only"], 1)

    def test_links_compare_different_ids_without_pairing_unrelated_rows(self):
        source = [{"id": 5, "price": "800"}, {"id": 6, "price": "900"}]
        local = [{"id": 42, "price": 800}, {"id": 6, "price": 100}]
        links = [{"source_id": 5, "local_id": 42}, {"source_id": 7, "local_id": 99}]
        result = audit.compare_linked(source, local, links, {"price": "integer"})
        self.assertEqual(result["linked_pairs"], 1)
        self.assertEqual(result["unlinked_source"], 1)
        self.assertEqual(result["unlinked_local"], 1)
        self.assertEqual(result["missing_linked_source"], 1)
        self.assertEqual(result["missing_linked_local"], 1)
        self.assertEqual(result["different_fields"], {})

    def test_mapped_editor_changes_are_reported(self):
        source = [{"id": 2, "updated_by_user_id": 18}]
        local = [{"id": 20, "updated_by_user_id": 19}]
        result = audit.compare_linked(source, local, [{"source_id": 2, "local_id": 20}],
                                      {"updated_by_user_id": "bigint"})
        self.assertEqual(result["different_fields"], {"updated_by_user_id": 1})


if __name__ == "__main__":
    unittest.main()

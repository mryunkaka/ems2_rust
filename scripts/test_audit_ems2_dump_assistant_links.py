import importlib.util
from pathlib import Path
import unittest


spec = importlib.util.spec_from_file_location("assistant_audit", Path(__file__).with_name("audit-ems2-dump-assistant-links.py"))
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)


class AssistantAuditTest(unittest.TestCase):
    def setUp(self):
        record = {"id": 1, "record_code": "R1", "patient_name": "Test", "patient_citizen_id": "P"}
        user = {"id": 7, "full_name": "Staff Name", "citizen_id": "C1", "unit_code": "unit"}
        self.source = {"records_by_id": {1: record}, "users": [user],
                       "links": [{"medical_record_id": 1, "assistant_user_id": 7}]}
        self.target = {"records": [record | {"id": 10}], "users": [user | {"id": 70}],
                       "links": [{"medical_record_id": 10, "assistant_user_id": 70}], "unlinked": []}

    def test_links_by_citizen_and_unit(self):
        self.assertEqual(audit.compare(self.source, self.target), {"linked": 1})
        self.target["users"][0]["unit_code"] = "other"
        self.assertEqual(audit.compare(self.source, self.target, set()), {"link_unresolved_historical": 1})

    def test_missing_citizen_requires_matching_id_name_and_unit(self):
        self.source["users"][0]["citizen_id"] = None
        self.target["users"][0].update(id=7, citizen_id=None)
        self.target["links"][0]["assistant_user_id"] = 7
        self.assertEqual(audit.compare(self.source, self.target), {"linked_name_unit_and_id_without_citizen": 1})
        self.target["users"][0]["full_name"] = "Different"
        self.assertEqual(audit.compare(self.source, self.target), {"link_unresolved": 1})

    def test_ambiguous_record_is_not_linked(self):
        self.target["records"].append(self.target["records"][0] | {"id": 11})
        self.assertEqual(audit.compare(self.source, self.target), {"record_unresolved": 1})

    def test_current_unresolved_diagnostics_do_not_include_names(self):
        self.target["links"] = []
        live = {(audit.record_key(self.source["records_by_id"][1]), audit.user_key(self.source["users"][0]))}
        diagnostics = []
        self.assertEqual(audit.compare(self.source, self.target, live, diagnostics), {"link_unresolved_current": 1})
        self.assertNotIn("Staff Name", str(diagnostics))
        self.assertEqual(diagnostics[0]["target_record_id"], 10)


if __name__ == "__main__":
    unittest.main()

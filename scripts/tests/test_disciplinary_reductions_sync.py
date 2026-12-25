import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location(
    "reductions_sync", Path(__file__).resolve().parents[1] / "sync-ems2-disciplinary-reductions.py")
sync = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sync)


class ReductionSyncTests(unittest.TestCase):
    def setUp(self):
        self.row = {"id": 6, "medical_record_id": None, "subject_user_id": 2, "related_case_id": 3,
                    "reduction_type": "assistant_major", "reduction_points": 4,
                    "activity_date": "2026-08-20", "notes": None, "created_by": 2}
        user = {"id": 2, "full_name": "Original", "citizen_id": "QA123", "unit_code": "roxwood"}
        case = {"id": 3, "case_code": "QA", "subject_user_id": 2}
        self.source = {"reductions": [self.row], "users": [user], "cases": [case], "medical": []}
        self.local = {"reductions": [], "users": [dict(user)], "cases": [dict(case)], "medical": []}

    def test_import_requires_matching_references_and_preserves_existing_rows(self):
        self.local["users"][0]["full_name"] = "Updated name"
        inserts, conflicts = sync.plan(self.source, self.local)
        self.assertEqual(len(inserts), 1)
        self.assertEqual(conflicts, [])
        self.local["users"][0]["citizen_id"] = "OTHER"
        self.assertEqual(sync.plan(self.source, self.local), ([], [6]))

    def test_conflicting_local_record_is_never_overwritten(self):
        self.local["reductions"] = [{**self.row, "reduction_points": 8}]
        self.assertEqual(sync.plan(self.source, self.local), ([], [6]))
        self.local["reductions"] = [dict(self.row)]
        self.assertEqual(sync.plan(self.source, self.local), ([], []))

    def test_duplicate_under_another_id_is_held(self):
        self.local["reductions"] = [{**self.row, "id": 9}]
        self.assertEqual(sync.plan(self.source, self.local), ([], [6]))


if __name__ == "__main__":
    unittest.main()

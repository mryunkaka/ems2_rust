import copy
import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location("leave", Path(__file__).with_name("sync-ems2-leave.py"))
sync = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sync)


class LeaveSyncTests(unittest.TestCase):
    def setUp(self):
        self.row = dict.fromkeys(sync.COMMON + sync.LEAVE)
        self.row.update(id=1, user_id=7, request_code="QA-1", status="pending",
                        start_date="2026-01-01", end_date="2026-01-02", days_total="2",
                        created_at="2026-01-01 10:00:00", updated_at="2026-01-01 10:00:00")
        self.users = {7: 17}

    def test_identity_mapping_requires_unique_citizen_and_unit(self):
        source = [{"id": 7, "full_name": "QA", "citizen_id": "A", "unit_code": "roxwood"}]
        target = [{"id": 17, "full_name": "QA", "citizen_id": "A", "unit_code": "roxwood"}]
        self.assertEqual(sync.user_mapping(source, target), {7: 17})
        self.assertEqual(sync.user_mapping(source, target * 2), {})

    def test_insert_and_unresolved_reference(self):
        actions, counts = sync.plan("cuti_requests", [self.row], [], [], self.users)
        self.assertEqual(actions[0]["action"], "insert")
        self.assertEqual(actions[0]["payload"]["user_id"], 17)
        self.row["approved_by"] = 99
        self.assertEqual(sync.plan("cuti_requests", [self.row], [], [], self.users)[1]["unresolved_user"], 1)

    def test_existing_link_and_three_way_conflict(self):
        fields = sync.COMMON + sync.LEAVE
        current = sync.normalize(self.row, fields)
        current.update(id=23, user_id=17)
        actions, _ = sync.plan("cuti_requests", [self.row], [current], [], self.users)
        self.assertEqual(actions[0]["action"], "link")
        previous = sync.normalize(self.row, fields)
        previous["user_id"] = 17
        link = dict(source_id=1, local_id=23, source_payload=previous, local_payload=copy.deepcopy(previous))
        changed = dict(self.row, status="approved", updated_at="2026-01-02 10:00:00")
        actions, _ = sync.plan("cuti_requests", [changed], [current], [link], self.users)
        self.assertEqual(actions[0]["patch"]["status"], "approved")
        current["status"] = "rejected"
        actions, counts = sync.plan("cuti_requests", [changed], [current], [link], self.users)
        self.assertFalse(actions)
        self.assertEqual(counts["local_conflict"], 1)

    def test_ambiguous_code_and_reassigned_owner_are_not_linked(self):
        current = dict(self.row, id=23, user_id=18)
        self.assertEqual(sync.plan("cuti_requests", [self.row], [current], [], self.users)[1]["identity_conflict"], 1)
        self.assertEqual(sync.plan("cuti_requests", [self.row, self.row], [], [], self.users)[1]["invalid"], 2)

    def test_live_approval_with_conflicting_account_is_held_for_review(self):
        action = {"action": "insert", "source_approved_by": 8,
                  "payload": dict(self.row, user_id=17, status="approved", approved_by=18,
                                  approved_at="2026-01-02 10:00:00")}
        source = {17: dict(cuti_status="active", cuti_start_date="2026-01-01",
                           cuti_end_date="2026-01-02", cuti_approved_by=8)}
        local = {17: dict(is_active=0, cuti_status="inactive")}
        self.assertIsNone(sync.approval_effect("cuti_requests", action, source, local))
        self.assertTrue(sync.needs_live_approval_review("cuti_requests", action, source, local))
        local[17].update(cuti_status="active", cuti_start_date="2026-01-01",
                         cuti_end_date="2026-01-02", cuti_approved_by=18)
        self.assertFalse(sync.needs_live_approval_review("cuti_requests", action, source, local))

    def test_duplicate_source_accounts_do_not_map_to_one_local_account(self):
        source = [dict(id=i, full_name="QA", citizen_id="A", unit_code="roxwood") for i in (7, 8)]
        target = [dict(id=17, full_name="QA", citizen_id="A", unit_code="roxwood")]
        self.assertEqual(sync.user_mapping(source, target), {})

    def test_drift_origins_distinguishes_import_baseline_from_local_edits(self):
        fields = sync.COMMON + sync.LEAVE
        source = sync.normalize(self.row, fields)
        local = dict(source, id=23, status="rejected", reason_ic="Local edit")
        baseline = dict(source, status="rejected")
        link = dict(local_id=23, source_payload=source, local_payload=baseline)
        self.assertEqual(sync.drift_origins("cuti_requests", [local], [link]),
                         {"baseline_divergence": 1, "local_changed_since_sync": 1})
        self.assertEqual(sync.drift_origins("cuti_requests", [], [link]), {"missing_local": 1})

    def test_drift_recency_counts_requests_without_exposing_details(self):
        source = sync.normalize(self.row, sync.COMMON + sync.LEAVE)
        link = dict(local_id=23, source_payload=source)
        for timestamp, expected in [("2026-01-02 10:00:00", "local_newer"),
                                    ("2025-12-31 10:00:00", "source_newer"),
                                    (None, "unknown_time")]:
            local = dict(source, id=23, status="rejected", updated_at=timestamp)
            self.assertEqual(sync.drift_recency("cuti_requests", [local], [link]), {expected: 1})


if __name__ == "__main__":
    unittest.main()

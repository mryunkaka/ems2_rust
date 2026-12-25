import runpy
from pathlib import Path
import unittest

from ems2_roster_leave_state import leave_state

plan = runpy.run_path(str(Path(__file__).with_name("sync-ems2-roster-employment.py")))["plan"]


class RosterLeaveState(unittest.TestCase):
    def test_source_only_leave_change(self):
        source = [{"id": 1, "position": "paramedic", "cuti_status": "inactive"}]
        local = [{"id": 10, "cuti_status": "active", "fingerprint": "qa"}]
        original = [{"id": 1, "cuti_status": "active"}]
        actions, _ = plan(source, local, {1: 10}, [], original, {1: 10}, leave_state)
        self.assertEqual(actions[0][0], "update")

    def test_reviewer_must_be_mapped(self):
        self.assertIsNone(leave_state({"cuti_approved_by": 5}, {}))
        self.assertEqual(leave_state({"cuti_approved_by": 5}, {5: 12})["cuti_approved_by"], 12)

    def test_local_leave_changes_are_preserved(self):
        source = [{"id": 1, "position": "paramedic", "cuti_status": "inactive"}]
        local = [{"id": 10, "cuti_status": "active", "fingerprint": "qa"}]
        snapshots = [{"source_id": 1, "local_id": 10, "source_payload": leave_state({"cuti_status": None})}]
        actions, counts = plan(source, local, {1: 10}, snapshots, normalize=leave_state)
        self.assertFalse(actions)
        self.assertEqual(counts["local_or_unverified_conflict"], 1)


if __name__ == "__main__":
    unittest.main()

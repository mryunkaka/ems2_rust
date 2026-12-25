import runpy
from pathlib import Path
import unittest

plan = runpy.run_path(str(Path(__file__).with_name("sync-ems2-roster-employment.py")))["plan"]


def row(id, active, **extra):
    return dict(id=id, position="paramedic", is_active=active, fingerprint="qa", **extra)


class RosterEmployment(unittest.TestCase):
    def test_source_change_requires_matching_original(self):
        source, local, original = [row(1, 1)], [row(10, 0)], [row(1, 0)]
        actions, _ = plan(source, local, {1: 10}, [], original, {1: 10})
        self.assertEqual(actions[0][0], "update")
        actions, counts = plan(source, local, {1: 10}, [], original, {1: 11})
        self.assertFalse(actions)
        self.assertEqual(counts["local_or_unverified_conflict"], 1)

    def test_local_changes_are_not_overwritten(self):
        source, local = [row(1, 1)], [row(10, 0, resign_reason="local")]
        snapshot = [{"source_id": 1, "local_id": 10, "source_payload": {"is_active": 0}}]
        actions, counts = plan(source, local, {1: 10}, snapshot)
        self.assertFalse(actions)
        self.assertEqual(counts["local_or_unverified_conflict"], 1)

    def test_unmapped_actor_prevents_update(self):
        actions, counts = plan([row(1, 1, reactivated_by=99)], [row(10, 0)], {1: 10}, [])
        self.assertFalse(actions)
        self.assertEqual(counts["unresolved_actor_or_status"], 1)


if __name__ == "__main__":
    unittest.main()

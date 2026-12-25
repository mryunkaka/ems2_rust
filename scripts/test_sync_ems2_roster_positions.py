import runpy
from pathlib import Path
import unittest

plan = runpy.run_path(str(Path(__file__).with_name("sync-ems2-roster-positions.py")))["plan"]


class RosterPositions(unittest.TestCase):
    def test_source_change_requires_original_identity_and_local_baseline(self):
        source = [{"id": 1, "position": "specialist"}]
        local = [{"id": 10, "position": "paramedic"}]
        original = [{"id": 1, "position": "paramedic"}]
        actions, _ = plan(source, local, {1: 10}, [], original, {1: 10})
        self.assertEqual(actions[0][0], "update")
        actions, counts = plan(source, local, {1: 10}, [], original, {1: 11})
        self.assertFalse(actions)
        self.assertEqual(counts["unverified_baseline"], 1)

    def test_local_change_is_preserved_and_convergence_is_captured(self):
        source = [{"id": 1, "position": "specialist"}]
        snapshot = [{"source_id": 1, "local_id": 10, "source_position": "paramedic"}]
        actions, counts = plan(source, [{"id": 10, "position": "co_asst"}], {1: 10}, snapshot)
        self.assertFalse(actions)
        self.assertEqual(counts["local_conflict"], 1)
        actions, _ = plan(source, [{"id": 10, "position": "specialist"}], {1: 10}, snapshot)
        self.assertEqual(actions[0][0], "capture")

    def test_identity_change_is_never_applied(self):
        actions, counts = plan([{"id": 1, "position": "specialist"}],
                               [{"id": 11, "position": "paramedic"}], {1: 11},
                               [{"source_id": 1, "local_id": 10, "source_position": "paramedic"}])
        self.assertFalse(actions)
        self.assertEqual(counts["identity_unverified"], 1)


if __name__ == "__main__":
    unittest.main()

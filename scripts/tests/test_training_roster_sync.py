import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location("training_roster_sync",
    Path(__file__).resolve().parents[1] / "sync-ems2-training-group-roster.py")
sync = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sync)


class TrainingRosterSyncTests(unittest.TestCase):
    def rows(self):
        return [{"unit": unit, "batch": batch, "data": {
            "registered": 1, "online": 1, "managers_online": 2,
            "members": [{"name": "QA", "position": "Trainee", "online": True}]
        }} for unit, batch in sorted(sync.KEYS)]

    def test_complete_roster_and_counts(self):
        rows = self.rows()
        sync.validate(rows, [])
        with self.assertRaises(ValueError):
            sync.validate(rows[:-1], [])
        rows[0]["data"]["online"] = 0
        with self.assertRaises(ValueError):
            sync.validate(rows, [])

    def test_substantial_drop_requires_review(self):
        previous = self.rows()
        incoming = self.rows()
        for row in incoming:
            row["data"].update(registered=0, online=0, members=[])
        with self.assertRaises(ValueError):
            sync.validate(incoming, previous)


if __name__ == "__main__":
    unittest.main()

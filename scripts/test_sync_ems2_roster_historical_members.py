import runpy
from pathlib import Path
import unittest

candidates = runpy.run_path(str(Path(__file__).with_name("sync-ems2-roster-historical-members.py")))["candidates"]


def user(id, citizen, name):
    return {"id": id, "full_name": name, "citizen_id": citizen, "unit_code": "roxwood",
            "position": "paramedic", "is_active": 1, "fingerprint": "qa"}


class HistoricalMembers(unittest.TestCase):
    def test_only_unchanged_source_removed_members_are_archived(self):
        original = [user(1, "A", "A"), user(2, "B", "B"), user(3, "C", "C")]
        local = [user(11, "A", "A"), user(12, "B", "B"), user(13, "C", "C")]
        local[1]["cuti_status"] = "active"
        live = [user(3, "C", "C")]
        found, counts = candidates(live, local, original)
        self.assertEqual([r["local_id"] for r in found], [11])
        self.assertEqual(counts["local_changed"], 1)

    def test_local_renames_are_preserved(self):
        original = [user(1, "A", "A")]
        local = [user(11, "A", "Renamed")]
        found, counts = candidates([], local, original)
        self.assertFalse(found)
        self.assertEqual(counts["unverified"], 1)


if __name__ == "__main__":
    unittest.main()

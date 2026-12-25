import runpy
from pathlib import Path
import unittest

candidates = runpy.run_path(str(Path(__file__).with_name("sync-ems2-roster-archives.py")))["candidates"]


class ArchiveCandidates(unittest.TestCase):
    def test_requires_unique_original_identity_value_and_absence(self):
        original = [{"code": "A", "user": 1, "status": "approved"},
                    {"code": "B", "user": 1, "status": "pending"},
                    {"code": "C", "user": 1, "status": "approved"},
                    {"code": "D", "user": 2, "status": "approved"},
                    {"code": "E", "user": 1, "status": "approved"},
                    {"code": "E", "user": 1, "status": "approved"}]
        local = [{"code": code, "user": 10, "status": "approved"} for code in "ABCDE"]
        self.assertEqual(candidates(local, {"C"}, original, {1: 10, 2: 20},
                                    "code", "user", "status"), [local[0]])


if __name__ == "__main__":
    unittest.main()

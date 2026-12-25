import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location(
    "work_sessions", Path(__file__).with_name("sync-ems2-work-sessions.py"))
sessions = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sessions)


class WorkSessionLinksTests(unittest.TestCase):
    def test_repeated_sessions_share_one_verified_account(self):
        user = dict(user_id=2, full_name="Medic", citizen_id="ABC", unit_code="roxwood")
        local = dict(id=9, full_name="Medic", citizen_id="ABC", unit_code="roxwood")
        self.assertEqual(sessions.session_links([user, user], [local]), {2: 9})

    def test_missing_source_user_and_other_unit_remain_unlinked(self):
        rows = [dict(user_id=2, full_name=None, citizen_id=None, unit_code=None),
                dict(user_id=3, full_name="Medic", citizen_id="ABC", unit_code="alta")]
        local = dict(id=9, full_name="Medic", citizen_id="ABC", unit_code="roxwood")
        self.assertEqual(sessions.session_links(rows, [local]), {})


if __name__ == "__main__":
    unittest.main()

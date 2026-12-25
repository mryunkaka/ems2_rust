import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location("dashboard_audit", Path(__file__).with_name("audit-ems2-dashboard.py"))
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)


class DashboardWinnerAuditTests(unittest.TestCase):
    def test_accepts_tied_winners_and_accent_normalization(self):
        expected = {"month": {"names": ["José", "Alex"], "total": 100}}
        self.assertEqual(audit.compare_winners(expected, {"month": {"medic": "JOSE", "total": 100}}), [])
        self.assertEqual(audit.compare_winners(expected, {"month": {"medic": "Alex", "total": 100}}), [])

    def test_detects_wrong_amount_name_and_missing_period(self):
        expected = {"month": {"names": ["Alex"], "total": 100}}
        self.assertEqual(audit.compare_winners(expected, {"month": {"medic": "Alex", "total": 99}}), ["month"])
        self.assertEqual(audit.compare_winners(expected, {"month": {"medic": "Other", "total": 100}}), ["month"])
        self.assertEqual(audit.compare_winners(expected, {}), ["month"])

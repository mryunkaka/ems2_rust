import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location(
    "salary_audit", Path(__file__).with_name("audit-ems2-unlinked-salary-identities.py"))
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)


class SalaryIdentityAuditTests(unittest.TestCase):
    def setUp(self):
        self.row = dict(source_id=1, source_medic_id=5, name="Test Medic", unit="roxwood",
                        start="2026-01-01", end="2026-01-07", transactions=2,
                        items=3, revenue=100, bonus=40)
        self.dump = {1: dict(self.row, medic_user_id=5)}
        self.user = dict(id=5, full_name="Test Medic", citizen_id="QA123",
                         unit_code="roxwood", kode_nomor_induk_rs="R1",
                         tanggal_masuk="2025-01-01", tanggal_lahir_ic="1990-01-01", no_hp_ic="123")
        self.local = [dict(self.user, id=15)]

    def test_historical_identity_requires_matching_salary_and_account(self):
        verified, reasons = audit.resolve([self.row], self.dump, [], self.local, [self.user])
        self.assertEqual(verified[0]["medic_user_id"], 15)
        self.assertEqual(verified[0]["evidence"], "dump")
        self.assertFalse(reasons)

    def test_missing_medic_id_is_not_inferred_from_name(self):
        self.dump[1]["medic_user_id"] = None
        verified, reasons = audit.resolve([self.row], self.dump, [self.user], self.local)
        self.assertFalse(verified)
        self.assertEqual(reasons["dump_without_medic_id"], 1)

    def test_changed_amount_or_source_id_blocks_recovery(self):
        self.dump[1]["bonus"] = 41
        verified, reasons = audit.resolve([self.row], self.dump, [], self.local, [self.user])
        self.assertFalse(verified)
        self.assertEqual(reasons["changed_identity_or_amount"], 1)
        self.dump[1]["bonus"] = 40
        self.row["source_medic_id"] = 6
        verified, reasons = audit.resolve([self.row], self.dump, [], self.local, [self.user])
        self.assertFalse(verified)
        self.assertEqual(reasons["source_id_changed"], 1)


if __name__ == "__main__":
    unittest.main()

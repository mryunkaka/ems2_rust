import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location("salary_provenance", Path(__file__).with_name("audit-ems2-salary-dump-provenance.py"))
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)


class SalaryProvenanceTests(unittest.TestCase):
    def test_requires_matching_identity_amount_and_payment_metadata(self):
        row = {"id": 1, "name": "Example", "unit": "roxwood", "start": "2026-01-01", "end": "2026-01-07",
               "bonus": 800, "transactions": 1, "items": 25, "revenue": 2000,
               "paid_at": "2026-01-08T12:00:00", "paid_by": "Manager"}
        original = {**row, "status": "paid", "paid_at": "2026-01-08 12:00:00"}
        counts = audit.compare({1: original}, [row])
        self.assertEqual(counts["identity_period_amount_match"], 1)
        self.assertEqual(counts["dump_paid"], 1)
        self.assertEqual(counts["paid_at_match"], 1)
        self.assertEqual(counts["paid_by_match"], 1)
        self.assertEqual(audit.compare({1: {**original, "bonus": 900}}, [row])["identity_or_amount_mismatch"], 1)
        self.assertEqual(audit.compare({}, [row])["missing_dump"], 1)


if __name__ == "__main__":
    unittest.main()

import importlib.util
from decimal import Decimal
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location("schema_audit", Path(__file__).with_name("audit-ems2-schema.py"))
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)


class SchemaAuditTests(unittest.TestCase):
    def test_counts_distinguish_physical_and_logical_history(self):
        self.assertIn('public."farmasi_activities"', audit.count_select("farmasi_activities"))
        self.assertIn('public."farmasi_activity_history"', audit.count_select("farmasi_activities", logical=True))
        self.assertIn('public."sales"', audit.count_select("sales", logical=True))
        with self.assertRaises(ValueError):
            audit.count_select("sales; DROP TABLE sales")

    def test_default_normalization(self):
        self.assertIsNone(audit.normalize_default("NULL::numeric", "decimal", postgres=True))
        self.assertEqual(audit.normalize_default("'it''s'::text", "varchar", postgres=True), "it's")
        self.assertEqual(audit.normalize_default("0.00", "decimal"), Decimal("0"))
        self.assertEqual(audit.normalize_default("now()", "timestamp", postgres=True), "CURRENT_TIMESTAMP")
        self.assertEqual(audit.normalize_default("001", "varchar"), "001")


if __name__ == "__main__":
    unittest.main()

import importlib.util
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location("enum_audit", Path(__file__).with_name("audit-ems2-enum-values.py"))
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)


class EnumConstraintAuditTests(unittest.TestCase):
    def test_compares_validated_checks_and_documented_exceptions(self):
        columns = [
            {"TABLE_NAME": "sample", "COLUMN_NAME": "status", "COLUMN_TYPE": "enum('a','b')"},
            {"TABLE_NAME": "sertifikat_heli_registrations", "COLUMN_NAME": "status",
             "COLUMN_TYPE": "enum('registered','approved','rejected')"},
        ]
        checks = [
            {"table_name": "sample", "column_name": "status", "validated": True,
             "definition": "CHECK ((status = ANY (ARRAY['a'::text, 'b'::text])))"},
            {"table_name": "sertifikat_heli_registrations", "column_name": "status", "validated": True,
             "definition": "CHECK ((status = ANY (ARRAY['registered'::text, 'approved'::text, 'rejected'::text, 'cancelled'::text])))"},
        ]
        self.assertEqual(audit.compare_constraints(columns, checks), [])
        checks[0]["validated"] = False
        self.assertEqual(audit.compare_constraints(columns, checks)[0]["table_name"], "sample")

    def test_rejects_weaker_or_unrecognized_checks(self):
        self.assertIsNone(audit.constraint_values("CHECK (((status = ANY (ARRAY['a'::text])) OR true))"))
        self.assertEqual(audit.enum_values("enum('a','it''s')"), ["a", "it's"])

    def test_archived_scope_requires_the_validated_provider_guard(self):
        columns = [{"TABLE_NAME": "medical_records", "COLUMN_NAME": "visibility_scope",
                    "COLUMN_TYPE": "enum('standard','forensic_private')"}]
        check = {"table_name": "medical_records", "column_name": "visibility_scope",
                 "validated": True, "definition": audit.ARCHIVED_SCOPE_CHECK}
        self.assertEqual(audit.compare_constraints(columns, [check]), [])
        check["definition"] = check["definition"].replace("'ems2'::text", "'other'::text")
        self.assertEqual(len(audit.compare_constraints(columns, [check])), 1)
        check["definition"] = audit.ARCHIVED_SCOPE_CHECK
        check["validated"] = False
        self.assertEqual(len(audit.compare_constraints(columns, [check])), 1)


if __name__ == "__main__":
    unittest.main()

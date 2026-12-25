import runpy
import unittest

audit = runpy.run_path("scripts/audit-ems2-medical-directory.py")
source_status = audit["source_status"]


class MedicalDirectoryStatusTests(unittest.TestCase):
    def test_relations_separate_external_records_from_roster(self):
        source = {
            "records": [{"record_code": "A"}],
            "assignments": [{"record_code": "A", "user_id": 1, "role": "dpjp", "operasi_type": "minor"}],
            "leaves": [], "cases": [],
        }
        target = {
            "assignments": [
                {"record_code": "A", "user_id": 10, "role": "dpjp", "operasi_type": "minor", "provider": "medical_center"},
                {"record_code": "B", "user_id": 10, "role": "dpjp", "operasi_type": "major", "provider": "medical_center"},
            ],
            "roster_assignments": [
                {"record_code": "A", "user_id": 10, "role": "dpjp", "operasi_type": "minor"}
            ],
            "leaves": [], "leave_links": [], "cases": [],
        }
        result = audit["relation_provenance"](source, target, {1: 10}, {10})
        self.assertEqual(result["medical_assignments"], {})
        self.assertEqual(result["medical_code_coverage"]["medical_center:absent_from_source"], 1)

    def test_incomplete_or_reversed_leave_is_active(self):
        row = dict(is_active=1, cuti_status="active", cuti_start_date="2026-12-25",
                   cuti_end_date=None, resigned_at=None, resign_reason=None)
        self.assertEqual(source_status(row, "2026-12-21"), "Active")
        row["cuti_end_date"] = "2026-12-24"
        self.assertEqual(source_status(row, "2026-12-21"), "Active")

    def test_leave_boundaries_and_resignation(self):
        row = dict(is_active=1, cuti_status="active", cuti_start_date="2026-12-21",
                   cuti_end_date="2026-12-23", resigned_at=None, resign_reason=None)
        self.assertEqual(source_status(row, "2026-12-20"), "Leave Scheduled")
        self.assertEqual(source_status(row, "2026-12-21"), "On Leave")
        self.assertEqual(source_status(row, "2026-12-23"), "On Leave")
        self.assertEqual(source_status(row, "2026-12-24"), "Active")
        row.update(is_active=0, resign_reason="Resign")
        self.assertEqual(source_status(row, "2026-12-21"), "Resigned")


if __name__ == "__main__":
    unittest.main()

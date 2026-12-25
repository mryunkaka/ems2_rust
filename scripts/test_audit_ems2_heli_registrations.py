import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location(
    "heli_audit", Path(__file__).with_name("audit-ems2-heli-registrations.py"))
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)


def fixture():
    user = {"id": 1, "citizen_id": "CID", "full_name": "QA", "unit_code": "roxwood",
            "kode_nomor_induk_rs": "123", "tanggal_masuk": "2024-01-01",
            "tanggal_lahir_ic": "1990-01-01", "no_hp_ic": "456"}
    period = {"id": 4, "start_datetime": "2026-01-01 00:00:00",
              "end_datetime": "2026-01-02 00:00:00", "max_slots": 10, "min_jabatan": None}
    reg = {"id": 5, "user_id": 1, "settings_id": 4, "user_name": "QA", "user_jabatan": "Staff",
           "user_division": None, "status": "registered", "registered_at": "2026-01-01 10:00:00",
           "cancellation_reason": None, "cancelled_at": None}
    source = {"users": [user], "periods": [period], "registrations": [reg]}
    target = {"users": [dict(user)], "periods": [dict(period)],
              "registrations": [dict(reg, registered_at="2026-01-01T10:00:00")]}
    return source, target


class HeliAuditTest(unittest.TestCase):
    def test_matching_and_timestamp_formats(self):
        source, target = fixture()
        counts, differences = audit.compare(source, target)
        self.assertEqual(counts["matching"], 1)
        self.assertFalse(differences)

    def test_detects_changed_status_and_ambiguous_records(self):
        source, target = fixture()
        target["registrations"][0]["status"] = "cancelled"
        counts, differences = audit.compare(source, target)
        self.assertEqual(counts["different"], 1)
        self.assertEqual(differences["status"], 1)
        target["registrations"].append(dict(target["registrations"][0], id=6))
        counts, _ = audit.compare(source, target)
        self.assertEqual(counts["missing_or_ambiguous"], 1)

    def test_historical_period_and_conflicting_local_period(self):
        source, target = fixture()
        source["periods"] = []
        target["periods"] = []
        counts, _ = audit.compare(source, target)
        self.assertEqual(counts["historical_without_settings"], 1)
        self.assertEqual(counts["matching"], 1)
        target["periods"] = [{"id": 4}]
        counts, _ = audit.compare(source, target)
        self.assertEqual(counts["historical_period_conflict"], 1)


if __name__ == "__main__":
    unittest.main()

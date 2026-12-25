import importlib.util
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
spec = importlib.util.spec_from_file_location("sales_sync", Path(__file__).resolve().parents[1] / "sync-ems2-pharmacy-sales.py")
sync = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sync)


class PharmacySalesSyncTests(unittest.TestCase):
    def setUp(self):
        self.source = {
            "sales": [{"id": 1, "tx_hash": "hash", "unit_code": "roxwood", "package_id": 4,
                       "consumer_id": None, "medic_user_id": 8, "identity_id": 2,
                       "cooperation_id": 3, "cooperation_member_id": 5, "consumer_name": "TEST123",
                       "medic_name": "Medic", "medic_jabatan": "Doctor", "package_name": "Paket A"}],
            "packages": [{"id": 4, "name": "Paket A", "unit_code": "roxwood"}],
            "users": [{"id": 8, "full_name": "Medic", "citizen_id": "M1", "unit_code": "roxwood"}],
            "identities": [{"id": 2, "citizen_id": "TEST123"}],
            "cooperations": [{"id": 3, "institution_name": "Institution", "unit_code": "roxwood"}],
            "members": [{"id": 5, "cooperation_id": 3, "citizen_id": "TEST123"}],
        }
        self.target = {
            "packages": [{"id": 40, "name": "Paket A", "unit_code": "roxwood"}],
            "users": [{"id": 80, "full_name": "Medic", "citizen_id": "M1", "unit_code": "roxwood"}],
            "identities": [{"id": 20, "citizen_id": "TEST123"}],
            "cooperations": [{"id": 30, "institution_name": "Institution", "unit_code": "roxwood"}],
            "members": [{"id": 50, "cooperation_id": 30, "citizen_id": "TEST123"}],
        }

    def test_maps_references_without_reusing_source_ids(self):
        rows, skipped = sync.build_imports(self.source, self.target, set(), {})
        self.assertEqual(skipped, 0)
        self.assertEqual([rows[0][k] for k in ("package_id", "medic_user_id", "identity_id", "cooperation_id", "cooperation_member_id")],
                         [40, 80, 20, 30, 50])

    def test_ambiguous_package_and_missing_identity_are_held(self):
        self.target["packages"].append({"id": 41, "name": "Paket A", "unit_code": "roxwood"})
        self.assertEqual(sync.build_imports(self.source, self.target, set(), {}), ([], 1))
        self.target["packages"].pop()
        self.target["identities"] = []
        self.assertEqual(sync.build_imports(self.source, self.target, set(), {}), ([], 1))

    def test_existing_and_deleted_linked_sales_are_not_reimported(self):
        self.assertEqual(sync.build_imports(self.source, self.target, {"hash"}, {}), ([], 0))
        self.assertEqual(sync.build_imports(self.source, self.target, set(), {1: "hash"}), ([], 0))
        with self.assertRaises(ValueError):
            sync.build_imports(self.source, self.target, set(), {1: "different"})

    def test_unmatched_medic_keeps_name_without_wrong_account(self):
        self.target["users"][0]["citizen_id"] = "OTHER"
        rows, skipped = sync.build_imports(self.source, self.target, set(), {})
        self.assertEqual(skipped, 0)
        self.assertIsNone(rows[0]["medic_user_id"])
        self.assertEqual(rows[0]["medic_name"], "Medic")

    def test_missing_source_member_preserves_sale_without_inventing_membership(self):
        self.source["members"] = []
        rows, skipped = sync.build_imports(self.source, self.target, set(), {})
        self.assertEqual(skipped, 0)
        self.assertEqual(rows[0]["cooperation_id"], 30)
        self.assertIsNone(rows[0]["cooperation_member_id"])

    def test_existing_member_with_wrong_cooperation_is_held(self):
        self.source["members"][0]["cooperation_id"] = 99
        self.assertEqual(sync.build_imports(self.source, self.target, set(), {}), ([], 1))

    def test_dangling_repair_requires_matching_legacy_sale_and_missing_accounts(self):
        self.source["users"] = []
        linked = dict(source_id=1, sale_id=10, tx_hash="hash", medic_user_id=8, audit_origin="legacy")
        self.assertEqual(sync.dangling_legacy_links(self.source, self.target, [linked]),
                         [dict(source_id=1, sale_id=10, tx_hash="hash", medic_user_id=8)])
        for change in (dict(tx_hash="other"), dict(audit_origin="rust"), dict(medic_user_id=9)):
            with self.subTest(change=change):
                self.assertEqual(sync.dangling_legacy_links(self.source, self.target, [linked | change]), [])
        self.target["users"].append(dict(id=8))
        self.assertEqual(sync.dangling_legacy_links(self.source, self.target, [linked]), [])

    def test_dangling_member_requires_missing_source_and_local_member(self):
        self.source["members"] = []
        self.target["members"] = []
        linked = dict(source_id=1, sale_id=10, tx_hash="hash", cooperation_member_id=5, audit_origin="legacy")
        self.assertEqual(sync.dangling_legacy_links(self.source, self.target, [linked], "cooperation_member_id"),
                         [dict(source_id=1, sale_id=10, tx_hash="hash", cooperation_member_id=5)])
        self.target["members"].append(dict(id=5))
        self.assertEqual(sync.dangling_legacy_links(self.source, self.target, [linked], "cooperation_member_id"), [])


if __name__ == "__main__":
    unittest.main()

import importlib.util
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
spec = importlib.util.spec_from_file_location("sales_sync", Path(__file__).with_name("sync-ems2-pharmacy-sales.py"))
sync = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sync)


class PharmacySalesIdentityTest(unittest.TestCase):
    def test_maps_changed_citizen_only_with_corroborated_staff_fields(self):
        source_user = {"id": 2, "full_name": "Example Medic", "citizen_id": "OLD", "unit_code": "roxwood",
                       "kode_nomor_induk_rs": "N1", "tanggal_masuk": "2020-01-01",
                       "tanggal_lahir_ic": "1990-01-01", "no_hp_ic": "123"}
        sale = {"id": 1, "tx_hash": "hash", "unit_code": "roxwood", "package_id": 1,
                "consumer_id": None, "medic_user_id": 2, "identity_id": None,
                "cooperation_id": None, "cooperation_member_id": None}
        source = {"users": [source_user], "sales": [sale], "packages": [{"id": 1}],
                  "identities": [], "cooperations": [], "members": []}
        target = {"users": [{**source_user, "citizen_id": "NEW"}],
                  "packages": [{"id": 8, "name": "Package", "unit_code": "roxwood"}],
                  "identities": [], "cooperations": [], "members": []}
        source["packages"][0].update(name="Package", unit_code="roxwood")
        rows, skipped = sync.build_imports(source, target, set(), {})
        self.assertEqual((rows[0]["medic_user_id"], skipped), (2, 0))
        target["users"][0]["no_hp_ic"] = "different"
        rows, _ = sync.build_imports(source, target, set(), {})
        self.assertIsNone(rows[0]["medic_user_id"])


if __name__ == "__main__":
    unittest.main()

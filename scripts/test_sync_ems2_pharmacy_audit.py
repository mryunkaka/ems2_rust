import importlib.util
import pathlib
import unittest

spec = importlib.util.spec_from_file_location(
    "pharmacy_audit", pathlib.Path(__file__).with_name("sync-ems2-pharmacy-audit.py"))
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)


def user(id, citizen="ABC123", name="Medic", unit="roxwood"):
    return dict(id=id, citizen_id=citizen, full_name=name, unit_code=unit)


class MedicLinksTests(unittest.TestCase):
    def test_unique_citizen_matches_across_ids_in_same_unit(self):
        self.assertEqual(audit.medic_links([user(1)], [user(9, name="Updated")]), {1: 9})

    def test_different_unit_is_not_linked(self):
        self.assertEqual(audit.medic_links([user(1)], [user(9, unit="alta")]), {})

    def test_ambiguous_source_or_local_identity_is_not_linked(self):
        self.assertEqual(audit.medic_links([user(1), user(2)], [user(9)]), {})
        self.assertEqual(audit.medic_links([user(1)], [user(9), user(10)]), {})

    def test_conflicting_citizen_is_not_linked_by_name(self):
        self.assertEqual(audit.medic_links([user(1)], [user(1, citizen="OTHER")]), {})

    def test_changed_citizen_requires_same_account_and_all_staff_evidence(self):
        evidence = dict(kode_nomor_induk_rs="STAFF1", tanggal_masuk="2020-01-01",
                        tanggal_lahir_ic="1990-01-01", no_hp_ic="12345")
        source = user(1) | evidence
        local = user(1, citizen="OTHER") | evidence
        self.assertEqual(audit.medic_links([source], [local]), {1: 1})
        for field in evidence:
            with self.subTest(field=field):
                self.assertEqual(audit.medic_links([source], [local | {field: ""}]), {})
        self.assertEqual(audit.medic_links([source], [local | {"id": 2}]), {})
        self.assertEqual(audit.medic_links([source], [local | {"full_name": "Other"}]), {})

    def test_conflicting_corroborated_and_citizen_matches_are_ambiguous(self):
        evidence = dict(kode_nomor_induk_rs="STAFF1", tanggal_masuk="2020-01-01",
                        tanggal_lahir_ic="1990-01-01", no_hp_ic="12345")
        source = user(1) | evidence
        same_account = user(1, citizen="OTHER") | evidence
        other_account = user(9, name="Other")
        self.assertEqual(audit.medic_links([source], [same_account, other_account]), {})

    def test_two_source_accounts_cannot_link_to_one_local_account(self):
        self.assertEqual(audit.medic_links([user(1, citizen="-"), user(2)], [user(1)]), {})

    def test_missing_citizen_requires_same_id_name_and_unit(self):
        self.assertEqual(audit.medic_links([user(1, citizen="-")], [user(1)]), {1: 1})
        self.assertEqual(audit.medic_links([user(1, citizen="-")], [user(9, citizen="-")]), {})
        self.assertEqual(audit.medic_links([user(1, citizen="-")], [user(1, name="Other")]), {})


if __name__ == "__main__":
    unittest.main()

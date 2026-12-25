import runpy
import unittest
from pathlib import Path

module = runpy.run_path(str(Path(__file__).with_name("sync-ems2-medical-services.py")))
historical_members = module["historical_members"]


def user(id, name, citizen, unit="roxwood"):
    return {"id": id, "full_name": name, "citizen_id": citizen, "unit_code": unit,
            "kode_nomor_induk_rs": None, "tanggal_masuk": None,
            "tanggal_lahir_ic": None, "no_hp_ic": None}


def sale(id, name, unit="roxwood", role="DPJP"):
    return {"id": id, "medic_name": name, "unit_code": unit, "medic_jabatan": role}


class HistoricalMembersTest(unittest.TestCase):
    def test_verified_unique_source_account_and_role(self):
        source = [user(1, "dr. Example Person, Sp. B", "C1")]
        local = [user(42, "Example Person, Sp. B", "C1")]
        self.assertEqual(historical_members(
            [sale(10, "Example Person"), sale(11, "dr. Example Person", role="Tim Operasi")],
            source, local), [(10, 42, "doctor"), (11, 42, "team")])

    def test_ambiguous_unmapped_and_different_unit_are_skipped(self):
        source = [user(1, "Example Person", "C1"), user(2, "Example Person, S. Ked", "C2"),
                  user(3, "Other Person", "C3")]
        local = [user(41, "Example Person", "C1"), user(42, "Example Person", "C2")]
        self.assertEqual(historical_members(
            [sale(10, "Example Person"), sale(11, "Other Person"), sale(12, "Example Person", "alta")],
            source, local), [])

    def test_historical_alias_requires_one_verified_source_id(self):
        source = [user(1, "Current Name", "C1"), user(2, "Other Name", "C2")]
        local = [user(41, "Current Name", "C1"), user(42, "Other Name", "C2")]
        aliases = [
            {"medic_name": "Previous Name, S. Ked", "user_id": 1, "unit_code": "roxwood"},
            {"medic_name": "Ambiguous", "user_id": 1, "unit_code": "roxwood"},
            {"medic_name": "Ambiguous", "user_id": 2, "unit_code": "roxwood"},
            {"medic_name": "Other Name", "user_id": 1, "unit_code": "roxwood"},
        ]
        self.assertEqual(historical_members(
            [sale(10, "Previous Name, S. Ked"), sale(11, "Ambiguous"),
             sale(12, "Previous Name, S. Ked", "alta"), sale(13, "Other Name")],
            source, local, aliases), [(10, 41, "doctor")])


if __name__ == "__main__":
    unittest.main()

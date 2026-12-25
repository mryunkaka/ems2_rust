import unittest

from ems2_forensic_medics import fields, plan_fields


class ForensicFieldsTest(unittest.TestCase):
    def test_seed_only_when_local_matches_original_or_source(self):
        source = {"file_visum": "new", "tanggal_naik_dokter": "2025-01-01"}
        local = {"tanggal_naik_dokter": "2024-01-01"}
        original = {"tanggal_naik_dokter": "2024-01-01"}
        result = plan_fields(source, local, original)
        self.assertTrue(result["source_fields"]["file_visum"])
        self.assertEqual(result["source_fields"]["tanggal_naik_dokter"], "2025-01-01")
        self.assertEqual(result["local_fields"]["tanggal_naik_dokter"], "2024-01-01")

    def test_local_changes_are_preserved(self):
        source = {"tanggal_naik_dokter": "2025-01-01"}
        local = {"tanggal_naik_dokter": "2026-01-01"}
        original = {"tanggal_naik_dokter": "2024-01-01"}
        result = plan_fields(source, local, original)
        self.assertNotIn("tanggal_naik_dokter", result["source_fields"])

    def test_snapshot_refreshes_only_unchanged_local_fields(self):
        snapshot = {"local_fields": {"tanggal_naik_dokter": "2024-01-01", "file_visum": False}}
        result = plan_fields({"tanggal_naik_dokter": "2025-01-01", "file_visum": "new"},
                             {"tanggal_naik_dokter": "2026-01-01"}, snapshot=snapshot)
        self.assertNotIn("tanggal_naik_dokter", result["source_fields"])
        self.assertTrue(result["source_fields"]["file_visum"])

    def test_document_paths_are_not_stored(self):
        self.assertIs(fields({"file_visum": "private/path"})["file_visum"], True)


if __name__ == "__main__":
    unittest.main()

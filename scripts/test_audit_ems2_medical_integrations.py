import hashlib
import importlib.util
import json
from pathlib import Path
import unittest


spec = importlib.util.spec_from_file_location(
    "medical_integrations_audit", Path(__file__).with_name("audit-ems2-medical-integrations.py"))
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)


def row(name="First", updated="2026-12-01 10:00:00"):
    payload = json.dumps({"id": 17, "name": name})
    return {"provider": "medical_center", "hospital_code": "roxwood", "remote_record_id": "17",
            "remote_updated_at": updated, "record_payload_json": payload,
            "payload_hash": hashlib.sha256(payload.encode()).hexdigest(), "sync_state": "synced"}


class MedicalIntegrationAuditTests(unittest.TestCase):
    def test_payload_checks_identity_and_hash(self):
        value = row()
        self.assertTrue(audit.payload_valid(value))
        self.assertFalse(audit.payload_valid({**value, "remote_record_id": "18"}))
        self.assertFalse(audit.payload_valid({**value, "payload_hash": "invalid"}))
        self.assertFalse(audit.payload_valid({**value, "record_payload_json": "{"}))

    def test_payload_provenance_distinguishes_timestamps(self):
        source = row()
        self.assertEqual(audit.payload_provenance(source, row()), "equal")
        self.assertEqual(audit.payload_provenance(source, row("Other")), "equal_timestamp")
        self.assertEqual(audit.payload_provenance(source, row("Other", "2026-12-02 10:00:00")), "local_newer")
        self.assertEqual(audit.payload_provenance(source, row("Other", "2026-11-30 10:00:00")), "source_newer")
        self.assertEqual(audit.payload_provenance(source, row("Other", None)), "unknown_timestamp")
        self.assertEqual(audit.payload_provenance(source, row("Other", "2026-12-01T10:00:00")), "equal_timestamp")

    def test_comparison_reports_state_and_corruption_without_payload(self):
        target = {**row("Other"), "sync_state": "stale", "payload_hash": "invalid"}
        result = audit.compare([row()], [target])
        self.assertEqual(result["payload_provenance"], {"equal_timestamp": 1})
        self.assertEqual(result["payload_field_differences"], {"name": 1})
        self.assertEqual(result["state_changes"], {"synced -> stale": 1})
        self.assertEqual(result["invalid_payloads"], {"target": 1})
        self.assertNotIn("Other", json.dumps(result))

    def test_equal_timestamp_separates_team_names_from_membership_and_clinical_changes(self):
        def record(names, diagnosis="A"):
            value = row()
            raw = json.dumps({"id": 17, "members": [{"name": name} for name in names], "diagnosis": diagnosis})
            return {**value, "record_payload_json": raw, "payload_hash": hashlib.sha256(raw.encode()).hexdigest()}

        for target, category in [(record(["B"]), "team_names_only"),
                                 (record(["B", "C"]), "team_membership"),
                                 (record(["B"], "D"), "other_fields")]:
            result = audit.compare([record(["A"])], [target])
            self.assertEqual(result["equal_timestamp_changes"], {category: 1})
        self.assertEqual(audit.compare([row()], [row("Updated", "2026-12-03")])["equal_timestamp_changes"], {})

    def test_membership_freshness_requires_both_local_timestamps(self):
        source = dict(row(), last_pulled_at="2026-12-02", updated_at="2026-12-02",
                      record_payload_json='{"id":17,"members":[]}')
        target = dict(source, record_payload_json='{"id":17,"members":[{"staff_id":1}]}',
                      last_pulled_at="2026-12-03", updated_at="2026-12-03")
        for changes, expected in [({}, "target_newer"), ({"updated_at": None}, "unknown"),
                                  ({"updated_at": "2026-12-01"}, "mixed_or_tied"),
                                  ({"updated_at": "2026-12-03T01:00:00Z"}, "unknown"),
                                  ({"updated_at": "2026-12-01", "last_pulled_at": "2026-12-01"}, "source_newer")]:
            result = audit.compare([source], [dict(target, **changes)])
            self.assertEqual(result["membership_freshness"], {expected: 1})
        self.assertEqual(audit.compare([source], [source])["membership_freshness"], {})

    def test_membership_evidence_uses_unique_staff_ids_without_names(self):
        def team(*ids):
            value = row()
            members = [{"staff_id": staff, "id": index, "name": "Private"} for index, staff in enumerate(ids)]
            raw = json.dumps({"id": 17, "members": members})
            return {**value, "record_payload_json": raw, "payload_hash": hashlib.sha256(raw.encode()).hexdigest()}

        self.assertEqual(audit.membership_evidence(team("RX-01", "RX-02"), team("RX-01")), "source_superset")
        self.assertEqual(audit.membership_evidence(team("RX-01"), team("RX-1")), "different_staff")
        for ids, category in [([2, 1], "same_staff"), ([1], "source_superset"),
                              ([1, 2, 3], "target_superset"), ([2, 3], "different_staff"),
                              ([1, 1], "ambiguous"), ([1, None], "ambiguous"), ([1, True], "ambiguous")]:
            result = audit.compare([team(1, 2)], [team(*ids)])
            self.assertEqual(result["membership_evidence"], {category: 1})
            self.assertNotIn("Private", json.dumps(result))

    def test_directory_checks_are_scoped_and_do_not_expose_identifiers(self):
        def team(members):
            raw = json.dumps({"id": 17, "members": [{"id": mid, "staff_id": staff} for mid, staff in members]})
            return {**row(), "record_payload_json": raw, "payload_hash": hashlib.sha256(raw.encode()).hexdigest()}

        source = team([(1, "Private-A"), (2, "Private-B"), (3, "Private-C")])
        target = team([(1, "Private-A"), (2, "Private-D")])
        directory = [{"unit": "alta", "staff": "Private-B"}, {"unit": "roxwood", "staff": "private-d"}]
        directory.extend([{"unit": "roxwood", "staff": "Private-C"}] * 2)
        result = audit.compare([source], [target], directory)
        self.assertEqual(result["changed_staff_directory"], {
            "source_missing": 1, "source_ambiguous": 1, "target_unique": 1})
        self.assertEqual(result["member_id_evidence"], {"conflicting_pair": 1})
        self.assertNotIn("Private-", json.dumps(result))
        self.assertEqual(audit.compare([source], [team([(1, "Private-A")])], directory)
                         ["member_id_evidence"], {"consistent_pairs": 1})

    def test_duplicate_identity_is_ambiguous(self):
        self.assertEqual(audit.compare([row()], [row(), row()])["ambiguous"], 1)

    def test_nested_differences_count_paths_per_record_without_values(self):
        def nested(names):
            value = row()
            value["record_payload_json"] = json.dumps({
                "id": 17, "members": [{"name": name} for name in names]})
            return value

        paths = audit.payload_difference_paths(nested(["A", "B"]), nested(["C"]))
        self.assertEqual(paths, {"members.length", "members[].name"})


if __name__ == "__main__":
    unittest.main()

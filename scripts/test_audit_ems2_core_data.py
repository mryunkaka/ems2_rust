import importlib.util
from pathlib import Path
import unittest
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))

spec = importlib.util.spec_from_file_location("core_audit", Path(__file__).with_name("audit-ems2-core-data.py"))
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)


class CoreAuditTest(unittest.TestCase):
    def test_sales_comparison_ignores_only_trailing_hash_padding(self):
        source = [{"id": 1, "tx_hash": ""}, {"id": 2, "tx_hash": "abc"}]
        target = [{"id": 1, "tx_hash": " " * 64}, {"id": 2, "tx_hash": "different".ljust(64)}]
        result = audit.compare(source, target, ["id", "tx_hash"])
        self.assertEqual(result["field_differences"], {"tx_hash": 1})
        self.assertNotEqual(audit.normalized_field("full_name", "Name "), "Name")

    def test_legacy_blank_hash_requires_matching_payload_and_medic(self):
        fields = {"consumer_id": "C", "unit_code": "roxwood", "package_id": 1, "price": 2000,
                  "qty_bandage": 15, "qty_ifaks": 5, "qty_painkiller": 5}
        source = [{**fields, "id": 1, "tx_hash": "", "medic_user_id": 2}]
        target = [{**fields, "id": 10, "tx_hash": " " * 64, "medic_user_id": 20}]
        links = [{"source_id": 1, "local_sale_id": 10, "tx_hash": "", "mapped_medic_id": "20"}]
        result = audit.sales_identity_links(source, target, links)
        self.assertEqual(result["blank_hash"], 1)
        self.assertEqual(result["legacy_blank_hash_verified"], 1)
        target[0]["price"] = 3000
        self.assertEqual(audit.sales_identity_links(source, target, links)["legacy_blank_hash_verified"], 0)

    def test_sales_links_verify_hash_and_local_medic_mapping(self):
        source = [{"id": 1, "tx_hash": "hash", "medic_user_id": 2}]
        target = [{"id": 10, "tx_hash": "hash", "medic_user_id": 20}]
        links = [{"source_id": 1, "local_sale_id": 10, "tx_hash": "hash", "mapped_medic_id": "20"}]
        result = audit.sales_identity_links(source, target, links)
        self.assertEqual(result["verified"], 1)
        self.assertEqual(result["remapped_medic"], 1)
        self.assertEqual(result["different_local_id"], 1)
        links[0]["mapped_medic_id"] = "21"
        self.assertEqual(audit.sales_identity_links(source, target, links)["medic_mismatch"], 1)
        links[0]["tx_hash"] = "other"
        self.assertEqual(audit.sales_identity_links(source, target, links)["hash_mismatch"], 1)
        self.assertEqual(audit.sales_identity_links(source, target, [])["missing_link"], 1)

    def test_medical_relations_compare_verified_users_across_local_ids(self):
        record = dict.fromkeys(audit.FIELDS["medical_records"])
        record.update(id=1, record_code="R1", patient_name="Patient", patient_citizen_id="P1",
                      doctor_id=2, assistant_id=3)
        doctor = {"id": 2, "citizen_id": "D1", "unit_code": "roxwood", "full_name": "Doctor"}
        assistant = {"id": 3, "citizen_id": "A1", "unit_code": "roxwood", "full_name": "Assistant"}
        source = {"medical_records": [record], "user_rh": [doctor, assistant]}
        target = {"medical_records": [{**record, "id": 10, "doctor_id": 20, "assistant_id": 30}],
                  "user_rh": [{**doctor, "id": 20}, {**assistant, "id": 30}],
                  "medical_record_assistants": []}
        result = audit.medical_relations(source, target)
        self.assertEqual(result["matched_records"], 1)
        self.assertEqual(result["foreign_key_differences"], {})
        target["medical_records"][0]["doctor_id"] = 30
        target["user_rh"][1]["citizen_id"] = "OTHER"
        result = audit.medical_relations(source, target)
        self.assertEqual(result["foreign_key_differences"], {"doctor_id": 1})
        self.assertEqual(result["unresolved_users"], {"assistant_id": 1})
        target["user_rh"][1]["citizen_id"] = "A1"
        target["medical_records"][0]["assistant_id"] = None
        target["medical_record_assistants"] = [{"medical_record_id": 10, "assistant_user_id": 30}]
        result = audit.medical_relations(source, target)
        self.assertEqual(result["assistant_covered_by_team"], 1)
        self.assertNotIn("assistant_id", result["foreign_key_differences"])

    def test_medical_relations_preserve_local_team_and_empty_citizen_markers(self):
        record = dict.fromkeys(audit.FIELDS["medical_records"])
        record.update(id=1, record_code="R1", patient_name="Patient", patient_citizen_id="")
        source = {"medical_records": [record], "user_rh": []}
        target = {"medical_records": [{**record, "id": 10, "patient_citizen_id": "-", "assistant_id": 20}],
                  "user_rh": [], "medical_record_assistants": [{"medical_record_id": 10, "assistant_user_id": 20}]}
        result = audit.medical_relations(source, target)
        self.assertEqual(result["field_differences"], {})
        self.assertEqual(result["foreign_key_differences"], {})
        self.assertEqual(result["local_assistant_only"], 1)

    def test_missing_patient_citizen_markers_match_only_same_code_and_name(self):
        record = {"id": 1, "record_code": "R1", "patient_citizen_id": "", "patient_name": "Example"}
        target = {**record, "id": 9, "patient_citizen_id": "-"}
        self.assertEqual(audit.medical_identity([record], [target])["uniquely_matched"], 1)
        self.assertEqual(audit.medical_identity([record], [{**target, "patient_name": "Other"}])
                         ["source_without_unique_match"], 1)
        self.assertEqual(audit.medical_identity([record], [{**target, "patient_citizen_id": "C1"}])
                         ["source_without_unique_match"], 1)
        self.assertEqual(audit.medical_identity([record], [target, {**target, "id": 10, "patient_citizen_id": None}])
                         ["source_without_unique_match"], 1)

    def test_medical_identity_ignores_local_id_and_rejects_duplicates(self):
        record = {"id": 1, "record_code": "R1", "patient_citizen_id": "C1", "patient_name": "Example"}
        target = {**record, "id": 9}
        self.assertEqual(audit.medical_identity([record], [target])["different_local_id"], 1)
        self.assertEqual(audit.medical_identity([record], [target, {**target, "id": 10}])
                         ["source_without_unique_match"], 1)

    def test_assistants_use_verified_record_and_user_identity(self):
        record = {"id": 1, "record_code": "R1", "patient_citizen_id": "C1", "patient_name": "Example"}
        user = {"id": 2, "citizen_id": "U1", "unit_code": "roxwood", "full_name": "Example User"}
        source = {"medical_records": [record], "user_rh": [user],
                  "medical_record_assistants": [{"medical_record_id": 1, "assistant_user_id": 2, "sort_order": 1}]}
        target = {"medical_records": [{**record, "id": 9}], "user_rh": [{**user, "id": 8}],
                  "medical_record_assistants": [{"medical_record_id": 9, "assistant_user_id": 8}]}
        self.assertEqual(audit.assistant_identity(source, target)[0]["matched"], 1)
        target["medical_record_assistants"] = []
        self.assertEqual(len(audit.assistant_identity(source, target)[1]), 1)
        target["user_rh"][0]["citizen_id"] = "OTHER"
        self.assertEqual(audit.assistant_identity(source, target)[0]["unresolved_record_or_user"], 1)
        source["user_rh"][0]["citizen_id"] = None
        self.assertEqual(audit.assistant_identity(source, target)[0]["unresolved_user"], 1)
        target["user_rh"][0]["id"] = 2
        self.assertEqual(audit.assistant_identity(source, target)[0]["missing_link"], 1)

    def test_assistant_order_uses_verified_members_and_ignores_unlinked(self):
        record = {"id": 1, "record_code": "R1", "patient_citizen_id": "P1", "patient_name": "Patient"}
        users = [{"id": i, "citizen_id": str(i), "unit_code": "roxwood", "full_name": str(i)}
                 for i in (2, 3)]
        source = {"medical_records": [record], "user_rh": users, "medical_record_assistants": [
            {"medical_record_id": 1, "assistant_user_id": 2, "sort_order": 1},
            {"medical_record_id": 1, "assistant_user_id": 3, "sort_order": 2}]}
        target = {"medical_records": [{**record, "id": 10}],
                  "user_rh": [{**u, "id": u["id"] + 10} for u in users],
                  "medical_record_assistants": [
                      {"medical_record_id": 10, "assistant_user_id": 12, "sort_order": 2},
                      {"medical_record_id": 10, "assistant_user_id": 13, "sort_order": 1}]}
        self.assertEqual(audit.assistant_order(source, target, [])["different_order"], 1)
        self.assertEqual(audit.assistant_order(source, target, [{"medical_record_id": 10}])["verified"], 0)
        target["user_rh"][0]["citizen_id"] = "different"
        self.assertEqual(audit.assistant_order(source, target, [])["incomplete_identity"], 1)

    def test_historical_names_preserve_source_without_linking_a_different_account(self):
        record = {"id": 1, "record_code": "R1", "patient_citizen_id": "P1", "patient_name": "Patient"}
        user = {"id": 2, "citizen_id": "OLD", "unit_code": "roxwood", "full_name": "Assistant"}
        source = {"medical_records": [record], "user_rh": [user],
                  "medical_record_assistants": [{"medical_record_id": 1, "assistant_user_id": 2, "sort_order": 1}]}
        target = {"medical_records": [{**record, "id": 9}],
                  "user_rh": [{**user, "id": 8, "citizen_id": "OTHER"}],
                  "medical_record_assistants": [{"medical_record_id": 9, "assistant_user_id": 8}]}
        names = audit.historical_assistants(source, target, [])
        self.assertEqual(len(names), 1)
        self.assertEqual(names[0]["citizen"], "OLD")
        self.assertEqual(audit.historical_assistants(source, target, [
            {"medical_record_id": 9, "full_name": "Assistant", "citizen_id": "OLD"}]), [])


if __name__ == "__main__":
    unittest.main()

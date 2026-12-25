import importlib.util
import json
import os
from pathlib import Path
import subprocess
import unittest

spec = importlib.util.spec_from_file_location("interview_sync", Path(__file__).with_name("sync-ems2-interview-history.py"))
sync = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sync)


class InterviewHistoryTests(unittest.TestCase):
    def fixture(self):
        source = {
            "medical_applicants": [{"id": 1, "ic_name": "QA", "citizen_id": "C1", "recruitment_type": "medical"}],
            "user_rh": [{"id": 2, "full_name": "Reviewer", "citizen_id": "R1", "unit_code": "roxwood"}],
            "interview_criteria": [{"id": 3, "code": "test", "recruitment_type": "medical"}],
            "applicant_interview_question_responses": [{"applicant_id": 1, "hr_id": 2,
                "question_key": "Q1", "question_text": "Question", "score": 4}],
            "applicant_interview_scores": [{"applicant_id": 1, "hr_id": 2, "criteria_id": 3, "score": 4}],
            "applicant_interview_results": [], "applicant_final_decisions": [],
        }
        target = json.loads(json.dumps(source))
        target["medical_applicants"][0]["id"] = 11
        target["user_rh"][0]["id"] = 12
        target["interview_criteria"][0]["id"] = 13
        for table in sync.audit.CHILDREN:
            target[table] = []
        return source, target

    def test_verified_history_is_separate_and_unverified_groups_are_skipped(self):
        source, target = self.fixture()
        rows, invalid = sync.plan(source, target)
        self.assertEqual(invalid, 0)
        self.assertEqual((rows[0]["applicant_id"], rows[0]["reviewer_id"]), (11, 12))
        self.assertEqual(rows[0]["source_data"]["scores"][0]["criterion_code"], "test")
        target["user_rh"][0]["citizen_id"] = "OTHER"
        self.assertEqual(sync.plan(source, target), ([], 1))

    def test_snapshot_check_detects_missing_changed_and_unexpected_current(self):
        source, target = self.fixture()
        planned, _ = sync.plan(source, target)
        self.assertEqual(sync.snapshot_status(planned, [])["missing"], 1)
        current = dict(planned[0], is_current=True)
        self.assertEqual(sync.snapshot_status(planned, [current])["matching"], 1)
        changed = dict(current, source_data={"questions": []})
        extra = dict(current, applicant_id=99)
        status = sync.snapshot_status(planned, [changed, extra])
        self.assertEqual(status["different"], 1)
        self.assertEqual(status["unexpected_current"], 1)
        self.assertEqual(sync.snapshot_status(planned, [dict(current, is_current=False)])["missing"], 1)

    def test_unchanged_history_needs_no_snapshot(self):
        source, target = self.fixture()
        target = json.loads(json.dumps(source))
        self.assertEqual(sync.plan(source, target), ([], 0))

    def test_reviewer_name_change_requires_unique_matching_citizen_and_id(self):
        source, target = self.fixture()
        target["user_rh"][0].update(id=2, full_name="Updated reviewer")
        self.assertEqual(sync.audit.reviewer_mapping(source["user_rh"], target["user_rh"]), {"2": "2"})
        target["user_rh"].append({"id": 99, "full_name": "Duplicate", "citizen_id": "R1"})
        self.assertEqual(sync.audit.reviewer_mapping(source["user_rh"], target["user_rh"]), {})

    @unittest.skipUnless(os.environ.get("EMS2_INTERVIEW_QA_CONTAINER", "").startswith("ems2-interview-qa-"),
                         "Disposable PostgreSQL required")
    def test_postgres_guards_identity_and_preserves_local_reviews(self):
        container = os.environ["EMS2_INTERVIEW_QA_CONTAINER"]
        def query(sql):
            return subprocess.check_output(["docker", "exec", "-i", container, "psql", "-U", "qa",
                "-d", "qa", "-Atq", "-v", "ON_ERROR_STOP=1"], input=sql, text=True)

        query("""CREATE TABLE medical_applicants(id integer PRIMARY KEY,ic_name text,citizen_id text,
          recruitment_type text,target_role text,ga_batch integer,motivation text,work_principle text,ic_phone text);
          CREATE TABLE user_rh(id integer PRIMARY KEY,full_name text,citizen_id text,unit_code text);
          CREATE TABLE ems2_interview_history_snapshots(applicant_id integer,reviewer_id integer,
            applicant_fingerprint text,reviewer_fingerprint text,source_data jsonb,is_current boolean DEFAULT true,
            captured_at timestamptz DEFAULT now(),PRIMARY KEY(applicant_id,reviewer_id));
          INSERT INTO medical_applicants(id,ic_name,citizen_id,recruitment_type) VALUES (11,'QA','C1','medical');
          INSERT INTO user_rh VALUES (12,'Reviewer','R1','roxwood');""")
        source, target = self.fixture()
        rows, _ = sync.plan(source, target)
        self.assertIn("verified=1", sync.apply(query, rows))
        self.assertEqual(sync.snapshot_status(rows, sync.stored_snapshots(query))["matching"], 1)
        self.assertIn("verified=1", sync.apply(query, rows))
        query("UPDATE user_rh SET citizen_id='OTHER' WHERE id=12;")
        self.assertIn("verified=0", sync.apply(query, rows))
        self.assertEqual(query("SELECT is_current FROM ems2_interview_history_snapshots;").strip(), "f")
        self.assertEqual(sync.snapshot_status(rows, sync.stored_snapshots(query))["missing"], 1)


if __name__ == "__main__":
    unittest.main()

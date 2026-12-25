import importlib.util
import os
from pathlib import Path
import subprocess
import unittest

ROOT = Path(__file__).resolve().parents[2]
spec = importlib.util.spec_from_file_location("archive", ROOT / "scripts/archive-ems2-dump-assistants.py")
archive = importlib.util.module_from_spec(spec)
spec.loader.exec_module(archive)
CONTAINER = os.environ.get("EMS2_QA_POSTGRES_CONTAINER", "")


@unittest.skipUnless(CONTAINER.startswith("ems2-qa-assistant-archive-"), "Dedicated QA container required")
class ArchivePostgresTests(unittest.TestCase):
    def query(self, sql, check=True):
        command = ["docker", "exec", "-i", CONTAINER, "sh", "-c",
                   'psql -X -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq']
        return subprocess.run(command, input=sql, text=True, capture_output=True, check=check)

    def test_import_and_verify_detect_changed_identity_without_writing(self):
        self.query("""CREATE TABLE medical_records(id integer PRIMARY KEY,record_code text,
            patient_name text,patient_citizen_id text,visibility_scope text);
            INSERT INTO medical_records VALUES (1,'R1','Patient','P1','standard');
            CREATE TABLE ems2_dump_assistant_archive(source_link_id integer PRIMARY KEY,
            source_record_id integer,source_user_id integer,medical_record_id integer,full_name text,
            citizen_id text,unit_code text,sort_order integer,source_created_at timestamp,
            record_identity_hash text,record_scope text);""")
        rows = [{"source_link_id": 3, "source_record_id": 1, "source_user_id": 2, "medical_record_id": 1,
                 "full_name": "Staff", "citizen_id": "C1", "unit_code": "roxwood", "sort_order": 1,
                 "source_created_at": None, "record_code": "R1", "patient_name": "Patient",
                 "patient_citizen_id": "P1", "record_scope": "standard"}]
        self.assertNotEqual(self.query(archive.archive_sql(rows), check=False).returncode, 0)
        self.query(archive.archive_sql(rows, apply=True))
        self.query(archive.archive_sql(rows))
        self.query("UPDATE ems2_dump_assistant_archive SET record_identity_hash='changed';")
        self.assertNotEqual(self.query(archive.archive_sql(rows), check=False).returncode, 0)
        self.assertEqual(self.query("SELECT record_identity_hash FROM ems2_dump_assistant_archive;").stdout.strip(), "changed")

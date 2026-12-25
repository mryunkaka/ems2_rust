#!/usr/bin/env python3
"""Verify assistant reconciliation across units in disposable PostgreSQL."""
import json
import os
from pathlib import Path
import secrets
import subprocess
import tempfile
import time
import uuid

name = "ems2-assistant-qa-" + uuid.uuid4().hex[:8]
env = {**os.environ, "POSTGRES_PASSWORD": secrets.token_hex(20)}


def query(sql):
    return subprocess.run(
        ["docker", "exec", "-i", name, "psql", "-U", "qa", "-d", "qa", "-Atq", "-v", "ON_ERROR_STOP=1"],
        input=sql, text=True, capture_output=True, check=True,
    ).stdout.strip()


try:
    subprocess.run(
        ["docker", "run", "--rm", "-d", "--name", name, "-e", "POSTGRES_PASSWORD",
         "-e", "POSTGRES_USER=qa", "-e", "POSTGRES_DB=qa", "postgres:18-alpine"],
        env=env, stdout=subprocess.DEVNULL, check=True,
    )
    for _ in range(60):
        if subprocess.run(["docker", "exec", name, "pg_isready", "-U", "qa", "-d", "qa"],
                          stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0:
            break
        time.sleep(1)
    else:
        raise RuntimeError("PostgreSQL tidak siap")
    query("""
        CREATE TABLE user_rh(id integer PRIMARY KEY, full_name text, citizen_id text, unit_code text);
        CREATE TABLE medical_records(id integer PRIMARY KEY, source_provider text, source_hospital text,
          remote_record_id text, record_code text, patient_name text, patient_citizen_id text,
          doctor_id integer, created_by integer, visibility_scope text,
          patient_dob date, patient_gender text, created_at timestamp);
        CREATE TABLE medical_record_assistants(id serial PRIMARY KEY, medical_record_id integer,
          assistant_user_id integer, sort_order integer, ems2_verified boolean NOT NULL DEFAULT false);
        CREATE TABLE medical_record_unlinked_assistants(id serial PRIMARY KEY, medical_record_id integer,
          full_name text, citizen_id text, sort_order integer);
        CREATE TABLE ems2_record_baseline_links(medical_record_id integer PRIMARY KEY,
          unit_code text, source_id bigint);
        INSERT INTO user_rh VALUES (1,'Doctor','D','roxwood'),(2,'Doctor','D','alta'),
          (3,'Medic','C','roxwood'),(4,'Medic','C','alta'),(5,'Unassigned','C',NULL);
        INSERT INTO medical_records (id,source_provider,source_hospital,remote_record_id,record_code,
          patient_name,patient_citizen_id,doctor_id,created_by,visibility_scope) VALUES
          (10,'medical_center','roxwood',NULL,'MR-1','Patient','P',1,NULL,'standard'),
          (20,'medical_center','alta',NULL,'MR-1','Patient','P',2,NULL,'standard');
    """)
    with tempfile.TemporaryDirectory() as tmp:
        fake = Path(tmp) / "php"
        fake.write_text("""#!/usr/bin/env python3
import json
print(json.dumps([{"id": 1, "record_code": "MR-1", "patient": ["Patient", "P"],
                   "team": [{"role": "Asisten Operasi", "name": "Medic", "citizen_id": "C"}]}]))
""")
        fake.chmod(0o755)
        runenv = {**env, "PATH": tmp + ":" + os.environ["PATH"], "EMS2_SOURCE_ROOT": tmp}
        base = ["python3", "scripts/reconcile-ems2-record-assistants.py", "--container", name]
        subprocess.run(base + ["--unit", "roxwood", "--check"], env=runenv, check=True, capture_output=True)
        assert query("SELECT count(*) FROM medical_record_assistants") == "0"
        subprocess.run(base + ["--unit", "alta", "--apply"], env=runenv, check=True, capture_output=True)
        assert query("SELECT medical_record_id || ':' || assistant_user_id FROM medical_record_assistants") == "20:4"
        query("DELETE FROM user_rh WHERE id=5")
        subprocess.run(base + ["--unit", "roxwood", "--apply"], env=runenv, check=True, capture_output=True)
        assert query("SELECT medical_record_id || ':' || assistant_user_id FROM medical_record_assistants") == "20:4\n10:3"
        subprocess.run(base + ["--apply"], env=runenv, check=True, capture_output=True)
        assert query("SELECT string_agg(medical_record_id || ':' || assistant_user_id, ',' ORDER BY medical_record_id) FROM medical_record_assistants") == "10:3,20:4"
        assert query("SELECT count(*) FROM medical_record_assistants WHERE ems2_verified") == "2"
        subprocess.run(base + ["--apply"], env=runenv, check=True, capture_output=True)
        assert query("SELECT count(*) FROM medical_record_assistants") == "2"
        query("""INSERT INTO medical_records (id,source_provider,source_hospital,remote_record_id,record_code,
          patient_name,patient_citizen_id,doctor_id,created_by,visibility_scope) VALUES
          (11,NULL,NULL,NULL,'MR-1','Patient','P',1,NULL,'standard');
          INSERT INTO ems2_record_baseline_links VALUES (11,'roxwood',1);""")
        subprocess.run(base + ["--unit", "roxwood", "--apply"], env=runenv, check=True, capture_output=True)
        assert query("SELECT assistant_user_id FROM medical_record_assistants WHERE medical_record_id=11") == "3"
        assert query("SELECT count(*) FROM medical_record_assistants WHERE medical_record_id=10") == "1"
        query("""INSERT INTO medical_records (id,source_provider,source_hospital,remote_record_id,record_code,
          patient_name,patient_citizen_id,doctor_id,visibility_scope,patient_dob,patient_gender,created_at)
          VALUES (30,'ems2','roxwood','30','MR-30','Patient','P30',1,'standard',
                  '1990-01-01','Male','2026-01-01 10:00:00')""")
        fake.write_text("""#!/usr/bin/env python3
import json
print(json.dumps([{"id": 30, "record_code": "MR-30", "patient": ["Patient", None, "1990-01-01", "Male"],
                   "created_at": "2026-01-01 10:00:00",
                   "team": [{"role": "Asisten Operasi", "name": "Medic", "citizen_id": "C"}]}]))
""")
        subprocess.run(base + ["--unit", "roxwood", "--check"], env=runenv, check=True, capture_output=True)
        assert query("SELECT count(*) FROM medical_record_assistants WHERE medical_record_id=30") == "0"
        query("UPDATE medical_records SET patient_gender='Other' WHERE id=30")
        subprocess.run(base + ["--unit", "roxwood", "--apply"], env=runenv, check=True, capture_output=True)
        assert query("SELECT count(*) FROM medical_record_assistants WHERE medical_record_id=30") == "0"
        query("UPDATE medical_records SET patient_gender='Male' WHERE id=30")
        subprocess.run(base + ["--unit", "roxwood", "--apply"], env=runenv, check=True, capture_output=True)
        assert query("SELECT assistant_user_id FROM medical_record_assistants WHERE medical_record_id=30") == "3"
    print("PASS: rollback, isolasi unit, identitas, tautan baseline, penanda, pengulangan")
finally:
    subprocess.run(["docker", "stop", name], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

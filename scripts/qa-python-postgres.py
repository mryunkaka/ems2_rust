#!/usr/bin/env python3
"""Run PostgreSQL-dependent synchronization tests in dedicated disposable containers."""
import argparse
import os
from pathlib import Path
import secrets
import subprocess
import tempfile
import time
import uuid


ROOT = Path(__file__).resolve().parents[1]
GROUPS = {
    "events": "test_event_sync_postgres.py",
    "announcements": "test_announcement_sync_postgres.py",
    "medical-integrations": "test_medical_integration_sync_postgres.py",
    "configuration": "test_configuration_sync_postgres.py",
    "leave": "test_leave_sync_postgres.py",
    "salary": "test_salary_sync_postgres.py",
    "cooperation": "test_cooperation_inputs_sync_postgres.py",
    "sales": "test_pharmacy_sales_sync_postgres.py",
    "private-import": "test_private_record_import.py",
    "private-reconcile": "test_private_record_reconcile.py",
    "record": "test_standard_record_import.py",
    "chat": "test_firebase_live_chat_import.py",
    "assistant-archive": "test_dump_assistant_archive_postgres.py",
}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--group", action="append", choices=GROUPS)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="ems2-python-postgres-qa-") as directory:
        return run_groups(args, Path(directory))


def run_groups(args, logs):
    failures = []
    for group, pattern in GROUPS.items():
        if args.group and group not in args.group:
            continue
        prefix = "private" if group.startswith("private-") else group
        name = f"ems2-qa-{prefix}-{uuid.uuid4().hex[:12]}"
        env = os.environ.copy()
        env.update(POSTGRES_PASSWORD=secrets.token_hex(24), EMS2_QA_POSTGRES_CONTAINER=name,
                   PYTHONDONTWRITEBYTECODE="1")
        try:
            subprocess.run(
                ["docker", "run", "--rm", "-d", "--name", name, "--tmpfs",
                 "/var/lib/postgresql:rw,size=512m", "-e", "POSTGRES_PASSWORD",
                 "-e", "POSTGRES_USER=qa", "-e", "POSTGRES_DB=ems2_qa", "postgres:18-alpine"],
                env=env, check=True, stdout=subprocess.DEVNULL,
            )
            for _ in range(60):
                if subprocess.run(["docker", "exec", name, "pg_isready", "-h", "127.0.0.1", "-U", "qa", "-d", "ems2_qa"],
                                  stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0:
                    break
                time.sleep(1)
            else:
                raise RuntimeError(f"PostgreSQL QA {group} tidak siap.")
            with (logs / f"{group}.log").open("w") as output:
                result = subprocess.run(
                    ["python3", "-m", "unittest", "discover", "-s", "scripts/tests", "-p", pattern],
                    cwd=ROOT, env=env, stdout=output, stderr=subprocess.STDOUT,
                )
            print(f"{group}: {result.returncode}", flush=True)
            if result.returncode:
                failures.append(group)
                print("\n".join((logs / f"{group}.log").read_text(errors="replace").splitlines()[-30:]), flush=True)
        finally:
            subprocess.run(["docker", "stop", name], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    print(f"Failures: {failures}. Temporary QA logs are removed on exit.", flush=True)
    return bool(failures)


if __name__ == "__main__":
    raise SystemExit(main())

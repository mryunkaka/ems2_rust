#!/usr/bin/env python3
"""Exercise AI queue deferral using the release worker and disposable PostgreSQL."""
import os
from pathlib import Path
import secrets
import subprocess
import time
import uuid

ROOT = Path(__file__).resolve().parents[1]
BINARY = ROOT / "target/release/ems2-rust"


def main():
    name = "ems2-ai-worker-qa-" + uuid.uuid4().hex[:10]
    password = secrets.token_hex(24)
    env = os.environ.copy()
    env.update(POSTGRES_PASSWORD=password, APP_ENV="testing", APP_DEBUG="false",
               DB_CONNECTION="postgres", QUEUE_CONNECTION="database")

    def run(args, **kwargs):
        return subprocess.run(args, cwd=ROOT, env=env, check=True, text=True,
                              capture_output=True, timeout=180, **kwargs)

    def sql(statement):
        return run(["docker", "exec", name, "psql", "-U", "qa", "-d", "ems2_qa",
                    "-v", "ON_ERROR_STOP=1", "-Atc", statement]).stdout.strip()

    try:
        run(["docker", "run", "--rm", "-d", "--name", name, "-e", "POSTGRES_PASSWORD",
             "-e", "POSTGRES_USER=qa", "-e", "POSTGRES_DB=ems2_qa",
             "-p", "127.0.0.1::5432", "postgres:18-alpine"])
        for _ in range(60):
            ready = subprocess.run(["docker", "exec", name, "pg_isready", "-U", "qa", "-d", "ems2_qa"],
                                   capture_output=True).returncode == 0
            if ready:
                break
            time.sleep(1)
        else:
            raise RuntimeError("PostgreSQL QA belum siap.")
        port = run(["docker", "port", name, "5432/tcp"]).stdout.strip().rsplit(":", 1)[1]
        env["DATABASE_URL"] = f"postgres://qa:{password}@127.0.0.1:{port}/ems2_qa"
        run([str(BINARY), "migrate", "--force"])
        sql("""INSERT INTO system_ai_settings (provider,ai_max_concurrent_requests) VALUES ('gemini',1);
            INSERT INTO system_ai_request_queue
              (job_type,requester_id,feature_label,references_json,dedupe_key,status,lease_expires_at)
            VALUES ('roxy_chat',999999,'QA','{}','qa-running','running',CURRENT_TIMESTAMP+INTERVAL '10 minutes');
            INSERT INTO system_ai_request_queue
              (job_type,requester_id,feature_label,references_json,dedupe_key,queued_at)
            VALUES ('ai_connection_test',999999,'QA','{}','qa-waiting',CURRENT_TIMESTAMP-INTERVAL '3 minutes');""")
        run([str(BINARY), "roxy:recover-queue"])
        worker = [str(BINARY), "queue:work", "database", "--queue=interviews", "--max-jobs=1", "--sleep=1"]
        run(worker)
        assert sql("SELECT status FROM system_ai_request_queue WHERE dedupe_key='qa-waiting'") == "queued"
        assert sql("SELECT count(*) FROM jobs WHERE queue='interviews' AND attempts>0") == "1"
        sql("UPDATE system_ai_request_queue SET status='completed' WHERE dedupe_key='qa-running'")
        time.sleep(6)
        run(worker)
        assert sql("SELECT status FROM system_ai_request_queue WHERE dedupe_key='qa-waiting'") == "failed"
        assert sql("SELECT count(*) FROM jobs WHERE queue='interviews'") == "0"
        print("Lulus: worker menunda job saat penuh dan memprosesnya setelah slot tersedia.")
    finally:
        subprocess.run(["docker", "stop", name], capture_output=True)


if __name__ == "__main__":
    main()

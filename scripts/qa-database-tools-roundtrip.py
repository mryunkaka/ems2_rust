#!/usr/bin/env python3
"""Exercise SQL backup and restore against a disposable PostgreSQL container."""
import base64
import os
from pathlib import Path
import secrets
import socket
import subprocess
import tempfile
import time
from urllib.parse import unquote
import uuid

import requests

ROOT = Path(__file__).resolve().parents[1]


def run(args, **kwargs):
    return subprocess.run(args, check=True, capture_output=True, **kwargs)


def main():
    name = "ems2-db-tools-qa-" + uuid.uuid4().hex[:12]
    server = None
    try:
        run(["docker", "run", "--rm", "-d", "--name", name,
             "-e", "POSTGRES_USER=qa", "-e", "POSTGRES_PASSWORD=qa-only",
             "-e", "POSTGRES_DB=qa", "-p", "127.0.0.1::5432", "postgres:18-alpine"])
        for _ in range(60):
            if subprocess.run(["docker", "exec", name, "pg_isready", "-h", "127.0.0.1", "-U", "qa", "-d", "qa"],
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0:
                break
            time.sleep(1)
        else:
            raise RuntimeError("QA PostgreSQL did not start")
        pg_port = run(["docker", "port", name, "5432/tcp"], text=True).stdout.strip().rsplit(":", 1)[1]
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            port = sock.getsockname()[1]
        base = f"http://127.0.0.1:{port}"
        env = os.environ.copy()
        env.update(APP_ENV="testing", APP_DEBUG="false", APP_URL=base,
                   APP_KEY="base64:" + base64.b64encode(secrets.token_bytes(32)).decode(),
                   DATABASE_URL=f"postgres://qa:qa-only@127.0.0.1:{pg_port}/qa",
                   DB_CONNECTION="postgres", SERVER_HOST="127.0.0.1", SERVER_PORT=str(port),
                   SESSION_DRIVER="database", CACHE_STORE="database", QUEUE_CONNECTION="database",
                   EMS_DATABASE_CONTAINER=name, EMS_DATABASE_BACKUP_KEY=secrets.token_hex(32))
        binary = ROOT / "target/release/ems2-rust"
        def sql(statement):
            return run(["docker", "exec", "-i", name, "psql", "-qAt", "-U", "qa", "-d", "qa",
                        "-v", "ON_ERROR_STOP=1"], input=statement, text=True).stdout.strip()
        with tempfile.TemporaryDirectory(prefix="ems2-db-tools-qa-") as temporary:
            work = Path(temporary)
            (work / "public").symlink_to(ROOT / "public", target_is_directory=True)
            (work / "resources").symlink_to(ROOT / "resources", target_is_directory=True)
            (work / "storage/logs").mkdir(parents=True)
            run([str(binary), "migrate", "--force"], cwd=work, env=env)
            sql("""CREATE EXTENSION pgcrypto;
                INSERT INTO user_rh(full_name,pin,is_active,is_verified,role,unit_code,position,tanggal_lahir_ic,file_kontrak_kerja,no_hp_ic)
                VALUES ('Programmer Roxwood',crypt('1234',gen_salt('bf')),1,1,'Director','roxwood','general_practitioner','1998-04-28','qa/contract.png','before');""")
            with (work / "storage/logs/server.log").open("wb") as log:
                server = subprocess.Popen([str(binary)], cwd=work, env=env, stdout=log, stderr=log)
                for _ in range(60):
                    if server.poll() is not None:
                        raise RuntimeError("QA server stopped")
                    try:
                        if requests.get(base + "/login", timeout=2).status_code == 200:
                            break
                    except requests.RequestException:
                        pass
                    time.sleep(1)
                else:
                    raise RuntimeError("QA server did not start")
                with requests.Session() as session:
                    session.get(base + "/login", timeout=10).raise_for_status()
                    def headers():
                        return {"X-XSRF-TOKEN": unquote(session.cookies.get("XSRF-TOKEN", "")),
                                "X-Requested-With": "XMLHttpRequest", "Accept": "application/json"}
                    login = session.post(base + "/login", json={"full_name": "Programmer Roxwood", "pin": "1234"},
                                         headers=headers(), allow_redirects=False, timeout=20)
                    if login.status_code not in (302, 303):
                        raise RuntimeError(f"QA login failed: {login.status_code}")
                    page = session.get(base + "/dashboard/database-tools", timeout=20)
                    if page.status_code != 200:
                        raise RuntimeError(f"QA database tools denied: {page.status_code}")
                    export = session.get(base + "/dashboard/database-tools/export-sql", timeout=60)
                    if export.status_code != 200 or not export.content.startswith(b"-- EMS2PGSQL1 "):
                        raise RuntimeError(f"SQL export failed: {export.status_code}")
                    archive = export.content
                    if b"CREATE TABLE" not in archive:
                        raise RuntimeError("SQL export has no table definitions")
                    sql("UPDATE user_rh SET no_hp_ic='after' WHERE full_name='Programmer Roxwood';")
                    damaged = archive[:-1] + bytes([archive[-1] ^ 1])
                    reject = session.post(base + "/dashboard/database-tools/restore",
                        headers=headers(), data={"confirmation": "GANTI DATABASE", "pin": "1234"},
                        files={"file": ("damaged.sql", damaged, "application/sql")}, timeout=60, allow_redirects=False)
                    if reject.status_code not in (422, 302, 303) or sql("SELECT no_hp_ic FROM user_rh WHERE full_name='Programmer Roxwood';") != "after":
                        raise RuntimeError("Tampered SQL was not safely rejected")
                    restored = session.post(base + "/dashboard/database-tools/restore",
                        headers=headers(), data={"confirmation": "GANTI DATABASE", "pin": "1234"},
                        files={"file": ("backup.sql", archive, "application/sql")}, timeout=120, allow_redirects=False)
                    if restored.status_code not in (302, 303) or sql("SELECT no_hp_ic FROM user_rh WHERE full_name='Programmer Roxwood';") != "before":
                        raise RuntimeError(f"SQL restore failed: {restored.status_code}")
                    print("Isolated SQL export, tamper rejection and restore round-trip passed.")
                server.terminate()
                server.wait(timeout=15)
                server = None
    finally:
        if server is not None and server.poll() is None:
            server.terminate()
            server.wait(timeout=15)
        subprocess.run(["docker", "stop", name], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


if __name__ == "__main__":
    main()

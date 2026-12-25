#!/usr/bin/env python3
"""Build, migrate and restart EMS2 Rust with a private deployment history."""
import fcntl
import json
import os
from pathlib import Path
import subprocess
import sys
import time
from datetime import datetime, timezone
from urllib.error import URLError
from urllib.request import urlopen

ROOT = Path(__file__).resolve().parents[1]
DIRECTORY = ROOT / "storage/app/private/deployment-monitor"
STATUS = DIRECTORY / "status.json"


def timestamp():
    return datetime.now(timezone.utc).isoformat(timespec="seconds")


def git(*args):
    result = subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True)
    return result.stdout.strip() if result.returncode == 0 else ""


def save(state):
    temporary = STATUS.with_suffix(".tmp")
    with open(temporary, "w", encoding="utf-8") as stream:
        os.chmod(temporary, 0o600)
        json.dump(state, stream, ensure_ascii=False)
        stream.flush()
        os.fsync(stream.fileno())
    os.replace(temporary, STATUS)


CONFIG = Path.home() / ".config/ems2-rust"
DUAL = (CONFIG / "alta.env").exists() or (CONFIG / "roxwood.env").exists()


def health():
    ports = (8082, 18082, 18083, 18084, 18085) if DUAL else (8082,)
    for _ in range(30):
        try:
            for port in ports:
                with urlopen(f"http://127.0.0.1:{port}/login", timeout=3) as response:
                    expected = "alta" if port in (18083, 18085) else "roxwood"
                    if response.status != 200 or (DUAL and f'"hospital":"{expected}"'.encode() not in response.read()):
                        break
            else:
                return True
        except (OSError, URLError):
            pass
        time.sleep(1)
    return False


def main():
    DIRECTORY.mkdir(parents=True, exist_ok=True, mode=0o700)
    with open(DIRECTORY / "deploy.lock", "a", encoding="utf-8") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            print("Deployment lain sedang berjalan.", file=sys.stderr)
            return 1
        try:
            previous = json.loads(STATUS.read_text(encoding="utf-8"))
            events = previous.get("events", []) if isinstance(previous, dict) else []
        except (OSError, ValueError):
            events = []
        state = {"result": "running", "timestamp": timestamp(), "branch": git("branch", "--show-current") or "detached",
                 "commit": git("rev-parse", "HEAD"), "dirty": bool(git("status", "--porcelain")),
                 "detail": "Deployment dimulai.", "events": events if isinstance(events, list) else []}

        def record(result, detail):
            state.update(result=result, timestamp=timestamp(), detail=detail)
            state["events"] = (state["events"] + [{"timestamp": state["timestamp"], "result": result, "detail": detail}])[-40:]
            save(state)
            print(detail, flush=True)

        record("running", "Deployment dimulai.")
        env = os.environ.copy()
        env.update(APP_ENV="production", APP_DEBUG="false")
        steps = [
            ("Build frontend", ["npm", "run", "build"]),
            ("Build Rust", ["cargo", "build", "--release"]),
            ("Migrasi PostgreSQL", ["target/release/ems2-rust", "migrate", "--force"]),
        ]
        services = ["ems2-rust.service", "ems2-rust-interview-worker.service"]
        if DUAL:
            try:
                alta_url = (CONFIG / "alta-migrate.url").read_text().strip()
            except OSError:
                record("failed", "Konfigurasi migrasi Alta belum tersedia.")
                return 1
            if not alta_url.startswith("postgres://ems_alta_owner:"):
                record("failed", "Role migrasi Alta tidak sesuai.")
                return 1
            steps.append(("Migrasi Alta", ["target/release/ems2-rust", "migrate", "--force"]))
            steps.append(("Restart web cadangan", ["systemctl", "--user", "restart",
                                                   "ems2-roxwood-standby", "ems2-alta-standby"]))
            services.extend(["ems2-alta.service", "ems2-alta-worker.service"])
        steps.append(("Restart layanan dan worker", ["systemctl", "--user", "restart", *services]))
        for label, command in steps:
            record("running", label + " dimulai.")
            try:
                step_env = env
                if label == "Migrasi Alta":
                    step_env = dict(env, DATABASE_URL=alta_url, EMS_HOSPITAL="alta")
                result = subprocess.run(command, cwd=ROOT, env=step_env)
            except OSError as error:
                record("failed", label + " gagal dijalankan (" + type(error).__name__ + ").")
                return 1
            if result.returncode:
                record("failed", label + " gagal, kode keluar " + str(result.returncode) + ".")
                return result.returncode if result.returncode > 0 else 1
            if label == "Restart web cadangan" and not health():
                record("failed", "Web cadangan belum siap. Layanan utama tetap berjalan.")
                return 1
            record("running", label + " berhasil.")
        if not health():
            record("failed", "Pemeriksaan login lokal gagal setelah restart.")
            return 1
        try:
            cleanup = subprocess.run(
                [sys.executable, "scripts/prune-ems2-build-assets.py", "--apply"],
                cwd=ROOT, env={**env, "PYTHONDONTWRITEBYTECODE": "1"},
            )
            if cleanup.returncode:
                record("running", "Pembersihan aset lama gagal, kode " + str(cleanup.returncode) + ".")
        except OSError:
            record("running", "Pembersihan aset lama tidak dapat dijalankan.")
        record("success", "Deployment berhasil. Login lokal merespons HTTP 200.")
        return 0


if __name__ == "__main__":
    sys.exit(main())

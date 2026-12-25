#!/usr/bin/env python3
"""Run Rust HTTP tests sequentially against a disposable PostgreSQL container."""
import argparse
import os
from pathlib import Path
import secrets
import shutil
import subprocess
import tempfile
import time
import uuid


ROOT = Path(__file__).resolve().parents[1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", action="append", help="Rust integration test target; repeatable")
    parser.add_argument("--cleanup", action="store_true", help="Compatibility flag; QA build cleanup is always enabled")
    parser.add_argument("--keep-logs", action="store_true", help=argparse.SUPPRESS)
    parser.add_argument("--source-root", type=Path,
                        help="Also run the ignored navigation matrix and compare it with the EMS2 PHP source")
    args = parser.parse_args()
    if args.source_root and not (args.source_root / "partials/sidebar.php").is_file():
        parser.error("EMS2 source root must contain partials/sidebar.php")
    available = {p.stem for p in (ROOT / "tests").glob("*.rs")}
    targets = sorted(set(args.target) if args.target else available)
    if not set(targets) <= available:
        parser.error("Unknown integration test target")

    logs = Path(tempfile.mkdtemp(prefix="ems2-rust-qa-"))
    name = "ems2-qa-" + uuid.uuid4().hex[:12]
    env = os.environ.copy()
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    build_cache = tempfile.TemporaryDirectory(prefix=".ems2-qa-build-", dir=ROOT.parent)
    env.update(
        CARGO_BUILD_BUILD_DIR=str(Path(build_cache.name) / "build"),
        CARGO_TARGET_DIR=str(Path(build_cache.name) / "target"),
        CARGO_INCREMENTAL="0",
    )
    password = secrets.token_hex(24)
    env.update(POSTGRES_PASSWORD=password, CARGO_BUILD_JOBS="2", DB_CONNECTION="postgres")
    failures = []
    print(f"Logs: {logs}", flush=True)
    try:
        subprocess.run(
            ["docker", "run", "--rm", "-d", "--name", name, "--tmpfs", "/var/lib/postgresql:rw,size=1g", "-e", "POSTGRES_PASSWORD",
             "-e", "POSTGRES_USER=qa", "-e", "POSTGRES_DB=ems2_qa",
             "-p", "127.0.0.1::5432", "postgres:18-alpine"],
            env=env, check=True, stdout=subprocess.DEVNULL,
        )
        for _ in range(60):
            if subprocess.run(["docker", "exec", name, "pg_isready", "-h", "127.0.0.1", "-U", "qa", "-d", "ems2_qa"],
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0:
                break
            time.sleep(1)
        else:
            raise RuntimeError("PostgreSQL QA tidak siap.")
        port = subprocess.check_output(["docker", "port", name, "5432/tcp"], text=True).strip().rsplit(":", 1)[1]
        env["DATABASE_URL"] = f"postgres://qa:{password}@127.0.0.1:{port}/ems2_qa"
        for target in targets:
            log = logs / f"{target}.log"
            with log.open("w") as output:
                result = subprocess.run(
                    ["cargo", "test", "--test", target, "--", "--test-threads=2"],
                    cwd=ROOT, env=env, stdout=output, stderr=subprocess.STDOUT,
                )
            print(f"{target}: {result.returncode}", flush=True)
            if result.returncode:
                failures.append(target)
        if args.source_root:
            matrix = logs / "navigation-matrix-parity.log"
            with matrix.open("w") as output:
                result = subprocess.run(
                    ["cargo", "test", "--test", "navigation_matrix", "--", "--ignored", "--nocapture"],
                    cwd=ROOT, env=env, stdout=output, stderr=subprocess.STDOUT,
                )
            if result.returncode == 0:
                with (logs / "navigation-source-parity.log").open("w") as output:
                    result = subprocess.run(
                        ["python3", str(ROOT / "scripts/audit-ems2-navigation.py"),
                         "--source-root", str(args.source_root.resolve()), "--rust-log", str(matrix)],
                        cwd=ROOT, env=env, stdout=output, stderr=subprocess.STDOUT,
                    )
            print(f"navigation_source_parity: {result.returncode}", flush=True)
            if result.returncode:
                failures.append("navigation_source_parity")
    finally:
        try:
            subprocess.run(["docker", "stop", name], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        finally:
            build_cache.cleanup()
            try:
                for log in sorted(logs.glob("*.log")):
                    if log.stem in failures or (failures and log.stem.startswith("navigation-")):
                        print(f"{log.name}:\n" + "\n".join(log.read_text(errors="replace").splitlines()[-30:]), flush=True)
            finally:
                shutil.rmtree(logs)
                print("Temporary QA logs and build cache removed.", flush=True)
    print(f"Failures: {failures}", flush=True)
    return bool(failures)


if __name__ == "__main__":
    raise SystemExit(main())

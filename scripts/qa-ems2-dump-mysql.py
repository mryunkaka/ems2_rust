#!/usr/bin/env python3
"""Verify the dump row counter against an isolated local MySQL instance."""
import argparse
import importlib.util
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import time


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("dump", type=Path)
    parser.add_argument("--audit-assistants", action="store_true")
    parser.add_argument("--skip-index-build", action="store_true", help="Load tables and rows only for faster identity audits")
    parser.add_argument("--inspect-assistants", action="store_true", help="Inspect unmatched archive identity evidence without writes")
    parser.add_argument("--verify-assistants", action="store_true", help="Verify the stored PostgreSQL archive against every dump link")
    parser.add_argument("--archive-assistants", action="store_true", help="Apply the original assistant archive to PostgreSQL")
    parser.add_argument("--container", default="ems2-rust-postgres")
    args = parser.parse_args()
    spec = importlib.util.spec_from_file_location("counter", Path(__file__).with_name("audit-ems2-dump-row-counts.py"))
    counter = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(counter)
    with args.dump.open(encoding="utf-8") as source:
        expected = counter.dump_counts(source)
    if not expected:
        raise RuntimeError("No dump rows found")
    with tempfile.TemporaryDirectory(prefix="ems2-mysql-qa-") as directory:
        root = Path(directory)
        data = root / "data"
        socket = str(root / "mysql.sock")
        server_args = ["mysqld", "--no-defaults", f"--datadir={data}",
                       "--secure-file-priv=NULL", "--local-infile=0", "--skip-log-bin"]
        subprocess.run(server_args + ["--initialize-insecure", f"--log-error={root / 'init.log'}"],
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=True)
        with (root / "server.log").open("wb") as log:
            server = subprocess.Popen(server_args + ["--skip-networking", f"--socket={socket}",
                                      f"--pid-file={root / 'mysql.pid'}"], stdout=log, stderr=log)
            client = ["mysql", "--no-defaults", "--binary-mode", "--local-infile=0",
                      f"--socket={socket}", "-uroot", "--batch", "--skip-column-names"]
            try:
                for _ in range(90):
                    if server.poll() is not None:
                        raise RuntimeError("Isolated MySQL exited during startup")
                    if subprocess.run(client + ["-e", "SELECT 1"], stdout=subprocess.DEVNULL,
                                      stderr=subprocess.DEVNULL).returncode == 0:
                        break
                    time.sleep(1)
                else:
                    raise RuntimeError("Isolated MySQL startup timed out")
                subprocess.run(client + ["-e", "CREATE DATABASE ems2_dump_qa CHARACTER SET utf8mb4"],
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=True)
                with args.dump.open("rb") as dump, tempfile.TemporaryFile() as partial:
                    if args.skip_index_build:
                        for line in dump:
                            if line.startswith(b"-- Indexes for dumped tables"):
                                break
                            partial.write(line)
                        else:
                            raise RuntimeError("Dump index section not found")
                        partial.seek(0)
                    result = subprocess.run(client + ["ems2_dump_qa"],
                                            stdin=partial if args.skip_index_build else dump, capture_output=True)
                if result.returncode:
                    code = re.search(rb"ERROR (\d+)", result.stderr)
                    raise RuntimeError("Isolated import failed, MySQL error " + (code[1].decode() if code else "unknown"))
                selects = [f"SELECT JSON_OBJECT('table','{table}','count',COUNT(*)) FROM `{table}`"
                           for table in sorted(expected) if re.fullmatch(r"[a-zA-Z0-9_]+", table)]
                sql = " UNION ALL ".join(selects)
                output = subprocess.check_output(client + ["ems2_dump_qa", "-e", sql], text=True)
                actual = {row["table"]: row["count"] for row in map(json.loads, output.splitlines())}
                differences = [table for table in expected if actual.get(table) != expected[table]]
                print(json.dumps({"tables": len(expected), "rows": sum(expected.values()),
                                  "count_differences": differences}, indent=2))
                if args.audit_assistants:
                    command = ["python3", str(Path(__file__).with_name("audit-ems2-dump-assistant-links.py")), "--diagnostics",
                               "--mysql-socket", socket]
                    if os.environ.get("EMS2_SOURCE_ROOT"):
                        command.extend(["--source-root", os.environ["EMS2_SOURCE_ROOT"]])
                    subprocess.run(command, check=True)
                if args.inspect_assistants:
                    subprocess.run(["python3", str(Path(__file__).with_name("archive-ems2-dump-assistants.py")),
                                    "--mysql-socket", socket, "--container", args.container, "--inspect"], check=True)
                if args.verify_assistants:
                    subprocess.run(["python3", str(Path(__file__).with_name("archive-ems2-dump-assistants.py")),
                                    "--mysql-socket", socket, "--container", args.container, "--verify"], check=True)
                if args.archive_assistants:
                    subprocess.run(["python3", str(Path(__file__).with_name("archive-ems2-dump-assistants.py")),
                                    "--mysql-socket", socket, "--container", args.container, "--apply"], check=True)
                return int(bool(differences))
            finally:
                server.terminate()
                try:
                    server.wait(timeout=30)
                except subprocess.TimeoutExpired:
                    server.kill()
                    server.wait()


if __name__ == "__main__":
    raise SystemExit(main())

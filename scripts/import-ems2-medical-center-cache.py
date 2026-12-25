#!/usr/bin/env python3
"""Verify the EMS2 live list against its local cache and import missing records."""
import argparse
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import urllib.parse

import requests

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("ems2_parser", ROOT / "scripts/fetch-ems2-medical-record-snapshots.py")
parser = importlib.util.module_from_spec(spec)
spec.loader.exec_module(parser)


def walk(node):
    if isinstance(node, parser.Node):
        yield node
        for child in node.children:
            yield from walk(child)


def live_identities(name, pin):
    base = "https://ems2.saijaan.my.id"
    session = requests.Session()
    session.get(base + "/auth/login.php", timeout=30).raise_for_status()
    session.post(base + "/auth/login_process.php", data={
        "full_name": name, "pin": pin, "login_unit": "roxwood", "force_login": "1"
    }, timeout=30).raise_for_status()
    response = session.get(base + "/dashboard/medical_center_records_list.php", timeout=45)
    response.raise_for_status()
    table = next((n for n in walk(parser.parse(response.text))
                  if n.attrs.get("id") == "medicalCenterRecordsTable"), None)
    if table is None:
        raise RuntimeError("Daftar sumber tidak tersedia.")
    identities = {}
    for row in walk(table):
        if row.tag != "tr":
            continue
        cells = [c.text().strip() for c in row.children if isinstance(c, parser.Node) and c.tag == "td"]
        if len(cells) >= 11:
            identities[cells[1]] = (cells[2], cells[3])
    return identities


def backup_database():
    url = next(line.split("=", 1)[1].strip().strip("\"'") for line in (ROOT / ".env").read_text().splitlines()
               if line.startswith("DATABASE_URL="))
    parsed = urllib.parse.urlparse(url)
    directory = Path.home() / ".local/share/ems2-rust-backups"
    directory.mkdir(mode=0o700, parents=True, exist_ok=True)
    import datetime
    path = directory / ("medical-center-cache-" + datetime.datetime.now(datetime.timezone.utc).strftime("%Y%m%dT%H%M%S%f") + ".dump")
    with os.fdopen(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "wb") as output:
        subprocess.run(["docker", "exec", "ems2-rust-postgres", "pg_dump", "-Fc",
                        "-U", urllib.parse.unquote(parsed.username), "-d", parsed.path[1:]],
                       stdout=output, check=True)
    with path.open("rb") as backup:
        subprocess.run(["docker", "exec", "-i", "ems2-rust-postgres", "pg_restore", "-l"],
                       stdin=backup, stdout=subprocess.DEVNULL, check=True)
    return path


def main():
    cli = argparse.ArgumentParser()
    cli.add_argument("--source-root", required=True)
    cli.add_argument("--apply", action="store_true")
    args = cli.parse_args()
    identities = live_identities(os.environ["EMS2_SOURCE_NAME"], os.environ["EMS2_SOURCE_PIN"])
    exported = subprocess.run(["php", str(ROOT / "scripts/export-ems2-medical-center-cache.php"),
                               args.source_root], capture_output=True, text=True, check=True)
    records = json.loads(exported.stdout)
    if not identities or not records:
        raise RuntimeError("Sumber kosong. Impor dibatalkan.")
    verified = []
    for record in records:
        payload = record.get("payload") or {}
        if (str(payload.get("hospital", "")).lower() == "roxwood"
                and identities.get(str(payload.get("id"))) == (record["record_code"], record["patient_name"])
                and payload.get("nama_pasien") == record["patient_name"]):
            verified.append(record)
    if len(verified) != len(records):
        raise RuntimeError("Identitas cache berbeda dari daftar live. Impor dibatalkan.")
    binary = ROOT / "target/release/ems2-rust"
    command = [str(binary), "import:medical-center-cache", "--complete"]
    data = json.dumps(verified, ensure_ascii=False)
    if args.apply:
        if len(verified) != len(identities):
            raise RuntimeError("Daftar live dan cache lokal berbeda. Sinkronisasi lengkap dibatalkan.")
        dry = subprocess.run(command, input=data, text=True, capture_output=True, cwd=ROOT, check=True)
        print((dry.stdout + dry.stderr).strip())
        print("Cadangan:", backup_database())
    result = subprocess.run(command + (["--apply"] if args.apply else []), input=data, text=True, capture_output=True, cwd=ROOT, check=True)
    print((result.stdout + result.stderr).strip())


if __name__ == "__main__":
    main()

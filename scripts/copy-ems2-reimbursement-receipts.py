#!/usr/bin/env python3
"""Copy existing EMS2 reimbursement receipts to private storage and relink matching rows."""
import argparse
from collections import Counter
import hashlib
import json
import os
import re
import subprocess
import tempfile
from pathlib import Path
from urllib.parse import parse_qs, urlencode, urlsplit

import requests

BASE = "https://ems2.saijaan.my.id"
LIMIT = 10 * 1024 * 1024
PSQL = 'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'


def database(sql):
    return subprocess.run(["docker", "exec", "-i", "ems2-rust-postgres", "sh", "-c", PSQL],
                          input=sql, text=True, capture_output=True, check=True).stdout


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    rows = json.loads(database("""SELECT COALESCE(json_agg(t),'[]') FROM (
        SELECT id, receipt_file FROM reimbursements WHERE receipt_file LIKE 'storage/reimbursements/%'
        ORDER BY id) t;"""))
    print("Legacy receipt rows:", len(rows))
    if not args.apply or not rows:
        return
    session = requests.Session()
    session.get(BASE + "/auth/login.php", timeout=30).raise_for_status()
    response = session.post(BASE + "/auth/login_process.php", data={
        "full_name": os.environ["EMS2_SOURCE_NAME"], "pin": os.environ["EMS2_SOURCE_PIN"],
        "login_unit": "roxwood"}, timeout=30, allow_redirects=False)
    location = urlsplit(response.headers.get("Location", ""))
    if parse_qs(location.query).get("confirm"):
        response = session.post(BASE + "/auth/login_process.php", data={"force_login": "1"},
                                timeout=30, allow_redirects=False)
        location = urlsplit(response.headers.get("Location", ""))
    if response.status_code not in (302, 303) or "login.php" in location.path:
        raise RuntimeError("Source login unavailable or requires confirmation")
    root = Path("storage/app/private/reimbursement-receipts")
    root.mkdir(parents=True, exist_ok=True, mode=0o700)
    changes = []
    failures = Counter()
    for row in rows:
        path = row["receipt_file"]
        if not re.fullmatch(r"storage/reimbursements/[A-Za-z0-9_-]+/receipt\.(?:jpg|jpeg|png)", path, re.I):
            failures["invalid_path"] += 1
            continue
        try:
            with session.get(BASE + "/ajax/secure_file.php?" + urlencode({"path": path}),
                             timeout=30, allow_redirects=False, stream=True) as response:
                if response.status_code != 200:
                    failures["http_" + str(response.status_code)] += 1
                    continue
                data = bytearray()
                for chunk in response.iter_content(65536):
                    data.extend(chunk)
                    if len(data) > LIMIT:
                        break
            if len(data) > LIMIT:
                failures["too_large"] += 1
                continue
            ext = "jpg" if data.startswith(b"\xff\xd8\xff") else "png" if data.startswith(b"\x89PNG\r\n\x1a\n") else None
            if not ext:
                failures["invalid_file"] += 1
                continue
            digest = hashlib.sha256(data).hexdigest()
            target = root / (digest + "." + ext)
            if not target.exists():
                with tempfile.NamedTemporaryFile(dir=root, delete=False) as temp:
                    temp.write(data)
                    temporary = temp.name
                os.replace(temporary, target)
            changes.append({"id": int(row["id"]), "old": path, "new": "reimbursement-receipts/" + target.name})
        except (requests.RequestException, OSError):
            failures["request_failed"] += 1
    if changes:
        backup = Path.home() / ".local/share/ems2-rust-backups"
        backup.mkdir(parents=True, exist_ok=True, mode=0o700)
        with tempfile.NamedTemporaryFile(mode="w", dir=backup, prefix="reimbursement-receipts-", suffix=".json", delete=False) as file:
            json.dump(changes, file)
        statements = ["BEGIN;"]
        for change in changes:
            old_hash = hashlib.md5(change["old"].encode()).hexdigest()
            statements.append(f"UPDATE reimbursements SET receipt_file='{change['new']}' "
                              f"WHERE id={change['id']} AND md5(receipt_file)='{old_hash}';")
        statements.append("COMMIT;")
        database("\n".join(statements))
    print("Copied:", len(changes), "Failures:", dict(failures))


if __name__ == "__main__":
    main()

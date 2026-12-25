#!/usr/bin/env python3
"""Check or restore referenced EMS2 restaurant KTP files into private storage."""
import argparse
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile

import requests

BASE = "https://ems2.saijaan.my.id"
LIMIT = 10 * 1024 * 1024
PATH = re.compile(r"storage/restaurant_ktp/[A-Za-z0-9_-]+\.(?:jpg|jpeg|png)", re.I)


def database(sql):
    return subprocess.run(
        ["docker", "exec", "-i", "ems2-rust-postgres", "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=sql, text=True, capture_output=True, check=True,
    ).stdout


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--apply", action="store_true")
    parser.add_argument("--force-login", action="store_true")
    args = parser.parse_args()
    name, pin = os.environ["EMS2_SOURCE_NAME"], os.environ["EMS2_SOURCE_PIN"]
    rows = json.loads(database("""SELECT COALESCE(json_agg(t),'[]') FROM (
        SELECT id, ktp_file FROM restaurant_consumptions
        WHERE ktp_file LIKE 'storage/restaurant_ktp/%' ORDER BY id) t;"""))
    session = requests.Session()
    session.get(BASE + "/auth/login.php", timeout=30).raise_for_status()
    login = session.post(BASE + "/auth/login_process.php", data={
        "full_name": name, "pin": pin, "login_unit": "roxwood",
        "force_login": "1" if args.force_login else "0",
    }, timeout=30, allow_redirects=False)
    if login.status_code != 302 or "/dashboard/" not in login.headers.get("Location", ""):
        raise SystemExit("Login sumber gagal.")
    root = Path("storage/app/private/restaurant-ktp")
    if args.apply:
        root.mkdir(parents=True, exist_ok=True, mode=0o700)
    counts, changes = Counter(), []
    for row in rows:
        path = row["ktp_file"]
        if not PATH.fullmatch(path):
            counts["invalid_path"] += 1
            continue
        try:
            with session.get(BASE + "/ajax/secure_file.php", params={"path": path},
                             timeout=30, allow_redirects=False, stream=True) as response:
                if response.status_code in (401, 403):
                    raise SystemExit("Sesi atau izin file sumber ditolak; perubahan database dibatalkan.")
                if response.status_code != 200:
                    counts["http_" + str(response.status_code)] += 1
                    continue
                data = bytearray()
                for chunk in response.iter_content(65536):
                    data.extend(chunk)
                    if len(data) > LIMIT:
                        break
            if len(data) > LIMIT:
                counts["too_large"] += 1
                continue
            ext = "jpg" if data.startswith(b"\xff\xd8\xff") else "png" if data.startswith(b"\x89PNG\r\n\x1a\n") else None
            if not ext:
                counts["invalid_image"] += 1
                continue
            counts["available"] += 1
            if not args.apply:
                continue
            digest = hashlib.sha256(data).hexdigest()
            target = root / (digest + "." + ext)
            if not target.exists():
                with tempfile.NamedTemporaryFile(dir=root, delete=False) as temporary:
                    temporary.write(data)
                    temporary_path = temporary.name
                os.replace(temporary_path, target)
            changes.append({"id": int(row["id"]), "old": path, "new": "restaurant-ktp/" + target.name})
        except requests.RequestException:
            counts["request_failed"] += 1
    if changes:
        backup = Path.home() / ".local/share/ems2-rust-backups"
        backup.mkdir(parents=True, exist_ok=True, mode=0o700)
        with tempfile.NamedTemporaryFile(mode="w", dir=backup, prefix="restaurant-ktp-", suffix=".json", delete=False) as file:
            json.dump(changes, file)
        statements = ["BEGIN;"]
        for change in changes:
            old_hash = hashlib.md5(change["old"].encode()).hexdigest()
            statements.append(f"UPDATE restaurant_consumptions SET ktp_file='{change['new']}' "
                              f"WHERE id={change['id']} AND md5(ktp_file)='{old_hash}';")
        database("\n".join(statements + ["COMMIT;"]))
    print("Referenced rows:", len(rows), "Results:", dict(counts), "Relinked candidates:", len(changes))


if __name__ == "__main__":
    main()

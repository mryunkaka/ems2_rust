#!/usr/bin/env python3
"""Check whether authorized EMS2 document references can be served."""
import argparse
import collections
import concurrent.futures
import json
import os
from pathlib import Path
import random
import re
import subprocess
from urllib.parse import parse_qs, urlsplit

import requests

ROOT = Path(__file__).resolve().parents[1]
BASE = "https://ems2.saijaan.my.id"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sample", type=int, default=40)
    parser.add_argument("--force-login", action="store_true", help="May end another session for this account")
    args = parser.parse_args()
    keys = re.findall(r'"([a-z_]+)"', (ROOT / "src/http/handlers/account_settings.rs").read_text()
                      .split("const DOCUMENTS:")[1].split("];")[0])
    rows = json.loads(subprocess.check_output(
        ["docker", "exec", "-i", "ems2-rust-postgres", "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input="SELECT coalesce(json_agg(to_jsonb(u)),'[]') FROM user_rh u;", text=True))
    paths = set()
    for row in rows:
        paths.update(row[k] for k in keys if row.get(k) and row[k].startswith("storage/") and ".." not in row[k])
        try:
            other = json.loads(row.get("dokumen_lainnya") or "[]")
            if isinstance(other, list):
                paths.update(x["path"] for x in other if isinstance(x, dict)
                             and str(x.get("path", "")).startswith("storage/") and ".." not in x["path"])
        except (ValueError, TypeError):
            pass
    sample = random.Random(42).sample(sorted(paths), min(max(args.sample, 0), len(paths)))
    session = requests.Session()
    session.get(BASE + "/auth/login.php", timeout=25).raise_for_status()
    credentials = {"full_name": os.environ["EMS2_SOURCE_NAME"], "pin": os.environ["EMS2_SOURCE_PIN"],
                   "login_unit": "roxwood"}
    response = session.post(BASE + "/auth/login_process.php", data=credentials, allow_redirects=False, timeout=25)
    query = parse_qs(urlsplit(response.headers.get("Location", "")).query)
    if query.get("confirm") and args.force_login:
        response = session.post(BASE + "/auth/login_process.php", data={"force_login": "1"},
                                allow_redirects=False, timeout=25)
    location = urlsplit(response.headers.get("Location", "")).path
    if response.status_code not in (302, 303) or "login.php" in location:
        raise SystemExit("Source login not established; no document requests sent.")
    cookies = session.cookies.copy()

    def check(path):
        try:
            with requests.Session() as worker:
                worker.cookies.update(cookies)
                with worker.get(BASE + "/ajax/secure_file.php", params={"path": path}, stream=True,
                                allow_redirects=False, timeout=15) as result:
                    return str(result.status_code) + ":" + result.headers.get("Content-Type", "").split(";")[0]
        except requests.RequestException:
            return "connection_error"

    with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
        print("References", len(paths), "sample", len(sample), dict(collections.Counter(pool.map(check, sample))))


if __name__ == "__main__":
    main()

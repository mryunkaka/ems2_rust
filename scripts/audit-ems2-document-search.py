#!/usr/bin/env python3
"""Compare source document searches with the live Rust endpoint without exposing query text."""
import hashlib
import json
import os
import random
from pathlib import Path
import subprocess

import requests

ROOT = Path(__file__).resolve().parents[1]
BASE = os.environ.get("EMS2_RUST_URL", "https://roxwoodhospitalime.my.id")


def main():
    for name in ("EMS2_SOURCE_ROOT", "EMS2_QA_NAME", "EMS2_QA_PIN"):
        if not os.environ.get(name):
            raise SystemExit(f"{name} required")
    samples = json.loads(subprocess.check_output(
        ["php", str(ROOT / "scripts/audit-ems2-document-search.php")], text=True))
    limit = int(os.environ.get("EMS2_SEARCH_AUDIT_LIMIT", "24"))
    if limit < 1 or limit > 30:
        raise SystemExit("EMS2_SEARCH_AUDIT_LIMIT must be between 1 and 30")
    if len(samples) > limit:
        samples = random.Random(42).sample(samples, limit)
    with requests.Session() as session:
        session.get(BASE + "/login", timeout=30).raise_for_status()
        token = session.cookies.get("XSRF-TOKEN")
        if not token:
            raise SystemExit("CSRF token unavailable")
        from urllib.parse import unquote, urlsplit
        response = session.post(BASE + "/auth/login_process.php",
            data={"full_name": os.environ["EMS2_QA_NAME"], "pin": os.environ["EMS2_QA_PIN"]},
            headers={"X-XSRF-TOKEN": unquote(token), "X-Requested-With": "XMLHttpRequest"},
            allow_redirects=False, timeout=30)
        location = urlsplit(response.headers.get("Location", ""))
        if response.status_code not in (302, 303) or "login" in location.path or "confirm" in location.query:
            raise SystemExit("Login unavailable; no session override attempted")
        try:
            exact = same_set = 0
            differences = []
            order_differences = []
            for sample in samples:
                response = session.get(BASE + "/ajax/document_search.php", params={"q": sample["query"]},
                    headers={"Accept": "application/json"}, timeout=40, allow_redirects=False)
                response.raise_for_status()
                actual = [item["id"] for item in response.json()["items"]]
                expected = sample["ids"]
                exact += actual == expected
                same_set += set(actual) == set(expected)
                if actual != expected and set(actual) == set(expected):
                    order_differences.append({"query_hash": hashlib.sha256(sample["query"].encode()).hexdigest()[:12],
                        "source_ids": expected, "rust_ids": actual})
                if set(actual) != set(expected):
                    differences.append({"query_hash": hashlib.sha256(sample["query"].encode()).hexdigest()[:12],
                        "missing_ids": sorted(set(expected) - set(actual)),
                        "extra_ids": sorted(set(actual) - set(expected))})
            print(json.dumps({"queries": len(samples), "same_order": exact, "same_set": same_set,
                              "differences": differences, "order_differences": order_differences}, indent=2))
            return 1 if differences else 0
        finally:
            token = session.cookies.get("XSRF-TOKEN")
            if token:
                session.post(BASE + "/auth/logout.php", headers={"X-XSRF-TOKEN": unquote(token)}, timeout=30)


if __name__ == "__main__":
    raise SystemExit(main())

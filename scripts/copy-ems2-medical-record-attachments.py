#!/usr/bin/env python3
"""Copy authorized source attachments into the application's private storage."""
import argparse
import collections
import concurrent.futures
import hashlib
import json
import os
import tempfile
import time
from pathlib import Path
from urllib.parse import urljoin, urlsplit

import requests

BASE = "https://ems2.saijaan.my.id"
LIMIT = 10 * 1024 * 1024


def kind(data):
    if data.startswith(b"\xff\xd8\xff"):
        return "jpg"
    if data.startswith(b"\x89PNG\r\n\x1a\n"):
        return "png"
    if data.startswith(b"RIFF") and data[8:12] == b"WEBP":
        return "webp"
    if data.startswith(b"%PDF-"):
        return "pdf"
    return None


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--input", required=True)
    parser.add_argument("--output", required=True)
    parser.add_argument("--storage-root", default="storage/app/private")
    parser.add_argument("--destination", choices=["medical_records/source", "cooperation-kta"],
                        default="medical_records/source")
    args = parser.parse_args()
    with open(args.input) as source:
        data = json.load(source)
    session = requests.Session()
    session.get(BASE + "/auth/login.php", timeout=30).raise_for_status()
    session.post(BASE + "/auth/login_process.php", data={
        "full_name": os.environ["EMS2_SOURCE_NAME"], "pin": os.environ["EMS2_SOURCE_PIN"],
        "login_unit": data["unit"], "force_login": "1"
    }, allow_redirects=False, timeout=30).raise_for_status()
    cookies = session.cookies.copy()
    root = Path(args.storage_root).resolve()
    directory = root / args.destination
    directory.mkdir(parents=True, exist_ok=True, mode=0o700)
    urls = list(dict.fromkeys(url for record in data["records"]
                             for group in record.get("document_groups", []) for url in group["urls"]))

    def copy(url):
        parsed = urlsplit(urljoin(BASE, url))
        private = parsed.scheme == "https" and parsed.netloc == "ems2.saijaan.my.id" and parsed.path == "/ajax/secure_file.php"
        public = parsed.scheme == "https" and parsed.netloc == "medicalcenterime.my.id" and parsed.path.startswith("/uploads/")
        if not (private or public):
            return None, "unsupported_url"
        try:
            with requests.Session() as worker:
                if private:
                    worker.cookies.update(cookies)
                for attempt in range(3):
                    with worker.get(parsed.geturl(), timeout=35, allow_redirects=False, stream=True) as response:
                        if response.status_code in (429, 502, 503, 504):
                            time.sleep(2 ** attempt)
                            continue
                        if response.status_code != 200:
                            return None, "http_" + str(response.status_code)
                        if int(response.headers.get("Content-Length", "0")) > LIMIT:
                            return None, "too_large"
                        chunks = bytearray()
                        for chunk in response.iter_content(65536):
                            chunks.extend(chunk)
                            if len(chunks) > LIMIT:
                                return None, "too_large"
                        content = bytes(chunks)
                        extension = kind(content)
                        if not extension:
                            return None, "invalid_file"
                        digest = hashlib.sha256(content).hexdigest()
                        path = directory / (digest + "." + extension)
                        if not path.exists():
                            with tempfile.NamedTemporaryFile(dir=directory, delete=False) as temp:
                                temp.write(content)
                                temporary = temp.name
                            os.replace(temporary, path)
                        return str(path.relative_to(root)), "copied"
                return None, "retry_exhausted"
        except (requests.RequestException, ValueError, OSError):
            return None, "request_failed"

    with concurrent.futures.ThreadPoolExecutor(max_workers=3) as pool:
        results = dict(zip(urls, pool.map(copy, urls)))
    for record in data["records"]:
        record["attachments"] = []
        for group in record.get("document_groups", []):
            for url in group["urls"]:
                path, status = results[url]
                record["attachments"].append({"label": group["label"], "path": path, "status": status})
    fd = os.open(args.output, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    os.fchmod(fd, 0o600)
    with os.fdopen(fd, "w") as output:
        json.dump(data, output, ensure_ascii=False)
    print("Berkas unik", len(urls), dict(collections.Counter(status for _, status in results.values())))


if __name__ == "__main__":
    main()

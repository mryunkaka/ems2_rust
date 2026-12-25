#!/usr/bin/env python3
"""Recover referenced identity images through the authenticated EMS2 file endpoint."""
import argparse
import collections
import importlib.util
import io
import os
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from PIL import Image
import requests

spec = importlib.util.spec_from_file_location("identity_recovery", Path(__file__).with_name("recover-ems2-identity-images.py"))
recovery = importlib.util.module_from_spec(spec)
spec.loader.exec_module(recovery)
BASE = "https://ems2.saijaan.my.id"


def login(force):
    name, pin = os.environ["EMS2_SOURCE_NAME"], os.environ["EMS2_SOURCE_PIN"]
    session = requests.Session()
    session.get(BASE + "/auth/login.php", timeout=30).raise_for_status()
    response = session.post(BASE + "/auth/login_process.php",
        data={"full_name": name, "pin": pin, "login_unit": "roxwood"},
        allow_redirects=False, timeout=30)
    location = urlsplit(response.headers.get("Location", ""))
    if parse_qs(location.query).get("confirm"):
        if not force:
            session.close()
            raise RuntimeError("Source requires confirmation; use --force-login only when authorized")
        response = session.post(BASE + "/auth/login_process.php", data={"force_login": "1"},
            allow_redirects=False, timeout=30)
        location = urlsplit(response.headers.get("Location", ""))
    if response.status_code not in (302, 303) or not location.path.startswith("/dashboard/"):
        session.close()
        raise RuntimeError("Source login failed")
    return session


def download(session, relative):
    with session.get(BASE + "/ajax/secure_file.php", params={"path": relative.as_posix()},
            stream=True, allow_redirects=False, timeout=30) as response:
        if response.status_code != 200:
            return None, "http_" + str(response.status_code)
        if not response.headers.get("Content-Type", "").lower().startswith("image/"):
            return None, "unexpected_content"
        data = bytearray()
        for chunk in response.iter_content(65536):
            data.extend(chunk)
            if len(data) > recovery.MAX_BYTES:
                return None, "too_large"
    try:
        with Image.open(io.BytesIO(data)) as image:
            if image.format != "JPEG" or image.width * image.height > 40_000_000:
                return None, "invalid_image"
            image.verify()
    except (OSError, ValueError, Image.DecompressionBombError):
        return None, "invalid_image"
    return bytes(data), "recoverable"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--storage-root", type=Path, default=Path("storage/app/private"))
    parser.add_argument("--force-login", action="store_true")
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    root = args.storage_root.resolve()
    rows = recovery.records(args.container)
    counts = collections.Counter()
    changes = []
    checked = {}
    with login(args.force_login) as session:
        for row in rows:
            relative = recovery.legacy_path(row["image_path"], row["citizen_id"])
            if relative is None:
                counts["invalid_path"] += 1
                continue
            key = relative.as_posix()
            if key not in checked:
                try:
                    data, result = download(session, relative)
                except requests.RequestException:
                    data, result = None, "connection_error"
                new_path = recovery.save_image(root, data) if data is not None and args.apply else None
                checked[key] = result, new_path
            result, new_path = checked[key]
            counts[result] += 1
            if new_path is not None:
                row["new_path"] = new_path
                changes.append(row)
    if args.apply:
        recovery.update_paths(args.container, changes)
    print(dict(sorted(counts.items())), "references_submitted", len(changes))


if __name__ == "__main__":
    main()

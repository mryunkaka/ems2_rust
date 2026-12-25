#!/usr/bin/env python3
"""Recover missing document files through the authenticated EMS2 file endpoint."""
import argparse
import collections
import hashlib
import io
import json
import os
from pathlib import Path, PurePosixPath
import subprocess
import tempfile
from urllib.parse import parse_qs, urlsplit
import zipfile

import requests

BASE = "https://ems2.saijaan.my.id"
LIMIT = 10 * 1024 * 1024


def document_path(value):
    if not isinstance(value, str) or not value.startswith("storage/documents/") or "\\" in value:
        return None
    parts = value.split("/")
    if any(part in ("", ".", "..") for part in parts):
        return None
    return PurePosixPath(*parts[1:])


def target_documents(container):
    sql = """BEGIN READ ONLY;
    SELECT coalesce(json_agg(json_build_object('id',id,'path',file_path,'hash',source_file_sha256)), '[]'::json)
    FROM document_files; ROLLBACK;"""
    command = ["docker", "exec", "-i", container, "sh", "-c",
               'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq']
    return json.loads(subprocess.check_output(command, input=sql, text=True))


def login(force):
    session = requests.Session()
    session.get(BASE + "/auth/login.php", timeout=25).raise_for_status()
    response = session.post(BASE + "/auth/login_process.php", data={
        "full_name": os.environ["EMS2_SOURCE_NAME"], "pin": os.environ["EMS2_SOURCE_PIN"],
        "login_unit": "roxwood",
    }, allow_redirects=False, timeout=25)
    location = urlsplit(response.headers.get("Location", ""))
    if parse_qs(location.query).get("confirm") and not force:
        session.close()
        raise RuntimeError("Source requires confirmation; force login was not authorized")
    if parse_qs(location.query).get("confirm") and force:
        response = session.post(BASE + "/auth/login_process.php", data={"force_login": "1"},
                                allow_redirects=False, timeout=25)
        location = urlsplit(response.headers.get("Location", ""))
    if response.status_code not in (302, 303) or not location.path.startswith("/dashboard/"):
        session.close()
        raise RuntimeError("Source login unavailable or requires confirmation")
    return session


def valid_content(body, extension):
    if extension == ".pdf":
        return body.startswith(b"%PDF-")
    if extension == ".png":
        return body.startswith(b"\x89PNG\r\n\x1a\n")
    if extension in (".jpg", ".jpeg"):
        return body.startswith(b"\xff\xd8\xff")
    if extension in (".doc", ".xls"):
        return body.startswith(bytes.fromhex("d0cf11e0a1b11ae1"))
    if extension in (".docx", ".xlsx", ".odt"):
        try:
            with zipfile.ZipFile(io.BytesIO(body)) as archive:
                names = set(archive.namelist())
                required = {".docx": "word/document.xml", ".xlsx": "xl/workbook.xml", ".odt": "content.xml"}
                return required[extension] in names
        except (ValueError, zipfile.BadZipFile):
            return False
    if extension in (".txt", ".md", ".csv", ".json", ".xml", ".log", ".ini"):
        try:
            body.decode("utf-8-sig")
            return b"\0" not in body
        except UnicodeDecodeError:
            return False
    return False


def local_status(row, root):
    relative = document_path(row["path"])
    if relative is None:
        return "invalid_path"
    destination = root.joinpath(*relative.parts)
    if not destination.resolve().is_relative_to(root) or destination.is_symlink():
        return "invalid_path"
    if not destination.is_file():
        return "missing"
    expected = row.get("hash")
    if not expected:
        return "present_without_hash"
    digest = hashlib.sha256()
    with destination.open("rb") as file:
        for chunk in iter(lambda: file.read(65536), b""):
            digest.update(chunk)
    return "verified" if digest.hexdigest().lower() == expected.lower() else "hash_mismatch"


def recover(session, row, root, apply, source_root=None):
    relative = document_path(row["path"])
    if relative is None:
        return "invalid_path"
    destination = root.joinpath(*relative.parts)
    if not destination.resolve().is_relative_to(root) or destination.is_symlink():
        return "invalid_path"
    if destination.is_file():
        status = local_status(row, root)
        return "already_present" if status in ("verified", "present_without_hash") else status
    if source_root is not None:
        source = source_root / "storage" / Path(*relative.parts)
        if not source.resolve().is_relative_to(source_root) or source.is_symlink():
            return "invalid_path"
        if not source.is_file():
            return "missing_source"
        if source.stat().st_size > LIMIT:
            return "too_large"
        body = source.read_bytes()
    else:
        with session.get(BASE + "/ajax/secure_file.php", params={"path": row["path"]},
                         stream=True, allow_redirects=False, timeout=30) as response:
            if response.status_code in (301, 302, 303, 307, 308, 401):
                return "session_expired"
            if response.status_code != 200:
                return "http_" + str(response.status_code)
            if "text/html" in response.headers.get("Content-Type", "").lower():
                return "unexpected_content"
            body = bytearray()
            for chunk in response.iter_content(65536):
                body.extend(chunk)
                if len(body) > LIMIT:
                    return "too_large"
    if not body:
        return "empty"
    if not valid_content(body, relative.suffix.lower()):
        return "invalid_content"
    digest = hashlib.sha256(body).hexdigest()
    if row.get("hash") and digest.lower() != row["hash"].lower():
        return "hash_mismatch"
    if not apply:
        return "recoverable"
    destination.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
    if not destination.parent.resolve().is_relative_to(root):
        return "invalid_path"
    temporary = None
    try:
        with tempfile.NamedTemporaryFile(dir=destination.parent, delete=False) as file:
            temporary = Path(file.name)
            file.write(body)
        try:
            os.link(temporary, destination)
        except FileExistsError:
            status = local_status(row, root)
            return "already_present" if status in ("verified", "present_without_hash") else status
    finally:
        if temporary:
            temporary.unlink(missing_ok=True)
    return "recovered"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--storage-root", type=Path, default=Path("storage/app/private"))
    parser.add_argument("--force-login", action="store_true")
    parser.add_argument("--source-root", type=Path, help="Authorized EMS2 backup containing storage/documents")
    parser.add_argument("--apply", action="store_true")
    parser.add_argument("--audit-local", action="store_true", help="Check local files and stored hashes without logging in or writing")
    parser.add_argument("--report", type=Path, help="Write document IDs and recovery statuses without filenames or file contents")
    args = parser.parse_args()
    if args.audit_local and (args.apply or args.source_root or args.force_login):
        parser.error("--audit-local cannot be combined with recovery options")
    root = args.storage_root.resolve()
    rows = target_documents(args.container)
    counts = collections.Counter()
    if args.audit_local:
        results = []
        for row in rows:
            try:
                status = local_status(row, root)
            except OSError:
                status = "read_error"
            counts[status] += 1
            results.append({"id": row["id"], "status": status})
        if args.report:
            args.report.write_text(json.dumps(results, indent=2) + "\n")
        print("Document integrity:", dict(sorted(counts.items())))
        return 0 if all(status in ("verified", "present_without_hash") for status in counts) else 1
    pending = []
    results = []
    for row in rows:
        try:
            status = local_status(row, root)
        except OSError:
            status = "read_error"
        if status in ("verified", "present_without_hash"):
            counts["already_present"] += 1
            results.append({"id": row["id"], "status": "already_present"})
        elif status == "missing":
            pending.append(row)
        else:
            counts[status] += 1
            results.append({"id": row["id"], "status": status})
    if not pending:
        if args.report:
            args.report.write_text(json.dumps(results, indent=2) + "\n")
        print("Document recovery:", dict(sorted(counts.items())))
        return 0 if all(status in ("already_present", "recovered", "recoverable") for status in counts) else 1
    if args.source_root:
        from contextlib import nullcontext
        source = args.source_root.resolve()
        if not (source / "storage/documents").is_dir():
            parser.error("Source storage/documents directory is unavailable")
        connection = nullcontext(None)
    else:
        source = None
        connection = login(args.force_login)
    with connection as session:
        for row in pending:
            try:
                status = recover(session, row, root, args.apply, source)
            except requests.RequestException:
                status = "connection_error"
            counts[status] += 1
            results.append({"id": row["id"], "status": status})
    if args.report:
        args.report.write_text(json.dumps(sorted(results, key=lambda row: row["id"]), indent=2) + "\n")
    print("Document recovery:", dict(sorted(counts.items())))
    return 0 if all(status in ("already_present", "recovered", "recoverable") for status in counts) else 1


if __name__ == "__main__":
    raise SystemExit(main())

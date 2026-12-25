#!/usr/bin/env python3
"""Restore accessible private record attachments from the authorized EMS2 endpoint."""
import argparse
import collections
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

import requests

BASE = "https://ems2.saijaan.my.id"
LIMIT = 10 * 1024 * 1024


def file_kind(data):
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
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true")
    parser.add_argument("--force-login", action="store_true")
    parser.add_argument("--container", default="ems2-rust-postgres")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_NAME") or not os.environ.get("EMS2_SOURCE_PIN"):
        parser.error("EMS2_SOURCE_NAME and EMS2_SOURCE_PIN required")
    command = ["docker", "exec", "-i", args.container, "sh", "-c",
               'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq']

    def query(sql):
        result = subprocess.run(command, input=sql, text=True, capture_output=True)
        if result.returncode:
            raise RuntimeError("Private attachment database operation failed")
        return result.stdout.strip()

    refs = json.loads(query("""SELECT coalesce(json_agg(x),'[]') FROM (
      SELECT r.id AS record_id,'ktp' AS kind,r.ktp_file_path AS path FROM medical_records r
        JOIN ems2_private_record_links l ON l.local_record_id=r.id WHERE r.visibility_scope='forensic_private'
      UNION ALL SELECT r.id,'image',r.mri_file_path FROM medical_records r
        JOIN ems2_private_record_links l ON l.local_record_id=r.id WHERE r.visibility_scope='forensic_private'
      UNION ALL SELECT r.id,'visum',r.visum_letter_file_path FROM medical_records r
        JOIN ems2_private_record_links l ON l.local_record_id=r.id WHERE r.visibility_scope='forensic_private'
      UNION ALL SELECT r.id,'support',i.file_path FROM medical_records r
        JOIN ems2_private_record_links l ON l.local_record_id=r.id
        JOIN medical_record_supporting_images i ON i.medical_record_id=r.id WHERE r.visibility_scope='forensic_private'
    ) x WHERE path IS NOT NULL AND path<>'';"""))
    root = Path("storage/app/private").resolve()
    directory = root / "medical_records/source_private"
    results, updates = collections.Counter(), []
    with requests.Session() as session:
        session.get(BASE + "/auth/login.php", timeout=30).raise_for_status()
        login = session.post(BASE + "/auth/login_process.php", data={
            "full_name": os.environ["EMS2_SOURCE_NAME"], "pin": os.environ["EMS2_SOURCE_PIN"],
            "login_unit": "roxwood", "force_login": "1" if args.force_login else "0"
        }, allow_redirects=False, timeout=30)
        login.raise_for_status()
        check = session.get(BASE + "/dashboard/index.php", allow_redirects=False, timeout=30)
        if check.status_code != 200:
            raise SystemExit("Source login unavailable; no files changed")
        for ref in refs:
            path = ref["path"]
            if path.startswith("medical_records/") and ".." not in path and (root / path).is_file():
                results["already_available"] += 1
                continue
            if not path.startswith("storage/") or ".." in path:
                results["unsupported_path"] += 1
                continue
            try:
                with session.get(BASE + "/ajax/secure_file.php", params={"path": path}, stream=True,
                                 allow_redirects=False, timeout=35) as response:
                    if response.status_code != 200:
                        results["http_" + str(response.status_code)] += 1
                        continue
                    content = bytearray()
                    for chunk in response.iter_content(65536):
                        content.extend(chunk)
                        if len(content) > LIMIT:
                            break
                extension = file_kind(content)
                if len(content) > LIMIT or not extension:
                    results["invalid_or_large"] += 1
                    continue
                digest = hashlib.sha256(str(ref["record_id"]).encode() + ref["kind"].encode() + content).hexdigest()
                target = directory / (digest + "." + extension)
                if args.apply:
                    directory.mkdir(parents=True, exist_ok=True, mode=0o700)
                    if not target.exists():
                        with tempfile.NamedTemporaryFile(dir=directory, delete=False) as temp:
                            temp.write(content)
                            temporary = temp.name
                        os.replace(temporary, target)
                updates.append({**ref, "new_path": str(target.relative_to(root))})
                results["downloaded"] += 1
            except (requests.RequestException, OSError):
                results["request_failed"] += 1
    if args.apply and updates:
        payload = json.dumps(updates, ensure_ascii=True).replace("'", "''")
        query(f"""SET standard_conforming_strings=on; BEGIN;
          CREATE TEMP TABLE restored ON COMMIT DROP AS SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
            AS x(record_id integer,kind text,path text,new_path text);
          UPDATE medical_records r SET ktp_file_path=x.new_path FROM restored x
            WHERE x.kind='ktp' AND r.id=x.record_id AND r.ktp_file_path=x.path AND r.visibility_scope='forensic_private';
          UPDATE medical_records r SET mri_file_path=x.new_path FROM restored x
            WHERE x.kind='image' AND r.id=x.record_id AND r.mri_file_path=x.path AND r.visibility_scope='forensic_private';
          UPDATE medical_records r SET visum_letter_file_path=x.new_path FROM restored x
            WHERE x.kind='visum' AND r.id=x.record_id AND r.visum_letter_file_path=x.path AND r.visibility_scope='forensic_private';
          UPDATE medical_record_supporting_images i SET file_path=x.new_path FROM restored x
            JOIN medical_records r ON r.id=x.record_id AND r.visibility_scope='forensic_private'
            WHERE x.kind='support' AND i.medical_record_id=r.id AND i.file_path=x.path;
          COMMIT;""")
    print("Attachments", len(refs), dict(results), "applied" if args.apply else "dry run")


if __name__ == "__main__":
    main()

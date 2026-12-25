#!/usr/bin/env python3
"""Recover legacy identity images from an authorized EMS2 filesystem backup."""
import argparse
import base64
import collections
import hashlib
import io
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile

from PIL import Image

MAX_BYTES = 8 * 1024 * 1024


def legacy_path(path, citizen):
    if not isinstance(path, str) or not isinstance(citizen, str):
        return None
    if not re.fullmatch(r"[A-Za-z0-9]{1,32}", citizen):
        return None
    parts = path.split("/")
    if (len(parts) != 4 or parts[:2] != ["storage", "identity"]
            or parts[2].upper() != citizen.upper()
            or not re.fullmatch(r"[A-Za-z0-9_.-]+\.jpg", parts[3], re.IGNORECASE)
            or parts[3] in (".", "..")):
        return None
    return Path(*parts)


def image_bytes(root, relative):
    path = root / relative
    if not path.resolve().is_relative_to(root) or path.is_symlink() or not path.is_file():
        return None
    if not 0 < path.stat().st_size <= MAX_BYTES:
        return None
    data = path.read_bytes()
    try:
        with Image.open(io.BytesIO(data)) as image:
            if image.format != "JPEG" or image.width * image.height > 40_000_000:
                return None
            image.verify()
    except (OSError, ValueError, Image.DecompressionBombError):
        return None
    return data


def database(container, sql):
    if not re.fullmatch(r"[A-Za-z0-9_-]+", container):
        raise ValueError("Invalid container name")
    command = ["docker", "exec", "-i", container, "sh", "-c",
               'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq']
    return subprocess.check_output(command, input=sql, text=True)


def records(container):
    sql = """BEGIN READ ONLY;
    SELECT coalesce(json_agg(row_to_json(r)), '[]'::json) FROM (
        SELECT 'master' AS kind,id,citizen_id,image_path FROM identity_master
        WHERE image_path LIKE 'storage/identity/%'
        UNION ALL
        SELECT 'version' AS kind,id,citizen_id,image_path FROM identity_versions
        WHERE image_path LIKE 'storage/identity/%'
    ) r; ROLLBACK;"""
    return json.loads(database(container, sql))


def save_image(root, data):
    relative = Path("identity-scans") / ("legacy-" + hashlib.sha256(data).hexdigest() + ".jpg")
    folder = root / relative.parent
    folder.mkdir(parents=True, exist_ok=True, mode=0o700)
    if not folder.resolve().is_relative_to(root) or folder.is_symlink():
        raise ValueError("Invalid destination")
    destination = root / relative
    if destination.exists():
        if destination.is_symlink() or destination.read_bytes() != data:
            raise ValueError("Conflicting destination")
        return relative.as_posix()
    with tempfile.NamedTemporaryFile(dir=folder, delete=False) as temporary:
        temporary.write(data)
        temporary.flush()
        os.fsync(temporary.fileno())
        name = temporary.name
    try:
        try:
            os.link(name, destination)
        except FileExistsError:
            if destination.is_symlink() or destination.read_bytes() != data:
                raise ValueError("Conflicting destination")
    finally:
        os.unlink(name)
    return relative.as_posix()


def update_paths(container, changes):
    if not changes:
        return
    payload = base64.b64encode(json.dumps(changes).encode()).decode()
    sql = f"""BEGIN;
    CREATE TEMP TABLE recovery ON COMMIT DROP AS
    SELECT * FROM jsonb_to_recordset(convert_from(decode('{payload}','base64'),'UTF8')::jsonb)
      AS x(kind text,id bigint,citizen_id text,image_path text,new_path text);
    UPDATE identity_master m SET image_path=r.new_path FROM recovery r
      WHERE r.kind='master' AND m.id=r.id AND m.citizen_id=r.citizen_id AND m.image_path=r.image_path;
    UPDATE identity_versions v SET image_path=r.new_path FROM recovery r
      WHERE r.kind='version' AND v.id=r.id AND v.citizen_id=r.citizen_id AND v.image_path=r.image_path;
    COMMIT;"""
    database(container, sql)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source-root", required=True, type=Path, help="EMS2 backup root containing storage/identity")
    parser.add_argument("--storage-root", type=Path, default=Path("storage/app/private"))
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--apply", action="store_true", help="Copy files and update matching database references")
    args = parser.parse_args()
    source = args.source_root.resolve()
    destination = args.storage_root.resolve()
    if not (source / "storage/identity").is_dir():
        parser.error("Source storage/identity directory is unavailable")
    counts = collections.Counter()
    changes = []
    for row in records(args.container):
        relative = legacy_path(row["image_path"], row["citizen_id"])
        if relative is None:
            counts["invalid_path"] += 1
            continue
        data = image_bytes(source, relative)
        if data is None:
            counts["missing_or_invalid"] += 1
            continue
        counts["recoverable"] += 1
        if args.apply:
            row["new_path"] = save_image(destination, data)
            changes.append(row)
    if args.apply:
        update_paths(args.container, changes)
    print(json.dumps({"mode": "apply" if args.apply else "dry-run", "counts": counts,
                      "references_submitted": len(changes)}, sort_keys=True))


if __name__ == "__main__":
    main()

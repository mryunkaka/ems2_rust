#!/usr/bin/env python3
"""Repair generated anamnesis metadata when it still matches the old mapper."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

KEYS = ("anamnesis_keluhan", "anamnesis", "keluhan_utama", "complaint", "chief_complaint")


def scalar(value):
    if value is True:
        return "1"
    if value is None or value is False or isinstance(value, (dict, list)):
        return ""
    return str(value).strip()


def clinical_text(value):
    if isinstance(value, dict):
        lines = []
        for key, item in value.items():
            text = clinical_text(item)
            if not text:
                continue
            label = " ".join(word[:1].upper() + word[1:] for word in str(key).replace("_", " ").replace("-", " ").split(" "))
            lines.append(f"{label}: {text}" if label else text)
        return "\n".join(lines)
    if isinstance(value, list):
        return "\n".join(text for item in value if (text := clinical_text(item)))
    return scalar(value)


def old_text(value):
    if isinstance(value, dict):
        value = list(value.values())
    if isinstance(value, list):
        return ", ".join(text for item in value if (text := old_text(item)))
    return "" if isinstance(value, bool) else scalar(value)


def sources(payload):
    details = payload.get("medical_details") or {}
    if not isinstance(details, dict):
        return []
    return [payload, details] + [
        details.get(key) or {} for key in ("pasien", "tindakan", "anestesi", "ttv", "anamnesis", "penunjang")
    ]


def values(payload):
    old = ""
    expected = ""
    found = False
    for source in sources(payload):
        if not isinstance(source, dict):
            continue
        for key in KEYS:
            value = source.get(key)
            if not found and value is not None and value != "":
                expected = clinical_text(value)
                found = True
            if not old and not isinstance(value, dict):
                old = old_text(value)
    return old, expected


def postgres(container, sql):
    return subprocess.run(
        ["docker", "exec", "-i", container, "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=sql, text=True, capture_output=True, check=True,
    ).stdout.strip()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    rows = json.loads(postgres(args.container, """SELECT coalesce(json_agg(x),'[]') FROM (
      SELECT id,remote_anamnesis,remote_payload_json FROM medical_records
      WHERE source_provider='medical_center' AND coalesce(visibility_scope,'standard')='standard'
        AND remote_payload_json IS NOT NULL
    ) x;"""))
    changes = []
    skipped = 0
    for row in rows:
        raw = row["remote_payload_json"]
        try:
            payload = json.loads(raw)
            old, expected = values(payload)
        except (ValueError, TypeError, AttributeError):
            skipped += 1
            continue
        current = row["remote_anamnesis"] or ""
        if current == expected:
            continue
        if current != old:
            skipped += 1
            continue
        changes.append({"id": row["id"], "digest": hashlib.md5(raw.encode()).hexdigest(),
                        "before": row["remote_anamnesis"], "value": expected})
    print(f"Eligible={len(changes)} unmatched_or_invalid={skipped}")
    if not args.apply or not changes:
        return
    directory = Path("storage/app/private/medical-backups")
    directory.mkdir(mode=0o700, parents=True, exist_ok=True)
    fd, _ = tempfile.mkstemp(prefix="anamnesis-", suffix=".json", dir=directory)
    with os.fdopen(fd, "w") as stream:
        json.dump(changes, stream, ensure_ascii=False)
        stream.flush()
        os.fsync(stream.fileno())
    payload = json.dumps(changes, ensure_ascii=True).replace("'", "''")
    postgres(args.container, f"""SET standard_conforming_strings=on; BEGIN;
      CREATE TEMP TABLE incoming ON COMMIT DROP AS SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
        AS x(id integer,digest text,before text,value text);
      DO $$ DECLARE n integer; BEGIN
        UPDATE medical_records r SET remote_anamnesis=i.value FROM incoming i
        WHERE r.id=i.id AND r.source_provider='medical_center'
          AND coalesce(r.visibility_scope,'standard')='standard'
          AND r.remote_anamnesis IS NOT DISTINCT FROM i.before AND md5(r.remote_payload_json)=i.digest;
        GET DIAGNOSTICS n = ROW_COUNT;
        IF n <> (SELECT count(*) FROM incoming) THEN RAISE EXCEPTION 'Concurrent record change'; END IF;
      END $$;
      COMMIT;""")
    print(f"Updated {len(changes)} metadata fields. Private backup saved.")


if __name__ == "__main__":
    main()

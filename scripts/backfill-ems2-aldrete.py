#!/usr/bin/env python3
"""Fill missing Medical Center Aldrete fields from the stored source details."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

SCORES = (
    ("Kesadaran", "score_kesadaran"),
    ("Motorik", "score_motorik"),
    ("Mual/Muntah", "score_mual"),
    ("Tekanan Darah", "score_td"),
    ("Pernapasan", "score_pernapasan"),
    ("Warna Kulit", "score_warna_kulit"),
)


def aldrete_text(details):
    anesthesia = details.get("anestesi")
    if anesthesia is None:
        anesthesia = details.get("anesthesia")
    if not isinstance(anesthesia, dict):
        anesthesia = {}

    def scalar(value):
        if value is True:
            return "1"
        if value is False or value is None or isinstance(value, (dict, list)):
            return ""
        return str(value).strip()

    return "\n".join(f"{label}: {scalar(anesthesia.get(key)) or '-'}" for label, key in SCORES)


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
      SELECT id,remote_aldrete,remote_medical_details_json FROM medical_records
      WHERE source_provider='medical_center' AND coalesce(visibility_scope,'standard')='standard'
      AND remote_medical_details_json IS NOT NULL AND nullif(btrim(remote_aldrete),'') IS NULL
    ) x;"""))
    changes = []
    invalid = 0
    for row in rows:
        raw = row["remote_medical_details_json"]
        try:
            details = json.loads(raw) if isinstance(raw, str) else raw
            if not isinstance(details, dict):
                raise ValueError("Invalid details")
            changes.append({"id": row["id"], "digest": hashlib.md5(raw.encode()).hexdigest(),
                            "value": aldrete_text(details), "before": row["remote_aldrete"]})
        except (ValueError, TypeError, AttributeError):
            invalid += 1
    print(f"Missing fields eligible={len(changes)} invalid_details={invalid}")
    if not args.apply or not changes:
        return
    directory = Path("storage/app/private/medical-backups")
    directory.mkdir(mode=0o700, parents=True, exist_ok=True)
    fd, backup = tempfile.mkstemp(prefix="aldrete-", suffix=".json", dir=directory)
    with os.fdopen(fd, "w") as stream:
        json.dump(changes, stream, ensure_ascii=False)
        stream.flush()
        os.fsync(stream.fileno())
    payload = json.dumps(changes, ensure_ascii=True).replace("'", "''")
    result = postgres(args.container, f"""SET standard_conforming_strings=on; BEGIN;
      CREATE TEMP TABLE incoming ON COMMIT DROP AS SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
        AS x(id integer,digest text,value text);
      DO $$ DECLARE n integer; BEGIN
        UPDATE medical_records r SET remote_aldrete=i.value FROM incoming i
        WHERE r.id=i.id AND r.source_provider='medical_center'
          AND coalesce(r.visibility_scope,'standard')='standard'
          AND nullif(btrim(r.remote_aldrete),'') IS NULL
          AND md5(r.remote_medical_details_json)=i.digest;
        GET DIAGNOSTICS n = ROW_COUNT;
        IF n <> (SELECT count(*) FROM incoming) THEN RAISE EXCEPTION 'Concurrent record change'; END IF;
      END $$;
      COMMIT;""")
    print(f"Updated {len(changes)} fields. Private backup saved.")


if __name__ == "__main__":
    main()

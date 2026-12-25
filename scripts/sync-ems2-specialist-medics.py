#!/usr/bin/env python3
"""Refresh the read-only specialist list from EMS2. Set EMS2_SOURCE_ROOT."""

import argparse
import datetime
import json
import os
import pathlib
import subprocess

ROOT = pathlib.Path(__file__).resolve().parents[1]
UNITS = ("roxwood", "alta")


def postgres(sql):
    return subprocess.run(
        [
            "docker",
            "exec",
            "-i",
            "ems2-rust-postgres",
            "sh",
            "-c",
            'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq',
        ],
        input=sql,
        text=True,
        capture_output=True,
        check=True,
    ).stdout


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    records = []
    for unit in UNITS:
        data = json.loads(
            subprocess.check_output(
                ["php", str(ROOT / "scripts/export-ems2-specialist-medics.php"), unit],
                text=True,
            )
        )
        if not data or any(
            r["unit_code"] != unit or len(r["export_cells"]) != 13 for r in data
        ):
            raise ValueError("Invalid or empty source export")
        if [r["source_row"] for r in data] != list(range(1, len(data) + 1)):
            raise ValueError("Invalid source row numbering")
        records.extend(data)

    old = json.loads(
        postgres("""SELECT coalesce(json_agg(x),'[]') FROM (
        SELECT unit_code,source_row,export_cells,document_references FROM specialist_medic_snapshots
        WHERE unit_code IN ('roxwood','alta') ORDER BY unit_code,source_row
    ) x;""")
    )
    old_by_key = {(r["unit_code"], r["source_row"]): (r["export_cells"], r["document_references"]) for r in old}
    new_by_key = {(r["unit_code"], r["source_row"]): (r["export_cells"], r["document_references"]) for r in records}
    for unit in UNITS:
        previous = sum(key[0] == unit for key in old_by_key)
        incoming = sum(key[0] == unit for key in new_by_key)
        if previous and incoming < previous * 0.8:
            raise ValueError("Source count dropped significantly; review required")
    changes = sum(old_by_key.get(key) != value for key, value in new_by_key.items())
    removed = len(old_by_key.keys() - new_by_key.keys())
    print(
        f"Specialist medics: source={len(records)} changed={changes} removed={removed}"
    )
    if not args.apply or not (changes or removed):
        return

    backup = pathlib.Path.home() / ".local/share/ems2-rust-backups"
    backup.mkdir(parents=True, exist_ok=True, mode=0o700)
    path = backup / (
        "specialist-medics-"
        + datetime.datetime.now(datetime.UTC).strftime("%Y%m%dT%H%M%S%f")
        + ".json"
    )
    snapshot = postgres("""SELECT coalesce(json_agg(s),'[]') FROM specialist_medic_snapshots s
        WHERE unit_code IN ('roxwood','alta');""")
    with os.fdopen(
        os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w"
    ) as file:
        file.write(snapshot)
    payload = json.dumps(records, ensure_ascii=True).replace("'", "''")
    postgres(f"""SET standard_conforming_strings=on; BEGIN;
        SELECT pg_advisory_xact_lock(1801202617);
        CREATE TEMP TABLE incoming ON COMMIT DROP AS
        SELECT * FROM jsonb_to_recordset('{payload}'::jsonb) AS x(
            unit_code text,source_row integer,full_name text,citizen_id text,phone text,gender text,
            position text,batch integer,status text,joined date,tenure integer,documents text,export_cells jsonb,document_references jsonb);
        INSERT INTO specialist_medic_snapshots
          (unit_code,source_row,full_name,citizen_id,phone,gender,position,batch,status,joined,tenure,documents,export_cells,document_references)
        SELECT unit_code,source_row,full_name,citizen_id,phone,gender,position,batch,status,joined,tenure,documents,export_cells,document_references
        FROM incoming
        ON CONFLICT (unit_code,source_row) DO UPDATE SET
          full_name=EXCLUDED.full_name,citizen_id=EXCLUDED.citizen_id,phone=EXCLUDED.phone,gender=EXCLUDED.gender,
          position=EXCLUDED.position,batch=EXCLUDED.batch,status=EXCLUDED.status,joined=EXCLUDED.joined,
          tenure=EXCLUDED.tenure,documents=EXCLUDED.documents,export_cells=EXCLUDED.export_cells,
          document_references=EXCLUDED.document_references,captured_at=CURRENT_TIMESTAMP;
        DELETE FROM specialist_medic_snapshots s WHERE s.unit_code IN ('roxwood','alta')
          AND NOT EXISTS (SELECT 1 FROM incoming i WHERE i.unit_code=s.unit_code AND i.source_row=s.source_row);
        COMMIT;""")
    print("Snapshot diperbarui. Cadangan privat tersimpan.")


if __name__ == "__main__":
    main()

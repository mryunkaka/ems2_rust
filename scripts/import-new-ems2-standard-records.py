#!/usr/bin/env python3
"""Import new standard snapshots without overwriting or resurrecting clinical records."""
import argparse
import datetime
import json
from pathlib import Path
import subprocess
import sys
import tempfile
from ems2_clinical_fields import FIELDS


def has_clinical_content(fields):
    return isinstance(fields, dict) and any(
        isinstance(fields.get(key), str) and fields[key].strip() not in ("", "-", "—")
        for key in FIELDS if key.startswith("remote_"))


def snapshot_record(row):
    data = dict(row["data"])
    cells = data.get("cells", [])
    if (data.get("source_provider") == "medical_center" or not data.get("identity_match") or data.get("detail_error") or len(cells) != 10
            or cells[1] != row["record_code"] or not cells[2] or not cells[4]
            or cells[2].strip() in ("", "-", "—") or cells[4].strip() in ("", "-", "—")
            or len(cells[1].split()) != 1
            or (not data.get("report_html") and not has_clinical_content(data.get("clinical_fields")))
            or "REKAM MEDIS MEDICAL CENTER" in (data.get("report_html") or "")):
        return None
    created = datetime.datetime.fromisoformat(row["created"])
    meta = dict(data.get("meta", []))
    meta["Dibuat"] = created.strftime("%d %b %Y %H:%M")
    data.update(source_id=row["source_id"], source_created_at=created.isoformat(),
                meta=list(map(list, meta.items())),
                team=[{**person, "citizen_id": person.get("citizen_id") or ""}
                      for person in data.get("team", [])])
    return data


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--apply", action="store_true")
    mode.add_argument("--check", action="store_true", help="Uji transaksi lalu rollback")
    args = parser.parse_args()
    command = ["docker", "exec", "-i", args.container, "sh", "-c",
               'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq']

    def query(sql):
        return subprocess.check_output(command, input=sql, text=True).strip()

    # Existing matching records are tracked too, so a later local deletion stays deleted.
    if args.apply:
        query("""INSERT INTO ems2_standard_record_imports (unit_code,source_id,record_code,disposition)
          SELECT s.unit_code,s.source_id,s.record_code,'existing'
          FROM medical_record_source_snapshots s JOIN medical_records r
            ON r.record_code=s.record_code AND r.patient_name=s.data->'cells'->>2
            AND r.patient_citizen_id=s.data->'cells'->>4
          LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by
          WHERE NOT s.identity_conflict AND coalesce(r.visibility_scope,'standard')='standard'
            AND coalesce(s.data->>'source_provider','') <> 'medical_center'
            AND lower(coalesce(d.unit_code,c.unit_code,'roxwood'))=lower(s.unit_code)
          ON CONFLICT (unit_code,source_id) DO NOTHING;""")
    rows = json.loads(query("""SELECT coalesce(json_agg(x),'[]') FROM (
      SELECT s.unit_code,s.source_id,s.record_code,s.source_created_at::text AS created,s.data
      FROM medical_record_source_snapshots s
      WHERE NOT s.identity_conflict AND NOT EXISTS (SELECT 1 FROM ems2_standard_record_imports t
        WHERE t.unit_code=s.unit_code AND t.source_id=s.source_id)
      AND NOT EXISTS (SELECT 1 FROM medical_records r WHERE r.record_code=s.record_code
        OR (r.source_provider='ems2' AND r.source_hospital=s.unit_code
            AND r.remote_record_id=s.source_id::text))
      ORDER BY s.unit_code,s.source_id) x;"""))
    for unit in ("roxwood", "alta"):
        records = [record for row in rows if row["unit_code"] == unit
                   and (record := snapshot_record(row)) is not None]
        print(f"{unit}: {len(records)} snapshot siap diperiksa", flush=True)
        if not records or not (args.apply or args.check):
            continue
        # Temporary files contain clinical information and are removed after use.
        with tempfile.NamedTemporaryFile(mode="w", encoding="utf-8", suffix=".json") as stream:
            json.dump({"unit": unit, "records": records}, stream, ensure_ascii=False)
            stream.flush()
            subprocess.run([sys.executable, str(Path(__file__).with_name("reconcile-ems2-medical-records.py")),
                            "--input", stream.name, "--docker-container", args.container, "--track-imports",
                            "--apply" if args.apply else "--check"], check=True)


if __name__ == "__main__":
    main()

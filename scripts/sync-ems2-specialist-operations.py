#!/usr/bin/env python3
"""Refresh EMS2 specialist operation snapshots and verified local record links."""
import argparse
import datetime
import json
import os
import pathlib
import subprocess

ROOT = pathlib.Path(__file__).resolve().parents[1]


def postgres(sql):
    result = subprocess.run(
        ["docker", "exec", "-i", "ems2-rust-postgres", "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=sql, text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError("PostgreSQL operation failed; source data was not logged")
    return result.stdout


def normalized(value):
    return (value or "").strip().casefold()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    source = json.loads(subprocess.check_output(
        ["php", str(ROOT / "scripts/export-ems2-specialist-operations.php")], text=True))
    if not source:
        raise ValueError("Empty source export")
    records = json.loads(postgres("""SELECT coalesce(json_agg(x),'[]') FROM (
        SELECT r.id,coalesce(nullif(trim(r.record_code),''),'MR-'||lpad(r.id::text,6,'0')) AS code,
          r.patient_name,lower(coalesce(d.unit_code,c.unit_code,'roxwood')) AS unit
        FROM medical_records r LEFT JOIN user_rh d ON d.id=r.doctor_id
        LEFT JOIN user_rh c ON c.id=r.created_by WHERE coalesce(r.visibility_scope,'standard')='standard'
    ) x;"""))
    candidates = {}
    for record in records:
        key = (normalized(record["unit"]), normalized(record["code"]), normalized(record["patient_name"]))
        candidates.setdefault(key, []).append(record["id"])
    incoming = []
    for unit, data in source.items():
        if unit not in ("roxwood", "alta") or not data["summary"] or not data["details"]:
            raise ValueError("Invalid source unit or empty report")
        if len(data["summary"]) != len(data["summary_ids"]) or len(data["details"]) != len(data["detail_user_ids"]):
            raise ValueError("Invalid source identifiers")
        links = []
        for identity in data.pop("identities"):
            matches = candidates.get((unit, normalized(identity["code"]), normalized(identity["patient"])), [])
            links.append(matches[0] if len(matches) == 1 else None)
        data["local_record_ids"] = links
        data["unit"] = unit
        incoming.append(data)
    old = json.loads(postgres("""SELECT coalesce(json_agg(x),'[]') FROM (
        SELECT unit_code AS unit,summary_rows AS summary,detail_rows AS details,summary_ids,
          detail_user_ids,local_record_ids FROM specialist_operation_snapshots) x;"""))
    old_by_unit = {r["unit"]: r for r in old}
    for data in incoming:
        previous = old_by_unit.get(data["unit"])
        if previous and len(data["details"]) < len(previous["details"]) * 0.8:
            raise ValueError("Source detail count dropped; review required")
    if old_by_unit.keys() - source.keys():
        raise ValueError("A previous source unit is missing; review required")
    changed = sum(old_by_unit.get(data["unit"]) != data for data in incoming)
    print("Specialist operations:", {d["unit"]: (len(d["summary"]),len(d["details"]),
          sum(x is not None for x in d["local_record_ids"])) for d in incoming}, "changed", changed)
    if not args.apply or not changed:
        return
    backup = pathlib.Path.home() / ".local/share/ems2-rust-backups"
    backup.mkdir(parents=True, exist_ok=True, mode=0o700)
    path = backup / ("specialist-operations-" + datetime.datetime.now(datetime.UTC).strftime("%Y%m%dT%H%M%S%f") + ".json")
    with os.fdopen(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w") as file:
        json.dump(old, file)
    payload = json.dumps(incoming, ensure_ascii=True).replace("'", "''")
    postgres(f"""SET standard_conforming_strings=on; BEGIN;
        SELECT pg_advisory_xact_lock(1805202618);
        INSERT INTO specialist_operation_snapshots
          (unit_code,summary_rows,detail_rows,summary_ids,detail_user_ids,local_record_ids)
        SELECT unit,summary,details,summary_ids,detail_user_ids,local_record_ids
        FROM jsonb_to_recordset('{payload}'::jsonb) AS x(unit text,summary jsonb,details jsonb,
          summary_ids jsonb,detail_user_ids jsonb,local_record_ids jsonb) WHERE true
        ON CONFLICT (unit_code) DO UPDATE SET summary_rows=EXCLUDED.summary_rows,detail_rows=EXCLUDED.detail_rows,
          summary_ids=EXCLUDED.summary_ids,detail_user_ids=EXCLUDED.detail_user_ids,
          local_record_ids=EXCLUDED.local_record_ids,captured_at=CURRENT_TIMESTAMP;
        COMMIT;""")
    print("Snapshot diperbarui. Cadangan privat tersimpan.")


if __name__ == "__main__":
    main()

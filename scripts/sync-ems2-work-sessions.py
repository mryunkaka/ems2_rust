#!/usr/bin/env python3
"""Synchronize read-only EMS2 work history into separate PostgreSQL snapshots."""
import argparse
import collections
import datetime
import json
import os
import pathlib
import subprocess
from ems2_staff_identity import medic_links

ROOT = pathlib.Path(__file__).resolve().parents[1]
UNITS = ("roxwood", "alta")
FIELDS = ("source_id", "source_user_id", "local_user_id", "unit_code", "medic_name",
          "medic_jabatan", "session_start", "session_end", "duration_seconds", "end_reason",
          "source_ended_by_user_id", "session_number")


def postgres(sql):
    result = subprocess.run(
        ["docker", "exec", "-i", "ems2-rust-postgres", "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=sql, text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError("PostgreSQL operation failed; no source data was logged")
    return result.stdout


def normalized(value):
    return (value or "").strip().casefold()


def number(value):
    return int(value) if value is not None else None


def timestamp(value):
    return datetime.datetime.fromisoformat(value).isoformat(sep=" ") if value else None


def session_links(rows, users):
    source_users = {}
    for row in rows:
        if row["user_id"] is None or row["full_name"] is None:
            continue
        source_id = number(row["user_id"])
        source_users[source_id] = {**row, "id": source_id}
    return medic_links(list(source_users.values()), users)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    raw = json.loads(subprocess.check_output(
        ["php", str(ROOT / "scripts/export-ems2-work-sessions.php")], text=True))
    users = json.loads(postgres("""SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT id,full_name,citizen_id,unit_code,kode_nomor_induk_rs,tanggal_masuk,
        tanggal_lahir_ic,no_hp_ic FROM user_rh) x;"""))
    links = session_links(raw, users)
    records = []
    for row in raw:
        unit = normalized(row["unit_code"]) or "roxwood"
        if unit not in UNITS:
            raise ValueError("Unknown source unit; review required")
        source_user = number(row["user_id"])
        linked = links.get(source_user)
        records.append(dict(zip(FIELDS, (
            number(row["id"]), source_user, linked, unit, row["medic_name"] or "",
            row["medic_jabatan"], timestamp(row["session_start"]), timestamp(row["session_end"]),
            number(row["duration_seconds"]), row["end_reason"], number(row["ended_by_user_id"]),
            number(row["session_number"])))))
    incoming = {r["source_id"]: r for r in records}
    if not records or len(incoming) != len(records):
        raise ValueError("Empty export or duplicate source IDs")
    previous = json.loads(postgres("""SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT """ + ",".join(FIELDS) + " FROM ems2_work_session_snapshots) x;"))
    for row in previous:
        row["session_start"] = timestamp(row["session_start"])
        row["session_end"] = timestamp(row["session_end"])
    old = {r["source_id"]: r for r in previous}
    for unit in UNITS:
        before = sum(r["unit_code"] == unit for r in previous)
        after = sum(r["unit_code"] == unit for r in records)
        if not after or (before and after < before * 0.8):
            raise ValueError("Source unit count dropped; review required")
    changed = sum(old.get(key) != value for key, value in incoming.items())
    removed = len(old.keys() - incoming.keys())
    print(f"Work sessions source={len(records)} changed={changed} removed={removed} "
          f"unlinked={sum(r['local_user_id'] is None for r in records)}")
    if not args.apply or not (changed or removed):
        return
    backup = pathlib.Path.home() / ".local/share/ems2-rust-backups"
    backup.mkdir(parents=True, exist_ok=True, mode=0o700)
    path = backup / ("work-sessions-" + datetime.datetime.now(datetime.UTC).strftime("%Y%m%dT%H%M%S%f") + ".json")
    with os.fdopen(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w") as file:
        json.dump(previous, file)
    payload = json.dumps(records, ensure_ascii=True).replace("'", "''")
    columns = ",".join(FIELDS)
    updates = ",".join(f"{f}=EXCLUDED.{f}" for f in FIELDS if f != "source_id")
    current = ",".join(f"ems2_work_session_snapshots.{f}" for f in FIELDS if f != "source_id")
    incoming_values = ",".join(f"EXCLUDED.{f}" for f in FIELDS if f != "source_id")
    postgres(f"""SET standard_conforming_strings=on; BEGIN;
        SELECT pg_advisory_xact_lock(1803202618);
        CREATE TEMP TABLE incoming ON COMMIT DROP AS SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
        AS x(source_id integer,source_user_id integer,local_user_id integer,unit_code text,medic_name text,
        medic_jabatan text,session_start timestamp,session_end timestamp,duration_seconds bigint,end_reason text,
        source_ended_by_user_id integer,session_number integer);
        INSERT INTO ems2_work_session_snapshots ({columns}) SELECT {columns} FROM incoming WHERE true
        ON CONFLICT (source_id) DO UPDATE SET {updates},captured_at=CURRENT_TIMESTAMP
        WHERE ROW({current}) IS DISTINCT FROM ROW({incoming_values});
        DELETE FROM ems2_work_session_snapshots s WHERE NOT EXISTS
          (SELECT 1 FROM incoming i WHERE i.source_id=s.source_id);
        COMMIT;""")
    print("Snapshot diperbarui. Cadangan privat tersimpan.")


if __name__ == "__main__":
    main()

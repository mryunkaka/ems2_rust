#!/usr/bin/env python3
"""Refresh the read-only EMS2 salary history without changing local payments."""
import argparse
import datetime
import json
import os
import pathlib
import subprocess
from ems2_staff_identity import medic_links

ROOT = pathlib.Path(__file__).resolve().parents[1]
FIELDS = ("source_id", "source_medic_id", "medic_user_id", "medic_name", "medic_jabatan",
          "period_start", "period_end", "total_transaksi", "total_item", "total_rupiah",
          "bonus_40", "status", "paid_by", "paid_at", "unit_code")


def postgres(sql):
    result = subprocess.run(["docker", "exec", "-i", "ems2-rust-postgres", "sh", "-c",
        'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=sql, text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError("PostgreSQL salary snapshot operation failed")
    return result.stdout


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    export = json.loads(subprocess.check_output(["php", str(ROOT / "scripts/export-ems2-salaries.php")], text=True))
    users = json.loads(postgres("""SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT id,full_name,citizen_id,unit_code,kode_nomor_induk_rs,tanggal_masuk,
        tanggal_lahir_ic,no_hp_ic FROM user_rh) x;"""))
    links = medic_links(export["users"], users)
    rows = []
    for item in export["rows"]:
        medic = item.pop("medic_user_id")
        medic = int(medic) if medic is not None else None
        item.update(source_id=int(item.pop("id")), source_medic_id=medic, medic_user_id=links.get(medic))
        rows.append(item)
    if not rows or len({r["source_id"] for r in rows}) != len(rows):
        raise ValueError("Empty or duplicate source salary export")
    previous = json.loads(postgres("SELECT coalesce(json_agg(x),'[]') FROM (SELECT " +
        ",".join(FIELDS) + " FROM ems2_current_salary_snapshots) x;"))
    for row in previous:
        if row["paid_at"]:
            row["paid_at"] = row["paid_at"].replace("T", " ")
    old = {r["source_id"]: r for r in previous}
    if previous and len(rows) < len(previous) * 0.8:
        raise ValueError("Source salary count dropped significantly")
    changed = sum(old.get(r["source_id"]) != r for r in rows)
    print(f"Salary snapshots source={len(rows)} changed={changed} unlinked={sum(r['medic_user_id'] is None for r in rows)}")
    if not args.apply or (not changed and len(previous) == len(rows)):
        return
    backup = pathlib.Path.home() / ".local/share/ems2-rust-backups"
    backup.mkdir(parents=True, exist_ok=True, mode=0o700)
    path = backup / ("salary-snapshots-" + datetime.datetime.now(datetime.UTC).strftime("%Y%m%dT%H%M%S%f") + ".json")
    with os.fdopen(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w") as file:
        json.dump(previous, file)
    write_snapshots(rows)
    print("Salary snapshots updated; local payments preserved.")


def write_snapshots(rows):
    if not rows or len({row["source_id"] for row in rows}) != len(rows):
        raise ValueError("Empty or duplicate source salary export")
    payload = json.dumps(rows, ensure_ascii=True).replace("'", "''")
    columns = ",".join(FIELDS)
    updates = ",".join(f"{field}=EXCLUDED.{field}" for field in FIELDS if field != "source_id")
    postgres(f"""SET standard_conforming_strings=on; BEGIN;
      SELECT pg_advisory_xact_lock(1804202619);
      CREATE TEMP TABLE incoming ON COMMIT DROP AS SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
      AS x(source_id integer,source_medic_id integer,medic_user_id integer,medic_name text,medic_jabatan text,
        period_start date,period_end date,total_transaksi integer,total_item integer,total_rupiah integer,
        bonus_40 integer,status text,paid_by text,paid_at timestamp,unit_code text);
      INSERT INTO ems2_salary_snapshots ({columns}) SELECT {columns} FROM incoming WHERE true
        ON CONFLICT (source_id) DO UPDATE SET {updates},captured_at=CURRENT_TIMESTAMP,
          source_present=true,source_missing_at=NULL;
      UPDATE ems2_salary_snapshots s SET source_present=false,source_missing_at=CURRENT_TIMESTAMP
        WHERE source_present AND NOT EXISTS (SELECT 1 FROM incoming i WHERE i.source_id=s.source_id);
      COMMIT;""")


if __name__ == "__main__":
    main()

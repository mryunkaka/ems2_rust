#!/usr/bin/env python3
"""Synchronize read-only EMS2 pharmacy audit sales without changing local sales."""
import argparse
import datetime
import json
import os
import pathlib
import subprocess
from ems2_staff_identity import medic_links

ROOT = pathlib.Path(__file__).resolve().parents[1]
FIELDS = ("source_id", "tx_hash", "unit_code", "source_medic_id", "local_medic_id",
          "medic_name", "consumer_name", "package_name", "price", "created_at",
          "source_unit_code", "qty_bandage", "qty_ifaks", "qty_painkiller", "medic_jabatan", "synced_to_sheet")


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



def timestamp(value):
    return datetime.datetime.fromisoformat(value).isoformat(sep=" ")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    export = json.loads(subprocess.check_output(
        ["php", str(ROOT / "scripts/export-ems2-pharmacy-audit.php")], text=True))
    users = json.loads(postgres("""SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT id,full_name,citizen_id,unit_code,kode_nomor_induk_rs,tanggal_masuk,
        tanggal_lahir_ic,no_hp_ic FROM user_rh) x;"""))
    links = medic_links(export["users"], users)
    records = []
    for row in export["sales"]:
        unit = normalized(row["unit_code"]) or "roxwood"
        if unit not in ("roxwood", "alta"):
            raise ValueError("Unknown source unit")
        medic = int(row["medic_user_id"]) if row["medic_user_id"] is not None else None
        records.append(dict(zip(FIELDS, (
            int(row["id"]), row["tx_hash"], unit, medic, links.get(medic),
            row["medic_name"], row["consumer_name"], row["package_name"], int(row["price"]),
            timestamp(row["created_at"]), normalized(row["unit_code"]) or None,
            int(row["qty_bandage"] or 0), int(row["qty_ifaks"] or 0), int(row["qty_painkiller"] or 0),
            row["medic_jabatan"], int(row["synced_to_sheet"] or 0)))))
    incoming = {r["source_id"]: r for r in records}
    if not records or len(incoming) != len(records) or len({r["tx_hash"] for r in records}) != len(records):
        raise ValueError("Empty export or duplicate source keys")
    previous = json.loads(postgres("SELECT coalesce(json_agg(x),'[]') FROM (SELECT " +
        ",".join(FIELDS) + " FROM ems2_pharmacy_audit_sales) x;"))
    for row in previous:
        row["created_at"] = timestamp(row["created_at"])
    old = {r["source_id"]: r for r in previous}
    for unit in ("roxwood", "alta"):
        before = sum(r["unit_code"] == unit for r in previous)
        after = sum(r["unit_code"] == unit for r in records)
        if before and after < before * 0.8:
            raise ValueError("Source count dropped significantly; review required")
    changed = sum(old.get(k) != v for k, v in incoming.items())
    removed = len(old.keys() - incoming.keys())
    print(f"Pharmacy audit sales source={len(records)} changed={changed} removed={removed} "
          f"unlinked={sum(r['local_medic_id'] is None for r in records)}")
    if not args.apply or not (changed or removed):
        return
    backup = pathlib.Path.home() / ".local/share/ems2-rust-backups"
    backup.mkdir(parents=True, exist_ok=True, mode=0o700)
    path = backup / ("pharmacy-audit-sales-" + datetime.datetime.now(datetime.UTC).strftime("%Y%m%dT%H%M%S%f") + ".json")
    with os.fdopen(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w") as file:
        json.dump(previous, file)
    payload = json.dumps(records, ensure_ascii=True).replace("'", "''")
    columns = ",".join(FIELDS)
    updates = ",".join(f"{f}=EXCLUDED.{f}" for f in FIELDS if f != "source_id")
    current = ",".join(f"ems2_pharmacy_audit_sales.{f}" for f in FIELDS if f != "source_id")
    new = ",".join(f"EXCLUDED.{f}" for f in FIELDS if f != "source_id")
    postgres(f"""SET standard_conforming_strings=on; BEGIN;
        SELECT pg_advisory_xact_lock(1804202618);
        CREATE TEMP TABLE incoming ON COMMIT DROP AS SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
        AS x(source_id integer,tx_hash text,unit_code text,source_medic_id integer,local_medic_id integer,
        medic_name text,consumer_name text,package_name text,price integer,created_at timestamp,
        source_unit_code text,qty_bandage integer,qty_ifaks integer,qty_painkiller integer,medic_jabatan text,
        synced_to_sheet smallint);
        INSERT INTO ems2_pharmacy_audit_sales ({columns}) SELECT {columns} FROM incoming WHERE true
        ON CONFLICT (source_id) DO UPDATE SET {updates},captured_at=CURRENT_TIMESTAMP
        WHERE ROW({current}) IS DISTINCT FROM ROW({new});
        DELETE FROM ems2_pharmacy_audit_sales s WHERE NOT EXISTS
          (SELECT 1 FROM incoming i WHERE i.source_id=s.source_id);
        COMMIT;""")
    print("Snapshot diperbarui. Cadangan privat tersimpan.")


if __name__ == "__main__":
    main()

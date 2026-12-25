#!/usr/bin/env python3
"""Import new EMS2 pharmacy sales without overwriting or resurrecting local records."""
import argparse
import datetime
import json
import os
from pathlib import Path
import subprocess
from ems2_staff_identity import medic_links

ROOT = Path(__file__).resolve().parents[1]
FIELDS = ("source_id", "tx_hash", "consumer_name", "medic_name", "medic_user_id", "medic_jabatan",
          "unit_code", "package_id", "package_name", "price", "original_price", "cooperation_discount_amount",
          "qty_bandage", "qty_ifaks", "qty_painkiller", "keterangan", "created_at", "identity_id",
          "cooperation_id", "cooperation_member_id", "cooperation_period_type", "cooperation_period_key",
          "cooperation_claimed_free", "synced_to_sheet")
REFERENCES = {
    "medic_user_id": ("users", "user_rh"),
    "cooperation_member_id": ("members", "general_affair_cooperation_members"),
}


def postgres(container, sql):
    result = subprocess.run(["docker", "exec", "-i", container, "sh", "-c",
        'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=sql, text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError("PostgreSQL pharmacy sales synchronization failed; no data logged")
    return result.stdout


def norm(value):
    return str(value or "").strip().casefold()


def unit(value):
    return norm(value) or "roxwood"


def unique_index(rows, key):
    result = {}
    for row in rows:
        k = key(row)
        result[k] = row if k not in result else None
    return result


def dangling_legacy_links(source, target, linked_rows, field="medic_user_id"):
    collection, _ = REFERENCES[field]
    source_sales = {int(row["id"]): row for row in source["sales"]}
    source_users = {int(row["id"]) for row in source[collection]}
    local_users = {int(row["id"]) for row in target[collection]}
    repairs = []
    for row in linked_rows:
        sale = source_sales.get(int(row["source_id"]))
        medic = row[field]
        if not sale or medic is None or row["audit_origin"] != "legacy":
            continue
        source_medic = sale[field]
        if (source_medic is not None and int(source_medic) == int(medic)
                and int(source_medic) not in source_users and int(medic) not in local_users
                and sale["tx_hash"].strip() == row["tx_hash"].strip()):
            repairs.append({"source_id": int(row["source_id"]), "sale_id": int(row["sale_id"]),
                            "tx_hash": row["tx_hash"], field: int(medic)})
    return repairs


def repair_dangling_links(container, repairs, field="medic_user_id"):
    if not repairs:
        return
    _, table = REFERENCES[field]
    backup = Path.home() / ".local/share/ems2-rust-backups"
    backup.mkdir(parents=True, exist_ok=True, mode=0o700)
    path = backup / ("pharmacy-dangling-" + field + "-" + datetime.datetime.now(datetime.UTC).strftime("%Y%m%dT%H%M%S%f") + ".json")
    with os.fdopen(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w") as file:
        json.dump(repairs, file)
    payload = json.dumps(repairs, ensure_ascii=True).replace("'", "''")
    result = postgres(container, f"""SET standard_conforming_strings=on; BEGIN;
      SELECT pg_advisory_xact_lock(1804202621) IS NOT NULL;
      CREATE TEMP TABLE repairs ON COMMIT DROP AS SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
        AS x(source_id integer,sale_id integer,tx_hash text,{field} integer);
      WITH fixed AS (
        UPDATE sales s SET {field}=NULL FROM repairs r
        WHERE s.id=r.sale_id AND s.tx_hash=r.tx_hash AND s.{field}=r.{field}
          AND s.audit_origin='legacy' AND NOT EXISTS (SELECT 1 FROM {table} u WHERE u.id=s.{field})
          AND EXISTS (SELECT 1 FROM ems2_pharmacy_sale_links l WHERE l.source_id=r.source_id
            AND l.local_sale_id=s.id AND l.tx_hash=s.tx_hash)
        RETURNING s.id
      ) SELECT 'repaired=' || count(*) FROM fixed;
      COMMIT;""")
    print(result.strip(), "Cadangan privat tersimpan.")


def build_imports(source, target, existing_hashes, linked):
    packages = unique_index(target["packages"], lambda r: (norm(r["name"]), unit(r["unit_code"])))
    identities = unique_index(target["identities"], lambda r: norm(r["citizen_id"]))
    staff_links = medic_links(source["users"], target["users"])
    institutions = unique_index(target["cooperations"], lambda r: (norm(r["institution_name"]), unit(r["unit_code"])))
    members = unique_index(target["members"], lambda r: (r["cooperation_id"], norm(r["citizen_id"])))
    sp = {int(r["id"]): r for r in source["packages"]}
    si = {int(r["id"]): r for r in source["identities"]}
    sc = {int(r["id"]): r for r in source["cooperations"]}
    sm = {int(r["id"]): r for r in source["members"]}
    incoming, skipped = [], 0
    for sale in source["sales"]:
        sid, tx_hash = int(sale["id"]), sale["tx_hash"].strip()
        if sid in linked:
            if linked[sid] != tx_hash:
                raise ValueError("Source sale ID changed its transaction hash")
            continue
        if tx_hash in existing_hashes:
            continue
        u = unit(sale["unit_code"])
        package = sp.get(int(sale["package_id"]))
        local_package = packages.get((norm(package["name"]), unit(package["unit_code"]))) if package else None
        if u not in ("roxwood", "alta") or not local_package or unit(local_package["unit_code"]) != u or sale["consumer_id"] is not None:
            skipped += 1
            continue
        local_medic_id = staff_links.get(int(sale["medic_user_id"])) if sale["medic_user_id"] is not None else None
        identity = si.get(int(sale["identity_id"])) if sale["identity_id"] is not None else None
        local_identity = identities.get(norm(identity["citizen_id"])) if identity else None
        if sale["identity_id"] is not None and not local_identity:
            skipped += 1
            continue
        local_coop = local_member = None
        if sale["cooperation_id"] is not None:
            coop = sc.get(int(sale["cooperation_id"]))
            local_coop = institutions.get((norm(coop["institution_name"]), unit(coop["unit_code"]))) if coop else None
            member = sm.get(int(sale["cooperation_member_id"])) if sale["cooperation_member_id"] is not None else None
            if member and local_coop and int(member["cooperation_id"]) == int(sale["cooperation_id"]):
                local_member = members.get((local_coop["id"], norm(member["citizen_id"])))
            if not local_coop or (member is not None and not local_member):
                skipped += 1
                continue
        elif sale["cooperation_member_id"] is not None:
            skipped += 1
            continue
        row = {k: sale[k] for k in FIELDS if k in sale}
        row.update(source_id=sid, tx_hash=tx_hash, medic_user_id=local_medic_id,
            unit_code=u, package_id=local_package["id"], identity_id=local_identity["id"] if local_identity else None,
            cooperation_id=local_coop["id"] if local_coop else None,
            cooperation_member_id=local_member["id"] if local_member else None)
        incoming.append(row)
    return incoming, skipped


def apply_imports(container, source, incoming):
    keys = [{"source_id": int(r["id"]), "tx_hash": r["tx_hash"].strip(),
             "source_member_id": r.get("cooperation_member_id")} for r in source["sales"]]
    def payload(value):
        return json.dumps(value, ensure_ascii=True).replace("'", "''")
    columns = ",".join(FIELDS[1:])
    result = postgres(container, f"""SET standard_conforming_strings=on; BEGIN;
      SELECT pg_advisory_xact_lock(1804202621) IS NOT NULL;
      CREATE TEMP TABLE keys ON COMMIT DROP AS SELECT * FROM jsonb_to_recordset('{payload(keys)}'::jsonb)
        AS x(source_id integer,tx_hash text,source_member_id integer);
      CREATE TEMP TABLE incoming ON COMMIT DROP AS SELECT * FROM jsonb_to_recordset('{payload(incoming)}'::jsonb)
        AS x(source_id integer,tx_hash text,consumer_name text,medic_name text,medic_user_id integer,
        medic_jabatan text,unit_code text,package_id integer,package_name text,price integer,original_price integer,
        cooperation_discount_amount integer,qty_bandage integer,qty_ifaks integer,qty_painkiller integer,
        keterangan text,created_at timestamp,identity_id integer,cooperation_id integer,cooperation_member_id integer,
        cooperation_period_type text,cooperation_period_key text,cooperation_claimed_free smallint,synced_to_sheet smallint);
      DO $$ BEGIN
        IF EXISTS (SELECT 1 FROM keys k JOIN ems2_pharmacy_sale_links l ON l.source_id=k.source_id WHERE l.tx_hash<>k.tx_hash)
        THEN RAISE EXCEPTION 'Source transaction identity changed'; END IF;
        IF EXISTS (SELECT 1 FROM keys k JOIN ems2_pharmacy_sale_links l ON l.tx_hash=k.tx_hash WHERE l.source_id<>k.source_id)
        THEN RAISE EXCEPTION 'Source transaction hash reused'; END IF;
      END $$;
      WITH added AS (
        INSERT INTO sales ({columns},audit_origin) SELECT {columns},'legacy' FROM incoming i
        WHERE NOT EXISTS (SELECT 1 FROM ems2_pharmacy_sale_links l WHERE l.source_id=i.source_id)
        ON CONFLICT (tx_hash) DO NOTHING RETURNING id
      ) SELECT 'inserted=' || count(*) FROM added;
      INSERT INTO ems2_pharmacy_sale_links(source_id,tx_hash,local_sale_id,source_member_id)
        SELECT k.source_id,k.tx_hash,s.id,k.source_member_id FROM keys k JOIN sales s ON s.tx_hash=k.tx_hash
        ON CONFLICT (source_id) DO UPDATE SET source_member_id=EXCLUDED.source_member_id
        WHERE ems2_pharmacy_sale_links.source_member_id IS DISTINCT FROM EXCLUDED.source_member_id;
      COMMIT;""")
    return result.strip()



def load_target(container):
    def rows(sql):
        return json.loads(postgres(container, "SELECT coalesce(json_agg(x),'[]') FROM (" + sql + ") x;"))
    return {
        "packages": rows("SELECT id,name,unit_code FROM packages"),
        "identities": rows("SELECT id,citizen_id FROM identity_master"),
        "users": rows("SELECT id,full_name,citizen_id,unit_code,kode_nomor_induk_rs,tanggal_masuk,tanggal_lahir_ic,no_hp_ic FROM user_rh"),
        "cooperations": rows("SELECT id,institution_name,unit_code FROM general_affair_cooperations"),
        "members": rows("SELECT id,cooperation_id,citizen_id FROM general_affair_cooperation_members")
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    source = json.loads(subprocess.check_output(["php", str(ROOT / "scripts/export-ems2-pharmacy-sales.php")], text=True))
    if not source["sales"] or len({r["id"] for r in source["sales"]}) != len(source["sales"]) or len({r["tx_hash"].strip() for r in source["sales"]}) != len(source["sales"]):
        raise ValueError("Empty or duplicate source sales")
    def rows(sql):
        return json.loads(postgres(args.container, "SELECT coalesce(json_agg(x),'[]') FROM (" + sql + ") x;"))
    target = load_target(args.container)
    existing = {r["tx_hash"].strip() for r in rows("SELECT tx_hash FROM sales")}
    link_rows = rows("SELECT source_id,tx_hash,source_member_id FROM ems2_pharmacy_sale_links")
    linked = {r["source_id"]: r["tx_hash"] for r in link_rows}
    member_ids = {r["source_id"]: r["source_member_id"] for r in link_rows}
    provenance_changed = any(int(r["id"]) in member_ids and
        (int(r["cooperation_member_id"]) if r.get("cooperation_member_id") is not None else None)
        != member_ids[int(r["id"])] for r in source["sales"])
    linked_sales = rows("""SELECT l.source_id,s.id AS sale_id,s.tx_hash,s.medic_user_id,s.cooperation_member_id,s.audit_origin
        FROM ems2_pharmacy_sale_links l JOIN sales s ON s.id=l.local_sale_id AND s.tx_hash=l.tx_hash""")
    repairs = {field: dangling_legacy_links(source, target, linked_sales, field) for field in REFERENCES}
    incoming, skipped = build_imports(source, target, existing, linked)
    print(f"Source={len(source['sales'])} new={len(incoming)} unresolved={skipped} linked={len(linked)} "
          f"dangling={sum(map(len, repairs.values()))}")
    if args.apply:
        for field, entries in repairs.items():
            repair_dangling_links(args.container, entries, field)
    if not args.apply or (not incoming and not provenance_changed and all(int(r["id"]) in linked for r in source["sales"])):
        return
    print(apply_imports(args.container, source, incoming))


if __name__ == "__main__":
    main()

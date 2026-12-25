#!/usr/bin/env python3
"""Import read-only batch observations from saved EMS2 generator pages."""
import argparse
import json
import re
import runpy
import subprocess

parser = argparse.ArgumentParser()
parser.add_argument("--pattern", required=True, help="Path pattern containing {batch}")
parser.add_argument("--unit", choices=("roxwood", "alta"), required=True)
parser.add_argument("--docker-container", required=True)
parser.add_argument("--apply", action="store_true")
args = parser.parse_args()
helpers = runpy.run_path("scripts/fetch-ems2-medical-record-snapshots.py")
parse, compact = helpers["parse"], helpers["compact"]
snapshots = []
for batch in range(1, 27):
    with open(args.pattern.format(batch=batch)) as f:
        page = f.read()
    start = page.find('<section class="content">')
    end = page.find("</section>", start)
    if start < 0 or end < 0:
        raise ValueError("Halaman sumber tidak valid")
    section = page[start:end]
    if f"{args.unit.title()} Hospital" not in section:
        raise ValueError(f"Unit batch {batch} tidak cocok")
    root = parse(section)
    registered = re.search(r"Medis Terdaftar Batch \d+</div>\s*<div[^>]*>(\d+)", section)
    online = re.search(r"Medis Online Batch \d+</div>\s*<div[^>]*>(\d+)", section)
    managers = re.search(r"Manager Online Tersedia</div>\s*<div[^>]*>(\d+)", section)
    if not all((registered, online, managers)):
        raise ValueError(f"Ringkasan batch {batch} tidak ditemukan")
    members = []
    for card in root.find("card"):
        headers = [c for c in card.children if getattr(c, "has", lambda _: False)("card-header")]
        if not headers:
            continue
        heading = compact(headers[0])
        if not (heading.startswith(f"Online Batch {batch} (") or
                heading.startswith(f"Belum Online Batch {batch} (")):
            continue
        is_online = heading.startswith("Online ")
        for name in card.find("font-semibold"):
            parent = next((node for node in card.find("p-3")
                           if name in list(node.find("font-semibold"))), None)
            if parent is None:
                raise ValueError("Struktur anggota tidak dikenal")
            meta = list(parent.find("meta-text"))
            members.append({"name": compact(name), "position": compact(meta[0]).split(" • ", 1)[-1] if meta else "",
                            "online": is_online})
    if sum(m["online"] for m in members) != int(online[1]):
        raise ValueError(f"Jumlah online batch {batch} tidak cocok")
    snapshots.append({"unit": args.unit, "batch": batch, "data": {
        "registered": int(registered[1]), "online": int(online[1]),
        "managers_online": int(managers[1]), "members": members}})
print("Batch", len(snapshots), "anggota tercantum", sum(len(s["data"]["members"]) for s in snapshots))
if args.apply:
    payload = json.dumps(snapshots, ensure_ascii=True).replace("'", "''")
    sql = f"""SET standard_conforming_strings=on; BEGIN;
    INSERT INTO training_group_source_snapshots (unit_code,batch,data)
    SELECT unit,batch,data FROM jsonb_to_recordset('{payload}'::jsonb) AS x(unit text,batch integer,data jsonb)
    ON CONFLICT (unit_code,batch) DO UPDATE SET data=EXCLUDED.data,captured_at=CURRENT_TIMESTAMP;
    COMMIT;"""
    subprocess.run(["docker", "exec", "-i", args.docker_container, "sh", "-c",
                    'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB"'],
                   input=sql, text=True, stdout=subprocess.DEVNULL, check=True)

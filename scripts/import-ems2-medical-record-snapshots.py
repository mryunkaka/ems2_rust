#!/usr/bin/env python3
"""Import reviewed source snapshots without modifying clinical records or user accounts."""
import argparse
import datetime
import json
import runpy
import subprocess

parser = argparse.ArgumentParser()
parser.add_argument("--input", required=True)
parser.add_argument("--overlay")
parser.add_argument("--list-html", required=True)
parser.add_argument("--docker-container")
parser.add_argument("--apply", action="store_true")
args = parser.parse_args()
with open(args.input) as f:
    data = json.load(f)
unit = data["unit"]
if unit not in ("roxwood", "alta"):
    raise ValueError("Unit tidak valid")
source_parser = runpy.run_path("scripts/fetch-ems2-medical-record-snapshots.py")
with open(args.list_html) as f:
    listing = source_parser["list_records"](source_parser["parse"](f.read()))
by_id = {r["source_id"]: r for r in data["records"]}
if args.overlay:
    with open(args.overlay) as f:
        overlay = json.load(f)
    if overlay["unit"] != unit:
        raise ValueError("Unit overlay berbeda")
    by_id.update({r["source_id"]: r for r in overlay["records"]})
records = []
for row in listing:
    existing = by_id.get(row["source_id"])
    if existing and existing["cells"] != row["cells"]:
        raise ValueError("Daftar sumber berubah sejak pengambilan")
    record = existing or {**row, "detail_error": "Kode detail sumber tidak cocok"}
    code = row["cells"][1].split()[0]
    created = datetime.datetime.strptime(row["cells"][0], "%d/%m/%Y %H:%M").isoformat()
    records.append({"unit": unit, "id": row["source_id"], "code": code,
                    "created": created, "data": record})
if len({r["id"] for r in records}) != len(records) or not records:
    raise ValueError("ID sumber kosong atau duplikat")
print("Total", len(records), "detail", len(by_id), "daftar saja", len(records) - len(by_id))
if not args.apply:
    raise SystemExit()
payload = json.dumps(records, ensure_ascii=True).replace("'", "''")
sql = f"""SET standard_conforming_strings=on; BEGIN;
INSERT INTO medical_record_source_snapshots (unit_code,source_id,record_code,source_created_at,data)
SELECT unit,id,code,created::timestamp,data FROM jsonb_to_recordset('{payload}'::jsonb)
AS x(unit text,id integer,code text,created text,data jsonb)
ON CONFLICT (unit_code,source_id) DO UPDATE SET record_code=EXCLUDED.record_code,
source_created_at=EXCLUDED.source_created_at,data=EXCLUDED.data,captured_at=CURRENT_TIMESTAMP;
COMMIT;"""
command = ["psql", "-v", "ON_ERROR_STOP=1"]
if args.docker_container:
    command = ["docker", "exec", "-i", args.docker_container, "sh", "-c",
               'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB"']
subprocess.run(command, input=sql, text=True, check=True, stdout=subprocess.DEVNULL)

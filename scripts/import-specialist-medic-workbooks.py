#!/usr/bin/env python3
"""Attach source Excel rows to previously imported specialist snapshots."""
import argparse
import json
import re
import subprocess
import xml.etree.ElementTree as ET
import zipfile

NS = {"m": "http://schemas.openxmlformats.org/spreadsheetml/2006/main"}
HEADERS = ["No", "Nama", "Nomor Induk RS", "NIK", "No. HP", "Jenis Kelamin", "Jabatan", "Batch",
           "Status", "Tanggal Masuk/Naik", "Tenure (Hari)", "Kelengkapan Syarat", "Dokumen Tersedia"]


def read_rows(path):
    with zipfile.ZipFile(path) as archive:
        strings = []
        if "xl/sharedStrings.xml" in archive.namelist():
            strings = ["".join(e.itertext()) for e in
                       ET.fromstring(archive.read("xl/sharedStrings.xml")).findall("m:si", NS)]
        sheet = ET.fromstring(archive.read("xl/worksheets/sheet1.xml"))
    result = []
    for row in sheet.findall(".//m:row", NS):
        values = {}
        for cell in row.findall("m:c", NS):
            value = cell.find("m:v", NS)
            value = value.text if value is not None else "".join(cell.itertext())
            if cell.get("t") == "s" and value:
                value = strings[int(value)]
            column = "".join(c for c in cell.get("r", "") if c.isalpha())
            values[column] = value
        cells = [values.get(chr(c), "") for c in range(65, 78)]
        if row.get("r") == "4" and cells != HEADERS:
            raise ValueError("Header Excel sumber tidak cocok")
        if int(row.get("r")) >= 5 and len(values) == 13 and cells[0].isdigit():
            result.append(cells)
    if not result or len({r[0] for r in result}) != len(result):
        raise ValueError("Baris Excel kosong atau duplikat")
    return result


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--input", action="append", required=True, metavar="UNIT=XLSX")
    parser.add_argument("--docker-container")
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    records = []
    for item in args.input:
        unit, path = item.split("=", 1)
        if not re.fullmatch(r"[a-z0-9_-]+", unit):
            raise ValueError("Kode unit tidak valid")
        records.extend({"unit": unit, "number": int(c[0]), "name": c[1],
                        "citizen": None if c[3] in ("", "-") else c[3], "cells": c}
                       for c in read_rows(path))
    print("Baris Excel", len(records))
    if not args.apply:
        return
    payload = json.dumps(records, ensure_ascii=False).replace("'", "''")
    sql = f"""BEGIN;
    CREATE TEMP TABLE incoming ON COMMIT DROP AS
    SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
    AS x(unit text,number integer,name text,citizen text,cells jsonb);
    DO $$ DECLARE n integer; BEGIN
      UPDATE specialist_medic_snapshots s SET export_cells=i.cells
      FROM incoming i WHERE s.unit_code=i.unit AND s.source_row=i.number
        AND s.full_name=i.name AND s.citizen_id IS NOT DISTINCT FROM i.citizen;
      GET DIAGNOSTICS n=ROW_COUNT;
      IF n<>(SELECT count(*) FROM incoming) THEN RAISE EXCEPTION 'Snapshot mismatch'; END IF;
    END $$;
    COMMIT;"""
    command = ["psql", "-v", "ON_ERROR_STOP=1"]
    if args.docker_container:
        command = ["docker", "exec", "-i", args.docker_container, "sh", "-c",
                   'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB"']
    subprocess.run(command, input=sql, text=True, check=True, stdout=subprocess.DEVNULL)


if __name__ == "__main__":
    main()

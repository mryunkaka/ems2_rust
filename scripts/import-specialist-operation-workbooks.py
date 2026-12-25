#!/usr/bin/env python3
"""Import source operation reports as unit-scoped, read-only snapshots."""
import argparse
import json
import re
import subprocess
import xml.etree.ElementTree as ET
import zipfile

NS = {"m": "http://schemas.openxmlformats.org/spreadsheetml/2006/main"}
HEADERS = [
    ["No", "Tenaga Medis", "Jabatan", "DPJP Mayor", "DPJP Minor", "Asisten Mayor",
     "Asisten Minor", "Total DPJP", "Total Asisten", "Total Operasi", "Rekam Medis"],
    ["No", "Tanggal Operasi", "No. Rekam Medis", "Tenaga Medis", "Jabatan", "Peran",
     "Jenis Operasi", "Pasien / Pekerjaan"],
]


def read_sheet(archive, number, strings):
    result = []
    for row in ET.fromstring(archive.read(f"xl/worksheets/sheet{number}.xml")).findall(".//m:row", NS):
        cells = {}
        for cell in row.findall("m:c", NS):
            value = cell.find("m:v", NS)
            value = value.text if value is not None else "".join(cell.itertext())
            if cell.get("t") == "s" and value:
                value = strings[int(value)]
            column = "".join(c for c in cell.get("r", "") if c.isalpha())
            cells[column] = value or ""
        values = [cells.get(chr(65 + i), "") for i in range(len(HEADERS[number - 1]))]
        if row.get("r") == "4" and values != HEADERS[number - 1]:
            raise ValueError("Header workbook tidak cocok")
        if int(row.get("r")) >= 5 and values[0].isdigit():
            result.append(values)
    if not result or len({r[0] for r in result}) != len(result):
        raise ValueError("Baris kosong atau duplikat")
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
        with zipfile.ZipFile(path) as archive:
            strings = []
            if "xl/sharedStrings.xml" in archive.namelist():
                strings = ["".join(e.itertext()) for e in
                           ET.fromstring(archive.read("xl/sharedStrings.xml")).findall("m:si", NS)]
            summary = read_sheet(archive, 1, strings)
            details = read_sheet(archive, 2, strings)
        records.append({"unit": unit, "summary": summary, "details": details})
        print(unit, "ringkasan", len(summary), "detail", len(details))
    if not args.apply:
        return
    payload = json.dumps(records, ensure_ascii=False).replace("'", "''")
    sql = f"""BEGIN;
    INSERT INTO specialist_operation_snapshots (unit_code,summary_rows,detail_rows)
    SELECT unit,summary,details FROM jsonb_to_recordset('{payload}'::jsonb)
    AS x(unit text,summary jsonb,details jsonb)
    ON CONFLICT (unit_code) DO UPDATE SET summary_rows=EXCLUDED.summary_rows,
      detail_rows=EXCLUDED.detail_rows,captured_at=CURRENT_TIMESTAMP;
    COMMIT;"""
    command = ["psql", "-v", "ON_ERROR_STOP=1"]
    if args.docker_container:
        command = ["docker", "exec", "-i", args.docker_container, "sh", "-c",
                   'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB"']
    subprocess.run(command, input=sql, text=True, check=True, stdout=subprocess.DEVNULL)


if __name__ == "__main__":
    main()

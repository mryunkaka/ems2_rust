#!/usr/bin/env python3
"""Import authenticated EMS2 Specialist Medical Staff HTML exports into PostgreSQL."""
import argparse
import datetime
import json
import re
import subprocess
from html.parser import HTMLParser
from pathlib import Path


class Tables(HTMLParser):
    def __init__(self):
        super().__init__()
        self.tables = []
        self.table = self.row = self.cell = None

    def handle_starttag(self, tag, attrs):
        if tag == "table":
            self.table = []
            self.tables.append(self.table)
        elif tag == "tr" and self.table is not None:
            self.row = []
        elif tag in ("th", "td") and self.row is not None:
            self.cell = []

    def handle_data(self, data):
        if self.cell is not None:
            self.cell.append(data)

    def handle_endtag(self, tag):
        if tag in ("th", "td") and self.cell is not None:
            self.row.append(" ".join("".join(self.cell).split()))
            self.cell = None
        elif tag == "tr" and self.row is not None:
            self.table.append(self.row)
            self.row = None
        elif tag == "table":
            self.table = None


POSITIONS = {
    "Paramedic": "paramedic", "Co. Asst": "co_asst", "Trainee": "trainee",
    "Dokter Umum": "general_practitioner", "Dokter Spesialis": "specialist",
}
MONTHS = dict(zip(
    ("Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des"),
    range(1, 13),
))
STATUSES = {"Available": "Available", "Resigned": "Resign", "Inactive": "Tidak Aktif", "Cuti": "Cuti"}


def optional(value):
    return None if value in ("", "-", "—") else value


def parse_date(value):
    if optional(value) is None:
        return None
    day, month, year = value.split()
    return datetime.date(2000 + int(year), MONTHS[month], int(day)).isoformat()


def parse_snapshot(unit, path):
    parser = Tables()
    parser.feed(Path(path).read_text())
    table = next((t for t in parser.tables if t and t[0] == [
        "No", "Nama", "NIK", "No. HP", "Jenis Kelamin", "Jabatan", "Batch", "Status",
        "Tanggal Masuk", "Tenure (Hari)", "Dokumen",
    ]), None)
    if table is None:
        raise ValueError("Header tabel sumber tidak cocok")
    records = []
    for row in table[1:]:
        if len(row) != 11:
            raise ValueError("Jumlah kolom sumber tidak cocok")
        number, name, citizen, phone, gender, position, batch, status, joined, tenure, documents = row
        records.append({
            "unit_code": unit, "source_row": int(number), "full_name": name,
            "citizen_id": optional(citizen), "phone": optional(phone), "gender": optional(gender),
            "position": POSITIONS[position], "batch": int(batch) if optional(batch) else None,
            "status": STATUSES[status], "joined": parse_date(joined),
            "tenure": int(tenure), "documents": optional(documents) or "",
        })
    if not records or len({r["source_row"] for r in records}) != len(records):
        raise ValueError("Snapshot kosong atau nomor baris ganda")
    return records


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--input", action="append", required=True, metavar="UNIT=HTML")
    parser.add_argument("--docker-container")
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    records = []
    for item in args.input:
        unit, path = item.split("=", 1)
        if not re.fullmatch(r"[a-z0-9_-]+", unit):
            raise ValueError("Kode unit tidak valid")
        records.extend(parse_snapshot(unit, path))
    print("Baris terverifikasi", len(records))
    if not args.apply:
        return
    payload = json.dumps(records, ensure_ascii=False).replace("'", "''")
    sql = f"""BEGIN;
    INSERT INTO specialist_medic_snapshots
      (unit_code,source_row,full_name,citizen_id,phone,gender,position,batch,status,joined,tenure,documents)
    SELECT unit_code,source_row,full_name,citizen_id,phone,gender,position,batch,status,joined,tenure,documents
    FROM jsonb_to_recordset('{payload}'::jsonb) AS x(unit_code text,source_row integer,full_name text,
      citizen_id text,phone text,gender text,position text,batch integer,status text,joined date,tenure integer,documents text);
    COMMIT;"""
    command = ["psql", "-v", "ON_ERROR_STOP=1"]
    if args.docker_container:
        command = ["docker", "exec", "-i", args.docker_container, "sh", "-c",
                   'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB"']
    subprocess.run(command, input=sql, text=True, check=True, stdout=subprocess.DEVNULL)


if __name__ == "__main__":
    main()

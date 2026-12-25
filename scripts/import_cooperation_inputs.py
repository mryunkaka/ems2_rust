"""Import an authenticated EMS cooperation table export. Dry run unless --apply is supplied."""
import argparse
import datetime
import json
import re
import subprocess
from html.parser import HTMLParser


class CooperationTable(HTMLParser):
    def __init__(self):
        super().__init__()
        self.in_table = False
        self.row = None
        self.cell = None
        self.rows = []

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if tag == "table" and attrs.get("id") == "gaCooperationInputTable":
            self.in_table = True
        elif self.in_table and tag == "tr":
            self.row = []
        elif self.in_table and self.row is not None and tag == "td":
            self.cell = {"text": [], "attrs": []}
        elif self.cell is not None:
            self.cell["attrs"].append(attrs)

    def handle_data(self, data):
        if self.cell is not None and data.strip():
            self.cell["text"].append(data.strip())

    def handle_endtag(self, tag):
        if tag == "td" and self.cell is not None:
            self.row.append(self.cell)
            self.cell = None
        elif tag == "tr" and self.row is not None:
            if self.row:
                self.rows.append(self.row)
            self.row = None
        elif tag == "table" and self.in_table:
            self.in_table = False


def literal(value):
    if value is None:
        return "NULL"
    return "'" + str(value).replace("\x00", "").replace("'", "''") + "'"


def parse(path):
    parser = CooperationTable()
    with open(path, encoding="utf-8") as file:
        parser.feed(file.read())
    result = []
    for row in parser.rows:
        if len(row) != 12:
            raise ValueError("Unexpected cooperation table columns")
        cells = [" ".join(" ".join(c["text"]).split()) for c in row]
        source_id = next((a.get("value") for a in row[11]["attrs"] if a.get("name") == "record_id"), None)
        if not source_id or not source_id.isdigit():
            raise ValueError("Missing source ID")
        date = datetime.datetime.strptime(cells[2], "%d %b %Y %H:%M").isoformat(" ")
        status = {"PENDING": "pending", "VERIFIKASI": "review", "SUDAH BAYAR": "paid",
                  "PAID": "paid", "AKTIF": "active", "ARSIP": "archived"}.get(cells[9])
        if not status:
            raise ValueError("Unknown source status")
        total = re.search(r"Total:\s*\$([\d.]+)", cells[7])
        if not total:
            raise ValueError("Missing medicine total")
        period = next((p for label, p in [("Per Hari", "daily"), ("Per Minggu", "weekly"), ("Per Bulan", "monthly")] if label.lower() in cells[4].lower()), None)
        if not period:
            raise ValueError("Unknown period")
        medicine = re.sub(r"\s*Total:\s*\$[\d.]+.*$", "", cells[7]).strip()
        snapshot = json.dumps({"period": period, "medicine": medicine, "source_setting": cells[4]}, ensure_ascii=False)
        result.append((int(source_id), cells[1], date, cells[3], cells[5], cells[6],
                       snapshot, int(total.group(1).replace(".", "")), status, cells[10] or None))
    if not result or len({r[0] for r in result}) != len(result):
        raise ValueError("Empty or duplicate source records")
    return result


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("html")
    parser.add_argument("--unit", default="roxwood")
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    rows = parse(args.html)
    print(f"Validated {len(rows)} source records. KTA files are not included.")
    if not args.apply:
        return
    sql = ["BEGIN;", "SET LOCAL standard_conforming_strings=on;"]
    for sid, code, date, institution, quota, actor, snapshot, total, status, notes in rows:
        unit = literal(args.unit)
        name = literal(institution)
        sql.append(f"""DO $check$ BEGIN
          IF (SELECT count(*) FROM general_affair_cooperations
              WHERE lower(unit_code)=lower({unit}) AND lower(institution_name)=lower({name})) <> 1
          THEN RAISE EXCEPTION 'Institution mapping is not unique for source ID {sid}'; END IF;
          END $check$;""")
        sql.append(f"""INSERT INTO general_affair_cooperation_inputs
          (source_id,code,unit_code,cooperation_id,document_at,input_by_name,setting_snapshot,quota_snapshot,medicine_total,status,notes)
          SELECT {sid},{literal(code)},{unit},id,{literal(date)}::timestamp,{literal(actor)},
          {literal(snapshot)}::jsonb,{literal(quota)},{total},{literal(status)},{literal(notes)}
          FROM general_affair_cooperations WHERE lower(unit_code)=lower({unit}) AND lower(institution_name)=lower({name})
          ON CONFLICT (source_id) DO NOTHING;""")
    sql.append("COMMIT;")
    subprocess.run(["docker", "exec", "-i", args.container, "sh", "-c",
                    'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -q'],
                   input="\n".join(sql), text=True, check=True, stdout=subprocess.DEVNULL)
    print("Import committed.")


if __name__ == "__main__":
    main()

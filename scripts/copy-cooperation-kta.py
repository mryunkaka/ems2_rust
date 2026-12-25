#!/usr/bin/env python3
"""Copy authorized EMS2 cooperation KTA files for previously imported records."""
import argparse
import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from import_cooperation_inputs import CooperationTable


def link_sql(copied, unit):
    if unit not in ("roxwood", "alta"):
        raise ValueError("Unsupported unit")
    links = []
    for row in copied:
        attachments = row.get("attachments", [])
        if len(attachments) != 1 or attachments[0].get("status") != "copied":
            continue
        path = attachments[0].get("path")
        if not isinstance(path, str) or not re.fullmatch(r"cooperation-kta/[a-f0-9]{64}\.(jpg|png|webp|pdf)", path):
            continue
        links.append({"id": int(row["id"]), "path": path})
    if len({row["id"] for row in links}) != len(links):
        raise ValueError("Duplicate source IDs")
    payload = json.dumps(links).encode().hex()
    return f"""BEGIN;
    SELECT pg_advisory_xact_lock(1804202623) IS NOT NULL;
    WITH incoming AS (
      SELECT * FROM jsonb_to_recordset(convert_from(decode('{payload}','hex'),'UTF8')::jsonb)
        AS x(id bigint,path text)
    ), eligible AS MATERIALIZED (
      SELECT i.id,r.id AS record_id,x.path FROM incoming x
      JOIN ems2_cooperation_input_source_links l ON l.source_id=x.id AND NOT l.source_deleted
      JOIN general_affair_cooperation_inputs i ON i.id=l.input_id
      JOIN LATERAL (
        SELECT min(s.id) AS id FROM secretary_file_records s
        WHERE s.file_code=i.code AND s.file_category='cooperation'
          AND 'ga_cooperation_input'=ANY(string_to_array(coalesce(s.keywords,''),','))
        HAVING count(*)=1
      ) r ON true
      WHERE lower(i.unit_code)='{unit}' AND i.kta_path IS NULL
        AND NOT EXISTS(SELECT 1 FROM secretary_file_record_attachments a
          WHERE a.record_id=r.id AND a.file_name='KTA')
      FOR UPDATE OF i
    ), updated AS (
      UPDATE general_affair_cooperation_inputs i SET kta_path=e.path FROM eligible e
      WHERE i.id=e.id RETURNING e.record_id,e.path
    ), inserted AS (
      INSERT INTO secretary_file_record_attachments(record_id,file_path,file_name,sort_order)
      SELECT record_id,path,'KTA',1 FROM updated RETURNING id
    ) SELECT 'linked='||count(*) FROM inserted;
    COMMIT;"""


def records(path):
    table = CooperationTable()
    table.feed(Path(path).read_text(encoding="utf-8"))
    result = []
    for row in table.rows:
        ids = {a.get("value", "") for cell in row for a in cell["attrs"] if a.get("name") == "record_id"}
        urls = [a["data-src"] for cell in row for a in cell["attrs"] if "data-src" in a]
        if len(ids) != 1 or not next(iter(ids)).isdigit() or len(urls) > 1:
            raise ValueError("Invalid source row")
        if not urls:
            continue
        url = urlsplit(urls[0])
        if url.scheme or url.netloc or url.path != "/ajax/secure_file.php" or set(parse_qs(url.query)) != {"path"}:
            raise ValueError("Unexpected attachment URL")
        result.append({"id": int(next(iter(ids))), "document_groups": [{"label": "KTA", "urls": urls}]})
    if len({r["id"] for r in result}) != len(result):
        raise ValueError("Duplicate source IDs")
    return result


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("html")
    parser.add_argument("--unit", default="roxwood")
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if args.unit not in ("roxwood", "alta"):
        parser.error("Unsupported unit")
    rows = records(args.html)
    print("KTA source rows", len(rows))
    if not args.apply or not rows:
        return
    with tempfile.TemporaryDirectory() as temp:
        source, output = Path(temp) / "input.json", Path(temp) / "output.json"
        source.write_text(json.dumps({"unit": args.unit, "records": rows}), encoding="utf-8")
        subprocess.run([sys.executable, str(Path(__file__).with_name("copy-ems2-medical-record-attachments.py")),
                        "--input", str(source), "--output", str(output), "--destination", "cooperation-kta"], check=True)
        copied = json.loads(output.read_text(encoding="utf-8"))["records"]
        result = subprocess.run(["docker", "exec", "-i", args.container, "sh", "-c",
                                 'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
                                input=link_sql(copied, args.unit), text=True, check=True, capture_output=True)
        print("KTA", result.stdout.strip().splitlines()[-1])


if __name__ == "__main__":
    main()

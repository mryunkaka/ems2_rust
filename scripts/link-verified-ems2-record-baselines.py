#!/usr/bin/env python3
"""Link baseline records only when live source, snapshot and local report agree."""
import argparse
import collections
import json
import os
from pathlib import Path
import runpy
import subprocess
from ems2_record_identity import normalized_citizen

report_text = runpy.run_path(str(Path(__file__).with_name("audit-ems2-medical-records.py")))["text"]


def verified_links(candidates, source):
    by_id = {str(row["id"]): row for row in source}
    if len(by_id) != len(source):
        raise ValueError("Duplicate source IDs")
    multiplicity = collections.Counter(row["local_id"] for row in candidates)
    source_keys = collections.Counter((row["unit_code"], row["source_id"]) for row in candidates)
    links = []
    for row in candidates:
        remote = by_id.get(str(row["source_id"]))
        if not remote or multiplicity[row["local_id"]] != 1 or source_keys[(row["unit_code"], row["source_id"])] != 1:
            continue
        if (remote["scope"] != "standard" or remote["source_provider"] == "medical_center"
                or remote["unit"] != row["unit_code"] or remote["record_code"] != row["record_code"]
                or str(row["patient_name"] or "").strip() in ("", "-", "—")
                or str(row["record_code"] or "").strip() in ("", "-", "—")
                or remote["patient_name"] != row["patient_name"]
                or normalized_citizen(remote["patient_citizen_id"]) != normalized_citizen(row["patient_citizen_id"])):
            continue
        snapshot_report = report_text(row["snapshot_report"])
        local_report = report_text(row["local_report"])
        if (not snapshot_report or snapshot_report != report_text(remote["report_html"])
                or not local_report or local_report != snapshot_report):
            continue
        links.append({key: row[key] for key in
                      ("local_id", "unit_code", "source_id", "record_code", "local_hash", "snapshot_hash")})
    return links


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true")
    parser.add_argument("--container", default="ems2-rust-postgres")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    command = ["docker", "exec", "-i", args.container, "sh", "-c",
               'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq']

    def query(sql):
        return subprocess.check_output(command, input=sql, text=True)

    candidates = json.loads(query("""SELECT coalesce(json_agg(x),'[]') FROM (
      SELECT r.id AS local_id,t.unit_code,t.source_id,t.record_code,r.patient_name,r.patient_citizen_id,
        r.medical_result_html AS local_report,s.data->>'report_html' AS snapshot_report,
        EXISTS(SELECT 1 FROM ems2_record_baseline_links l WHERE l.medical_record_id=r.id) AS linked,
        md5(r.medical_result_html) AS local_hash,md5(s.data::text) AS snapshot_hash
      FROM ems2_standard_record_imports t JOIN medical_record_source_snapshots s USING(unit_code,source_id)
      JOIN medical_records r ON r.record_code=s.record_code AND r.patient_name=s.data->'cells'->>2
        AND (r.patient_citizen_id IS NOT DISTINCT FROM (s.data->'cells'->>4)
          OR (trim(coalesce(r.patient_citizen_id,'')) IN ('','-','—')
            AND trim(coalesce(s.data->'cells'->>4,'')) IN ('','-','—')))
      LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by
      WHERE t.disposition='baseline' AND t.record_code=s.record_code AND r.source_provider IS NULL
        AND r.visibility_scope='standard' AND trim(coalesce(r.patient_name,'')) NOT IN ('','-','—')
        AND lower(coalesce(d.unit_code,c.unit_code,'roxwood'))=t.unit_code
    ) x;"""))
    if not candidates:
        print("verified=0")
        return
    source = json.loads(subprocess.check_output(
        ["php", str(Path(__file__).with_name("export-ems2-record-visibility.php"))],
        input=json.dumps(sorted({row["source_id"] for row in candidates})), text=True,
        env={**os.environ, "EMS2_INCLUDE_REPORT": "1"}))
    links = verified_links(candidates, source)
    linked_ids = {row["local_id"] for row in candidates if row["linked"]}
    new_ids = {row["local_id"] for row in links} - linked_ids
    missing_citizens = sum(row["local_id"] in new_ids and not normalized_citizen(row["patient_citizen_id"])
                           for row in candidates)
    print(f"verified={len(links)} candidates={len(candidates)} new={len(new_ids)} missing_citizen={missing_citizens}")
    if args.apply and links:
        payload = json.dumps(links).replace("'", "''")
        print(query(f"""BEGIN;
          SELECT pg_advisory_xact_lock(837220);
          WITH incoming AS (SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
            AS x(local_id bigint,unit_code text,source_id bigint,record_code text,local_hash text,snapshot_hash text)),
          inserted AS (
            INSERT INTO ems2_record_baseline_links (medical_record_id,unit_code,source_id)
            SELECT r.id,i.unit_code,i.source_id FROM incoming i
            JOIN medical_records r ON r.id=i.local_id AND r.record_code=i.record_code
            JOIN ems2_standard_record_imports t ON t.unit_code=i.unit_code AND t.source_id=i.source_id
              AND t.record_code=i.record_code AND t.disposition='baseline'
            JOIN medical_record_source_snapshots s ON s.unit_code=i.unit_code AND s.source_id=i.source_id
              AND s.record_code=i.record_code
            LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by
            WHERE r.source_provider IS NULL AND r.visibility_scope='standard'
              AND r.patient_name=s.data->'cells'->>2 AND trim(coalesce(r.patient_name,'')) NOT IN ('','-','—')
              AND (r.patient_citizen_id IS NOT DISTINCT FROM (s.data->'cells'->>4)
                OR (trim(coalesce(r.patient_citizen_id,'')) IN ('','-','—')
                  AND trim(coalesce(s.data->'cells'->>4,'')) IN ('','-','—')))
              AND lower(coalesce(d.unit_code,c.unit_code,'roxwood'))=i.unit_code
              AND md5(r.medical_result_html)=i.local_hash AND md5(s.data::text)=i.snapshot_hash
            ON CONFLICT DO NOTHING RETURNING medical_record_id
          ) SELECT 'linked=' || count(*) FROM inserted; COMMIT;""").strip())


if __name__ == "__main__":
    main()

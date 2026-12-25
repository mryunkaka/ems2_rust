#!/usr/bin/env python3
"""Audit baseline record matches without changing records or printing patient data."""
import argparse
import collections
import json
import os
from pathlib import Path
import runpy
import subprocess
from ems2_record_identity import normalized_citizen

report_text = runpy.run_path(str(Path(__file__).with_name("audit-ems2-medical-records.py")))["text"]
generated_report = runpy.run_path(str(Path(__file__).with_name("sync-ems2-imported-clinical-fields.py")))["generated_report"]


def compare_report(source, local):
    source_text, local_text = report_text(source), report_text(local)
    if not source_text and not local_text:
        return "both_empty"
    if not source_text:
        return "source_empty"
    if not local_text:
        return "local_empty"
    return "same_text" if source_text == local_text else "different_text"


def classify(baselines, matches, source):
    source_by_id = {str(row["id"]): row for row in source}
    if len(source_by_id) != len(source):
        raise ValueError("Duplicate source IDs")
    local_by_key = collections.defaultdict(list)
    for row in matches:
        local_by_key[(row["unit_code"], str(row["source_id"]))].append(row)
    counts = collections.Counter()
    for baseline in baselines:
        remote = source_by_id.get(str(baseline["source_id"]))
        if remote is None:
            counts["source_missing"] += 1
            continue
        if remote["unit"] != baseline["unit_code"] or remote["record_code"] != baseline["record_code"]:
            counts["source_identity_changed"] += 1
            continue
        if remote["scope"] != "standard":
            counts["source_scope_changed"] += 1
            continue
        if (remote["patient_name"] != baseline["patient_name"] or
                normalized_citizen(remote["patient_citizen_id"]) != normalized_citizen(baseline["patient_citizen_id"])):
            counts["source_patient_changed"] += 1
            continue
        local = local_by_key[(baseline["unit_code"], str(baseline["source_id"]))]
        if not local:
            counts["no_local_identity_match"] += 1
        elif len(local) != 1:
            counts["ambiguous_local_match"] += 1
        else:
            record = local[0]
            origin = record["source_provider"] or "unmarked"
            report = compare_report(record["source_report"], record["local_report"])
            if report == "different_text":
                structured = generated_report(record.get("snapshot_structure") or {})
                if structured and structured == record["local_report"]:
                    report = "structured_same"
            counts[f"local_{origin}_{record['visibility_scope']}_{report}"] += 1
    return counts


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    command = ["docker", "exec", "-i", args.container, "sh", "-c",
               'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq']

    def query(sql):
        return json.loads(subprocess.check_output(command, input=sql, text=True))

    baselines = query("""SELECT coalesce(json_agg(x),'[]') FROM (
      SELECT t.unit_code,t.source_id,t.record_code,s.data->'cells'->>2 AS patient_name,
        s.data->'cells'->>4 AS patient_citizen_id
      FROM ems2_standard_record_imports t JOIN medical_record_source_snapshots s USING(unit_code,source_id)
      WHERE t.disposition='baseline' AND t.record_code=s.record_code
    ) x;""")
    if not baselines:
        print("{}")
        return
    matches = query("""SELECT coalesce(json_agg(x),'[]') FROM (
      SELECT t.unit_code,t.source_id,r.source_provider,r.visibility_scope,
        jsonb_build_object('info',s.data->'info','blocks',s.data->'blocks') AS snapshot_structure,
        s.data->>'report_html' AS source_report,r.medical_result_html AS local_report
      FROM ems2_standard_record_imports t JOIN medical_record_source_snapshots s USING(unit_code,source_id)
      JOIN medical_records r ON r.record_code=s.record_code AND r.patient_name=s.data->'cells'->>2
        AND (r.patient_citizen_id IS NOT DISTINCT FROM (s.data->'cells'->>4)
          OR (trim(coalesce(r.patient_citizen_id,'')) IN ('','-','—')
            AND trim(coalesce(s.data->'cells'->>4,'')) IN ('','-','—')))
      LEFT JOIN ems2_record_baseline_links l ON l.medical_record_id=r.id
        AND l.unit_code=t.unit_code AND l.source_id=t.source_id
      LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by
      WHERE t.disposition='baseline' AND t.record_code=s.record_code
        AND (l.medical_record_id IS NOT NULL
          OR (r.source_provider='ems2' AND r.remote_record_id=t.source_id::text AND r.source_hospital=t.unit_code)
          OR trim(coalesce(r.patient_citizen_id,'')) NOT IN ('','-','—'))
        AND lower(coalesce(r.source_hospital,d.unit_code,c.unit_code,'roxwood'))=t.unit_code
    ) x;""")
    ids = sorted({int(row["source_id"]) for row in baselines})
    source = json.loads(subprocess.check_output(
        ["php", str(Path(__file__).with_name("export-ems2-record-visibility.php"))],
        input=json.dumps(ids), text=True))
    print(json.dumps({"baseline_count": len(baselines), "categories": classify(baselines, matches, source)},
                     indent=2, sort_keys=True))


if __name__ == "__main__":
    main()

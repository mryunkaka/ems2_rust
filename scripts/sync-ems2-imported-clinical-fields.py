#!/usr/bin/env python3
"""Synchronize source-owned standard clinical fields while preserving local edits."""
import argparse
import collections
import hashlib
import html
import json
import subprocess

from ems2_clinical_fields import FIELDS

COLUMNS = ("medical_result_html", *FIELDS)
PATIENT_MATCH_SQL = """r.patient_name=s.data->'cells'->>2
    AND trim(coalesce(r.patient_name,'')) NOT IN ('','-','—')
    AND (r.patient_citizen_id IS NOT DISTINCT FROM (s.data->'cells'->>4)
      OR (trim(coalesce(r.patient_citizen_id,'')) IN ('','-','—')
        AND trim(coalesce(s.data->'cells'->>4,'')) IN ('','-','—')))"""
LIMITS = {
    "patient_blood_type": 20, "remote_general_condition": 255,
    "remote_gcs": 100, "remote_blood_pressure": 100, "remote_pulse": 100,
    "remote_respiratory_rate": 100, "remote_temperature": 100,
    "remote_oxygen_saturation": 100, "remote_operation_name": 500,
    "remote_operation_start_at": 100, "remote_operation_end_at": 100,
    "remote_anesthesia_type": 255, "remote_anesthesia_officer": 255,
}


def source_fields(data):
    clinical = data.get("clinical_fields")
    fields = {}
    report = data.get("report_html")
    if isinstance(report, str) and report.strip():
        fields["medical_result_html"] = report
    if isinstance(clinical, dict) and clinical:
        for key in FIELDS:
            if key not in clinical:
                continue
            value = clinical[key]
            if value is None or isinstance(value, str):
                fields[key] = value
    return fields


def generated_report(data):
    info, blocks = data.get("info"), data.get("blocks")
    if not isinstance(info, list) or not isinstance(blocks, list):
        return None
    sections = info[7:] + blocks
    return "".join(
        "<h2>" + html.escape(label) + "</h2><p>" + html.escape(value).replace("\n", "<br>") + "</p>"
        for label, value in sections if isinstance(label, str) and isinstance(value, str) and value.strip()
    ) or None


def prepared_source(data, local, previous):
    source = source_fields(data)
    generated = generated_report(data)
    generated_mode = (previous or {}).get("__report_format") == "structured"
    raw_report = source.get("medical_result_html")
    raw_hash = hashlib.sha256(raw_report.encode()).hexdigest() if raw_report else None
    previous_hash = (previous or {}).get("__source_report_hash")
    if generated_mode and previous_hash and raw_hash and raw_hash != previous_hash:
        return source, None
    if generated_mode or (generated and local.get("medical_result_html") == generated):
        if generated:
            source["medical_result_html"] = generated
        else:
            source.pop("medical_result_html", None)
        return source, {"__report_format": "structured", "__source_report_hash": raw_hash}
    return source, None


def equivalent(field, left, right):
    if field != "medical_result_html":
        def normalized(value):
            return None if value is None or value.strip() in ("", "-", "—") else value
        return normalized(left) == normalized(right)
    return left == right


def plan(local, source, previous):
    patch, divergent = {}, []
    for field, value in source.items():
        if field not in COLUMNS:
            raise ValueError("Unknown clinical field")
        if equivalent(field, local.get(field), value):
            continue
        if field != "medical_result_html" and (value is None or value.strip() in ("", "-", "—")):
            divergent.append(field)
        elif value is not None and len(value) > LIMITS.get(field, float("inf")):
            divergent.append(field)
        elif previous is not None and field in previous and equivalent(field, local.get(field), previous[field]):
            patch[field] = value
        else:
            divergent.append(field)
    return patch, sorted(divergent)


def apply_changes(query, changes):
    payload = json.dumps(changes, ensure_ascii=True).replace("'", "''")
    assignments = ",".join(
        f"{field}=CASE WHEN e.patch ? '{field}' THEN e.patch->>'{field}' ELSE r.{field} END"
        for field in COLUMNS
    )
    return query(f"""SET standard_conforming_strings=on; BEGIN;
      SELECT pg_advisory_xact_lock(837219);
      CREATE TEMP TABLE incoming ON COMMIT DROP AS
        SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
        AS x(id integer,unit text,source_id integer,code text,record_hash text,snapshot_hash text,
             baseline_hash text,source_fields jsonb,patch jsonb,divergent jsonb);
      SELECT r.id FROM medical_records r JOIN incoming i ON i.id=r.id FOR UPDATE OF r;
      CREATE TEMP TABLE eligible ON COMMIT DROP AS
        SELECT i.* FROM incoming i JOIN medical_records r ON r.id=i.id
        JOIN medical_record_source_snapshots s ON s.unit_code=i.unit AND s.source_id=i.source_id
        LEFT JOIN ems2_clinical_sync_baselines b ON b.medical_record_id=r.id
        WHERE r.source_provider='ems2' AND r.source_hospital=i.unit
          AND r.remote_record_id=i.source_id::text AND r.record_code=i.code
          AND s.record_code=i.code AND NOT s.identity_conflict
          AND {PATIENT_MATCH_SQL}
          AND coalesce(r.visibility_scope,'standard')='standard'
          AND md5(to_jsonb(r)::text)=i.record_hash AND md5(s.data::text)=i.snapshot_hash
          AND md5(b.source_fields::text) IS NOT DISTINCT FROM i.baseline_hash;
      WITH updated AS (UPDATE medical_records r SET {assignments},updated_at=CURRENT_TIMESTAMP
        FROM eligible e WHERE r.id=e.id AND e.patch<>'{{}}'::jsonb RETURNING r.id)
        SELECT 'updated=' || count(*) FROM updated;
      INSERT INTO ems2_clinical_sync_baselines(medical_record_id,source_fields,divergent_fields)
        SELECT id,source_fields,divergent FROM eligible
        ON CONFLICT(medical_record_id) DO UPDATE SET source_fields=excluded.source_fields,
          divergent_fields=excluded.divergent_fields,checked_at=CURRENT_TIMESTAMP;
      INSERT INTO ems2_clinical_sync_audits(medical_record_id,changed_fields,divergent_fields)
        SELECT id,coalesce((SELECT jsonb_agg(key ORDER BY key) FROM jsonb_object_keys(patch) key),'[]'::jsonb),
          divergent FROM eligible;
      COMMIT;""")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    command = ["docker", "exec", "-i", args.container, "sh", "-c",
               'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq']

    def query(sql):
        result = subprocess.run(command, input=sql, text=True, capture_output=True)
        if result.returncode:
            raise RuntimeError("Clinical synchronization failed; sensitive output suppressed")
        return result.stdout

    columns = ",".join(f"'{field}',r.{field}" for field in COLUMNS)
    rows = json.loads(query(f"""SELECT coalesce(json_agg(x),'[]') FROM (
      SELECT r.id,s.unit_code AS unit,s.source_id,s.record_code AS code,
        md5(to_jsonb(r)::text) AS record_hash,md5(s.data::text) AS snapshot_hash,
        md5(b.source_fields::text) AS baseline_hash,b.source_fields AS previous,
        b.divergent_fields AS old_divergent,jsonb_build_object({columns}) AS local,
        jsonb_build_object('report_html',s.data->'report_html','clinical_fields',s.data->'clinical_fields',
          'info',s.data->'info','blocks',s.data->'blocks') AS data
      FROM medical_records r JOIN medical_record_source_snapshots s
        ON s.unit_code=r.source_hospital AND s.source_id::text=r.remote_record_id AND s.record_code=r.record_code
      LEFT JOIN ems2_clinical_sync_baselines b ON b.medical_record_id=r.id
      WHERE r.source_provider='ems2' AND coalesce(r.visibility_scope,'standard')='standard'
        AND NOT s.identity_conflict AND {PATIENT_MATCH_SQL}
    ) x;"""))
    changes, counts = [], collections.Counter()
    for row in rows:
        data = row.pop("data")
        local = row.pop("local")
        previous = row.pop("previous")
        source, report_format = prepared_source(data, local, previous)
        if not source:
            counts["no_source_fields"] += 1
            continue
        old_divergent = row.pop("old_divergent")
        patch, divergent = plan(local, source, previous)
        if report_format:
            source.update(report_format)
        if previous == source and old_divergent == divergent and not patch:
            counts["unchanged"] += 1
            continue
        counts["initialized" if previous is None else "reconciled"] += 1
        counts["fields_updated"] += len(patch)
        counts["fields_divergent"] += len(divergent)
        changes.append({**row, "source_fields": source, "patch": patch, "divergent": divergent})
    print(dict(counts))
    if args.apply and changes:
        output = apply_changes(query, changes)
        print(next((line for line in output.splitlines() if line.startswith("updated=")), "Update count unavailable"))


if __name__ == "__main__":
    main()

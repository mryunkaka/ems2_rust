#!/usr/bin/env python3
"""Fill missing structured clinical fields on verified historical EMS2 records."""
import argparse
import json
import os
import pathlib
import runpy
import subprocess
import tempfile

from collections import Counter
from ems2_clinical_fields import FIELDS


def query(sql):
    return subprocess.run(
        ["docker", "exec", "-i", "ems2-rust-postgres", "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=sql, text=True, capture_output=True, check=True,
    ).stdout.strip()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        raise SystemExit("EMS2_SOURCE_ROOT required")
    source = json.loads(subprocess.check_output(
        ["php", "scripts/audit-ems2-source-medical-records.php"], text=True))
    normalize = runpy.run_path("scripts/audit-ems2-medical-records.py")["text"]
    columns = ",".join(FIELDS)
    target = json.loads(query(f"""SELECT coalesce(json_agg(x),'[]') FROM (
        SELECT id,record_code,patient_name,patient_citizen_id,remote_record_id,{columns}
        FROM medical_records WHERE source_provider='ems2' AND source_hospital='roxwood'
        AND coalesce(visibility_scope,'standard')='standard') x;"""))
    by_code = {}
    for row in target:
        by_code.setdefault(row["record_code"], []).append(row)
    changes = []
    counts = Counter()
    for record in source:
        if record["provider"] != "medical_center":
            continue
        matches = by_code.get(record["cells"][1], [])
        if not matches:
            continue
        if len(matches) != 1:
            raise SystemExit("Duplicate target code")
        row = matches[0]
        patient = record["patient"]
        if (str(row["remote_record_id"]) != str(record["id"])
            or list(patient[:2]) != [row["patient_name"], row["patient_citizen_id"]]):
            counts["identity_mismatch"] += 1
            continue
        fields = {key: record["fields"].get(key) for key in FIELDS
                  if not str(row.get(key) or "").strip()
                  and str(record["fields"].get(key) or "").strip()}
        for key in FIELDS:
            if str(row.get(key) or "").strip() and normalize(str(row[key])) != normalize(
                str(record["fields"].get(key) or "")
            ):
                counts["existing_difference"] += 1
        if fields:
            counts.update(fields.keys())
            changes.append({"id": row["id"], "code": row["record_code"],
                            "name": row["patient_name"], "citizen": row["patient_citizen_id"],
                            "source_id": str(record["id"]), "fields": fields,
                            "before": {key: row[key] for key in fields}})
    print(f"Records with missing fields: {len(changes)}; fields: "
          f"{sum(counts[key] for key in FIELDS)}; identity mismatches skipped: "
          f"{counts['identity_mismatch']}; existing field differences preserved: "
          f"{counts['existing_difference']}")
    if not args.apply or not changes:
        return
    directory = pathlib.Path("storage/app/private/medical-backups")
    directory.mkdir(mode=0o700, parents=True, exist_ok=True)
    fd, backup = tempfile.mkstemp(prefix="center-fields-", suffix=".json", dir=directory)
    with os.fdopen(fd, "w") as output:
        json.dump(changes, output, ensure_ascii=False)
        output.flush()
        os.fsync(output.fileno())
    payload = json.dumps(changes, ensure_ascii=True).replace("'", "''")
    assignments = ",".join(
        f"{key}=CASE WHEN nullif(btrim(r.{key}),'') IS NULL "
        f"THEN coalesce(nullif(i.fields->>'{key}',''),r.{key}) ELSE r.{key} END"
        for key in FIELDS)
    sql = f"""SET standard_conforming_strings=on; BEGIN;
    WITH incoming AS (
      SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
      AS x(id integer,code text,name text,citizen text,source_id text,fields jsonb)
    ), updated AS (
      UPDATE medical_records r SET {assignments} FROM incoming i
      WHERE r.id=i.id AND r.record_code IS NOT DISTINCT FROM i.code
      AND r.patient_name IS NOT DISTINCT FROM i.name
      AND r.patient_citizen_id IS NOT DISTINCT FROM i.citizen
      AND r.remote_record_id=i.source_id AND r.source_provider='ems2'
      AND r.source_hospital='roxwood' AND coalesce(r.visibility_scope,'standard')='standard'
      RETURNING r.id
    ) SELECT count(*) FROM updated;
    COMMIT;"""
    updated = int(query(sql))
    if updated != len(changes):
        raise SystemExit(f"Updated {updated}/{len(changes)}; inspect backup and concurrent changes")
    print(f"Updated {updated} records. Private backup saved.")


if __name__ == "__main__":
    main()

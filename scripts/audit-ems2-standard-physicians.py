#!/usr/bin/env python3
"""Compare displayed physicians with the authorized EMS2 standard-record export."""
import argparse
import collections
import json
import os
from pathlib import Path
import subprocess

from ems2_record_identity import normalized_citizen

ROOT = Path(__file__).resolve().parents[1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--unit", choices=("roxwood", "alta"), default="roxwood")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    source = json.loads(subprocess.check_output(
        ["php", str(ROOT / "scripts/audit-ems2-source-medical-records.php")],
        env={**os.environ, "EMS2_UNIT_CODE": args.unit}, text=True))
    command = ["docker", "exec", "-i", "ems2-rust-postgres", "sh", "-c",
               'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq']
    sql = f"""SELECT coalesce(json_agg(x),'[]') FROM (
      SELECT r.record_code,r.patient_name,r.patient_citizen_id,r.source_provider,
        coalesce(p.physician_name,d.full_name) AS physician_name
      FROM medical_records r LEFT JOIN user_rh d ON d.id=r.doctor_id
      LEFT JOIN user_rh c ON c.id=r.created_by
      LEFT JOIN ems2_standard_record_physician_names p ON p.medical_record_id=r.id
      WHERE coalesce(r.visibility_scope,'standard')='standard'
        AND lower(coalesce(d.unit_code,c.unit_code,'roxwood'))='{args.unit}'
    ) x;"""
    local = json.loads(subprocess.check_output(command, input=sql, text=True))

    def key(code, name, citizen):
        return code, name, normalized_citizen(citizen)

    by_identity = collections.defaultdict(list)
    for row in local:
        by_identity[key(row["record_code"], row["patient_name"], row["patient_citizen_id"])].append(row)
    counts = collections.Counter()
    for row in source:
        matches = by_identity[key(row["record_code"], row["patient"][0], row["patient"][1])]
        if len(matches) != 1:
            counts["unmatched_or_ambiguous_record"] += 1
            continue
        doctor = [p["name"] for p in row["team"] if p["role"] == "Dokter DPJP"]
        expected = doctor[0] if len(doctor) == 1 else None
        actual = matches[0]["physician_name"]
        provider = "medical_center" if matches[0]["source_provider"] == "medical_center" else "local"
        counts[provider + ("_match" if expected == actual else "_different")] += 1
    print(json.dumps({"source_records": len(source), "results": dict(counts)}, indent=2))
    return int(any(count for name, count in counts.items() if name.endswith("_different") or name == "unmatched_or_ambiguous_record"))


if __name__ == "__main__":
    raise SystemExit(main())

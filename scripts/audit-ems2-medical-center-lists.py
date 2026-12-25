#!/usr/bin/env python3
"""Compare stored Medical Center procedure lists against the PHP mapper."""
import argparse
from collections import Counter
import json
import os
from pathlib import Path
import subprocess


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    columns = ("remote_operation_steps", "remote_preop_medications", "remote_postop_medications")
    sql = f"""SELECT coalesce(json_agg(x),'[]') FROM (
      SELECT remote_payload_json,{','.join(columns)} FROM medical_records
      WHERE source_provider='medical_center' AND coalesce(visibility_scope,'standard')='standard'
        AND remote_payload_json IS NOT NULL
    ) x;"""
    raw = subprocess.check_output(
        ["docker", "exec", args.container, "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq -c "$1"', "sh", sql],
        text=True,
    )
    rows = json.loads(raw)
    expected = json.loads(subprocess.check_output(
        ["php", str(Path(__file__).with_suffix(".php"))], input=raw, text=True,
    ))
    if len(rows) != len(expected):
        raise RuntimeError("Unexpected audit result length")
    counts = Counter()
    for row, fields in zip(rows, expected):
        for column in columns:
            counts[column] += (row[column] or "") == fields[column]
    for column in columns:
        print(f"{column}: matching={counts[column]}/{len(rows)}")
    return int(not rows or any(counts[column] != len(rows) for column in columns))


if __name__ == "__main__":
    raise SystemExit(main())

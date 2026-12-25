#!/usr/bin/env python3
"""Compare stored clinical fields with PHP normalization without exposing patient data."""
import argparse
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
    sql = """SELECT coalesce(json_agg(x),'[]') FROM (
      SELECT * FROM medical_records WHERE source_provider='medical_center'
      AND coalesce(visibility_scope,'standard')='standard' AND remote_payload_json IS NOT NULL
    ) x;"""
    raw = subprocess.check_output(
        ["docker", "exec", args.container, "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq -c "$1"', "sh", sql],
        text=True,
    )
    result = json.loads(subprocess.check_output(
        ["php", str(Path(__file__).with_suffix(".php"))], input=raw, text=True,
    ))
    print(f"Records={result['total']}")
    for column, count in result["different"].items():
        print(f"{column}: different={count}")
    print(f"Supporting medication differences: {result['supporting']}")
    return int(not result["total"] or any(result["different"].values()))


if __name__ == "__main__":
    raise SystemExit(main())

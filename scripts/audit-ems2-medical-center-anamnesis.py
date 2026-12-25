#!/usr/bin/env python3
"""Compare stored Medical Center anamnesis with the PHP mapper without printing clinical data."""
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
      SELECT remote_anamnesis,remote_payload_json FROM medical_records
      WHERE source_provider='medical_center' AND coalesce(visibility_scope,'standard')='standard'
        AND remote_payload_json IS NOT NULL
    ) x;"""
    rows = subprocess.check_output(
        ["docker", "exec", args.container, "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq -c "$1"', "sh", sql],
        text=True,
    )
    matches = json.loads(subprocess.check_output(
        ["php", str(Path(__file__).with_suffix(".php"))], input=rows, text=True,
    ))
    total = len(json.loads(rows))
    if len(matches) != total:
        raise RuntimeError("Unexpected audit result length")
    print(f"Records={total} matching={sum(matches)} different={total - sum(matches)}")
    return int(not total or not all(matches))


if __name__ == "__main__":
    raise SystemExit(main())

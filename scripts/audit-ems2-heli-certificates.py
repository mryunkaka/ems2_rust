#!/usr/bin/env python3
"""Compare Heli certificate metadata by unique Citizen ID without printing personal data."""
import argparse
import collections
import json
import os
from pathlib import Path
import subprocess


def normalize(value):
    return " ".join(str(value or "").casefold().split())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    source = json.loads(subprocess.check_output(
        ["php", str(Path(__file__).with_suffix(".php"))], text=True))
    sql = """SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT full_name,citizen_id,unit_code,sertifikat_heli,
          sertifikat_heli_valid_from,sertifikat_heli_valid_until FROM user_rh) x;"""
    local = json.loads(subprocess.check_output(
        ["docker", "exec", "-i", args.container, "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -At'],
        input=sql, text=True))
    by_citizen = collections.defaultdict(list)
    for user in local:
        if normalize(user["citizen_id"]):
            by_citizen[normalize(user["citizen_id"])].append(user)
    counts = collections.Counter()
    fields = ("sertifikat_heli", "sertifikat_heli_valid_from", "sertifikat_heli_valid_until")
    for record in source:
        matches = by_citizen[normalize(record["citizen_id"])]
        if len(matches) != 1:
            counts["citizen_missing_or_ambiguous"] += 1
            continue
        user = matches[0]
        if normalize(user["full_name"]) != normalize(record["full_name"]):
            counts["name_mismatch"] += 1
            continue
        if normalize(user["unit_code"] or "roxwood") != normalize(record["unit_code"] or "roxwood"):
            counts["unit_mismatch"] += 1
            continue
        counts["identity_matched"] += 1
        for field in fields:
            left, right = user[field] or "", record[field] or ""
            state = "same" if left == right else "local_empty" if not left else "different"
            counts[f"{field}:{state}"] += 1
    print(json.dumps({"source_rows": len(source), "local_certificate_rows":
        sum(bool(normalize(u["sertifikat_heli"])) for u in local), "comparison": counts}, indent=2))


if __name__ == "__main__":
    main()

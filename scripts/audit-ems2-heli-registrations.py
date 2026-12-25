#!/usr/bin/env python3
"""Compare Heli registration history by verified staff identity and period."""
import argparse
import collections
import datetime
import json
import os
from pathlib import Path
import subprocess

from ems2_staff_identity import medic_links

FIELDS = ("user_name", "user_jabatan", "user_division", "status", "registered_at",
          "cancellation_reason", "cancelled_at")
PERIOD_FIELDS = ("start_datetime", "end_datetime", "max_slots", "min_jabatan")
USERS = "id,citizen_id,full_name,unit_code,kode_nomor_induk_rs,tanggal_masuk,tanggal_lahir_ic,no_hp_ic"


def timestamp(value):
    if not value:
        return None
    return datetime.datetime.fromisoformat(str(value).replace(" ", "T"))


def field_value(row, key):
    value = row.get(key)
    if key in ("registered_at", "cancelled_at", "start_datetime", "end_datetime"):
        return timestamp(value)
    if key == "max_slots" and value is not None:
        return int(value)
    return value


def compare(source, target):
    users = medic_links(source["users"], target["users"])
    source_periods = {int(p["id"]): p for p in source["periods"]}
    target_periods = {int(p["id"]): p for p in target["periods"]}
    period_map = {}
    for sid, period in source_periods.items():
        matches = [tid for tid, local in target_periods.items()
                   if all(field_value(period, k) == field_value(local, k) for k in PERIOD_FIELDS)]
        if len(matches) == 1:
            period_map[sid] = matches[0]
    local_by_key = collections.defaultdict(list)
    for row in target["registrations"]:
        local_by_key[(int(row["user_id"]), row["settings_id"])].append(row)
    counts = collections.Counter()
    differences = collections.Counter()
    claimed = set()
    for row in source["registrations"]:
        uid = users.get(int(row["user_id"]))
        period = int(row["settings_id"]) if row["settings_id"] is not None else None
        if uid is None:
            counts["unresolved_user"] += 1
            continue
        if period in source_periods:
            if period not in period_map:
                counts["unresolved_period"] += 1
                continue
            local_period = period_map[period]
        else:
            if period is not None and period in target_periods:
                counts["historical_period_conflict"] += 1
                continue
            local_period = period
            counts["historical_without_settings"] += 1
        candidates = local_by_key[(uid, local_period)]
        if len(candidates) > 1:
            candidates = [c for c in candidates if field_value(c, "registered_at") == field_value(row, "registered_at")]
        if len(candidates) != 1 or int(candidates[0]["id"]) in claimed:
            counts["missing_or_ambiguous"] += 1
            continue
        local = candidates[0]
        claimed.add(int(local["id"]))
        mismatches = [k for k in FIELDS if field_value(row, k) != field_value(local, k)]
        if mismatches:
            counts["different"] += 1
            differences.update(mismatches)
        else:
            counts["matching"] += 1
    counts["source"] = len(source["registrations"])
    counts["target"] = len(target["registrations"])
    counts["target_unmatched"] = len(target["registrations"]) - len(claimed)
    return counts, differences


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    source = json.loads(subprocess.check_output(
        ["php", str(Path(__file__).with_name("export-ems2-heli-registrations.php"))], text=True))
    sql = f"""SELECT json_build_object(
      'registrations',(SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT id,user_id,settings_id,user_name,user_jabatan,user_division,status,
          registered_at AT TIME ZONE 'Asia/Jakarta' AS registered_at,cancellation_reason,cancelled_at
         FROM sertifikat_heli_registrations) x),
      'periods',(SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT id,start_datetime,end_datetime,max_slots,min_jabatan FROM sertifikat_heli_settings) x),
      'users',(SELECT coalesce(json_agg(x),'[]') FROM (SELECT {USERS} FROM user_rh) x));"""
    result = subprocess.run(["docker", "exec", "-i", args.container, "sh", "-c",
        'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=sql, text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError("PostgreSQL Heli audit failed")
    counts, differences = compare(source, json.loads(result.stdout))
    print(json.dumps({"counts": counts, "different_fields": differences}, indent=2))
    return int(any(counts[k] for k in ("unresolved_user", "unresolved_period",
        "historical_period_conflict", "missing_or_ambiguous", "different")))


if __name__ == "__main__":
    raise SystemExit(main())

#!/usr/bin/env python3
"""Compare roster account fields with the original dump without changing accounts."""
import argparse
from collections import Counter
import json
import os
from pathlib import Path
import runpy
import subprocess

from ems2_staff_identity import medic_links

ROOT = Path(__file__).resolve().parents[1]
GROUPS = {
    "position": ("position",),
    "employment": ("is_active", "resigned_at", "resign_reason"),
    "leave": ("cuti_status", "cuti_start_date", "cuti_end_date"),
}


def classify(original, live, local, fields):
    def normalized(row):
        return tuple("" if row.get(field) is None else str(row[field]).replace("T", " ") for field in fields)
    old, source, target = map(normalized, (original, live, local))
    if source == target:
        return "equal"
    if target == old:
        return "source_changed"
    if source == old:
        return "local_changed"
    return "both_changed"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("dump", type=Path)
    parser.add_argument("--source-root", type=Path, required=True)
    parser.add_argument("--container", default="ems2-rust-postgres")
    args = parser.parse_args()
    env = dict(os.environ, EMS2_SOURCE_ROOT=str(args.source_root.resolve()))
    live = json.loads(subprocess.check_output(
        ["php", str(ROOT / "scripts/audit-ems2-medical-directory.php")], env=env, text=True))
    read_dump = runpy.run_path(str(ROOT / "scripts/audit-ems2-roster-dump-provenance.py"))["read_dump"]
    original = read_dump(args.dump)
    sql = """BEGIN READ ONLY; SELECT coalesce(json_agg(x),'[]') FROM
      (SELECT id,full_name,citizen_id,unit_code,kode_nomor_induk_rs,tanggal_masuk,tanggal_lahir_ic,no_hp_ic,
       position,is_active,resigned_at,resign_reason,cuti_status,cuti_start_date,cuti_end_date FROM user_rh) x; ROLLBACK;"""
    local = json.loads(subprocess.check_output(
        ["docker", "exec", "-i", args.container, "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'], input=sql, text=True))
    live_links = medic_links(live["users"], local)
    old_links = medic_links(original["users"], local)
    old_by_local = {old_links[int(u["id"])]: u for u in original["users"] if int(u["id"]) in old_links}
    local_by_id = {int(u["id"]): u for u in local}
    counts = {name: Counter() for name in GROUPS}
    field_drift = {field: Counter() for fields in GROUPS.values() for field in fields}
    for row in live["roster"]:
        target_id = live_links.get(int(row["id"]))
        if target_id is None:
            continue
        if target_id not in old_by_local:
            for name in GROUPS:
                counts[name]["no_verified_baseline"] += 1
            continue
        for name, fields in GROUPS.items():
            counts[name][classify(old_by_local[target_id], row, local_by_id[target_id], fields)] += 1
            for field in fields:
                result = classify(old_by_local[target_id], row, local_by_id[target_id], (field,))
                if result != "equal":
                    field_drift[field][result] += 1
    print(json.dumps({"groups": counts, "field_drift": field_drift}, indent=2))


if __name__ == "__main__":
    main()

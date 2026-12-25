#!/usr/bin/env python3
"""Keep verified source-removed accounts out of roster counts while preserving accounts."""
import argparse
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import runpy
import subprocess

from ems2_roster_employment import employment
from ems2_roster_leave_state import leave_state
from ems2_staff_identity import medic_links

ROOT = Path(__file__).resolve().parents[1]
MEDICAL = {"trainee", "paramedic", "co_asst", "general_practitioner", "specialist"}


def candidates(source, local, original):
    links, old_links = medic_links(source, local), medic_links(original, local)
    live_ids = {int(r["id"]) for r in source}
    live_local = set(links.values())
    live_names = {(r["full_name"] or "").strip().casefold() for r in source}
    old_by_local = {old_links[int(r["id"])]: r for r in original if int(r["id"]) in old_links}
    found, counts = [], Counter()
    for row in local:
        if row["position"] not in MEDICAL or row["id"] in live_local:
            continue
        old = old_by_local.get(row["id"])
        if (not old or int(old["id"]) in live_ids
                or (row["full_name"] or "").strip().casefold() != (old["full_name"] or "").strip().casefold()
                or (row["full_name"] or "").strip().casefold() in live_names
                or old["position"] != row["position"]
                or (old["unit_code"] or "roxwood").lower() != (row["unit_code"] or "roxwood").lower()):
            counts["unverified"] += 1
            continue
        before_employment, current_employment = employment(old, old_links), employment(row)
        before_leave, current_leave = leave_state(old, old_links), leave_state(row)
        if (before_employment is None or before_leave is None or before_employment != current_employment
                or before_leave != current_leave):
            counts["local_changed"] += 1
            continue
        found.append({"local_id": row["id"], "source_id": int(old["id"]), "fingerprint": row["fingerprint"]})
        counts["verified"] += 1
    return found, counts


def postgres(container, sql):
    return subprocess.run(["docker", "exec", "-i", container, "sh", "-c",
                           'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
                          input=sql, text=True, capture_output=True, check=True).stdout


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source-root", type=Path, default=os.environ.get("EMS2_SOURCE_ROOT"))
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--seed-dump", type=Path)
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if not args.source_root:
        parser.error("--source-root or EMS2_SOURCE_ROOT is required")
    env = dict(os.environ, EMS2_SOURCE_ROOT=str(args.source_root.resolve()))
    source = json.loads(subprocess.check_output(
        ["php", str(ROOT / "scripts/export-ems2-roster-positions.php")], env=env, text=True))
    if not source:
        raise RuntimeError("Empty source account export")
    target = json.loads(postgres(args.container, """BEGIN READ ONLY; SELECT json_build_object(
      'users',(SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT id,full_name,citizen_id,unit_code,kode_nomor_induk_rs,tanggal_masuk,tanggal_lahir_ic,no_hp_ic,
         position,is_active,resigned_at,resigned_by,resign_reason,reactivated_at,reactivated_by,reactivated_note,
         cuti_start_date,cuti_end_date,cuti_days_total,cuti_original_days,cuti_status,cuti_approved_by,
         cuti_approved_at,cuti_ended_at,cuti_ended_by,ems2_roster_profile_fingerprint(u) AS fingerprint
         FROM user_rh u) x),
      'archives',(SELECT coalesce(json_agg(x),'[]') FROM ems2_roster_historical_members x)); ROLLBACK;"""))
    live_links = medic_links(source, target["users"])
    live_ids = {int(r["id"]) for r in source}
    live_local = set(live_links.values())
    restore = [r["local_id"] for r in target["archives"]
               if r["source_id"] in live_ids or r["local_id"] in live_local]
    entries, counts, digest = [], {}, None
    if args.seed_dump:
        read_dump = runpy.run_path(str(ROOT / "scripts/audit-ems2-roster-dump-provenance.py"))["read_dump"]
        original = read_dump(args.seed_dump)["users"]
        entries, counts = candidates(source, target["users"], original)
        with args.seed_dump.open("rb") as file:
            digest = hashlib.file_digest(file, "sha256").hexdigest()
    print(json.dumps({"candidates": counts, "restored": len(restore)}, indent=2))
    if not args.apply:
        return
    payload = json.dumps(entries, ensure_ascii=True).replace("'", "''")
    ids = ",".join(str(int(i)) for i in restore) or "NULL"
    postgres(args.container, f"""SET standard_conforming_strings=on; BEGIN;
      SELECT pg_advisory_xact_lock(1804202629);
      DELETE FROM ems2_roster_historical_members h USING user_rh u
        WHERE h.local_id=u.id AND (h.local_id IN ({ids})
          OR h.profile_fingerprint IS DISTINCT FROM ems2_roster_profile_fingerprint(u));
      INSERT INTO ems2_roster_historical_members(local_id,source_id,profile_fingerprint,dump_sha256)
        SELECT i.local_id,i.source_id,i.fingerprint,'{digest or ""}'
        FROM jsonb_to_recordset('{payload}'::jsonb) AS i(local_id integer,source_id integer,fingerprint text)
        JOIN user_rh u ON u.id=i.local_id AND ems2_roster_profile_fingerprint(u)=i.fingerprint
        ON CONFLICT(local_id) DO NOTHING;
      COMMIT;""")


if __name__ == "__main__":
    main()

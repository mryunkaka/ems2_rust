#!/usr/bin/env python3
"""Synchronize verified account leave state without overwriting conflicting local edits."""
import argparse
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import runpy
import subprocess

from ems2_roster_leave_state import leave_state
from ems2_staff_identity import medic_links

ROOT = Path(__file__).resolve().parents[1]
MEDICAL = {"trainee", "paramedic", "co_asst", "general_practitioner", "specialist"}


plan = runpy.run_path(str(ROOT / "scripts/sync-ems2-roster-employment.py"))["plan"]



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
    target = json.loads(postgres(args.container, """BEGIN READ ONLY; SELECT json_build_object(
      'users',(SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT id,full_name,citizen_id,unit_code,kode_nomor_induk_rs,tanggal_masuk,tanggal_lahir_ic,no_hp_ic,
         cuti_start_date,cuti_end_date,cuti_days_total,cuti_original_days,cuti_status,cuti_approved_by,
         cuti_approved_at,cuti_ended_at,cuti_ended_by,
         md5(to_jsonb(u)::text) AS fingerprint FROM user_rh u) x),
      'snapshots',(SELECT coalesce(json_agg(x),'[]') FROM ems2_roster_leave_states x)); ROLLBACK;"""))
    if not source:
        raise RuntimeError("Empty source account export")
    links = medic_links(source, target["users"])
    original, old_links, digest = None, None, None
    if args.seed_dump:
        read_dump = runpy.run_path(str(ROOT / "scripts/audit-ems2-roster-dump-provenance.py"))["read_dump"]
        original = read_dump(args.seed_dump)["users"]
        old_links = medic_links(original, target["users"])
        with args.seed_dump.open("rb") as file:
            digest = hashlib.file_digest(file, "sha256").hexdigest()
    actions, counts = plan(source, target["users"], links, target["snapshots"], original, old_links, leave_state)
    current = {int(r["id"]): r for r in target["users"]}
    transitions = Counter(f"{current[lid]['cuti_status']}->{payload['cuti_status']}"
                          for action, _, lid, payload, _ in actions if action == "update")
    print(json.dumps({"actions": counts, "leave_transitions": transitions}, indent=2))
    if not args.apply or not actions:
        return
    apply_actions(args.container, actions, digest)


def apply_actions(container, actions, digest):
    payload = json.dumps([{"action": action, "source_id": sid, "local_id": lid, "payload": data,
                           "fingerprint": fingerprint, "digest": digest}
                          for action, sid, lid, data, fingerprint in actions],
                         ensure_ascii=True).replace("'", "''")
    postgres(container, f"""SET standard_conforming_strings=on; BEGIN;
      SELECT pg_advisory_xact_lock(1804202628);
      CREATE TEMP TABLE incoming ON COMMIT DROP AS SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
        AS x(action text,source_id integer,local_id integer,payload jsonb,fingerprint text,digest text);
      SELECT u.id FROM user_rh u JOIN incoming i ON u.id=i.local_id FOR UPDATE OF u;
      CREATE TEMP TABLE verified ON COMMIT DROP AS SELECT i.* FROM incoming i JOIN user_rh u ON u.id=i.local_id
        WHERE md5(to_jsonb(u)::text)=i.fingerprint;
      UPDATE user_rh u SET cuti_start_date=p.cuti_start_date,cuti_end_date=p.cuti_end_date,
        cuti_days_total=p.cuti_days_total,cuti_original_days=p.cuti_original_days,cuti_status=p.cuti_status,
        cuti_approved_by=p.cuti_approved_by,cuti_approved_at=p.cuti_approved_at,
        cuti_ended_at=p.cuti_ended_at,cuti_ended_by=p.cuti_ended_by
        FROM verified v, LATERAL jsonb_to_record(v.payload) AS p(
          cuti_start_date date,cuti_end_date date,cuti_days_total integer,cuti_original_days integer,
          cuti_status text,cuti_approved_by integer,cuti_approved_at timestamp,
          cuti_ended_at timestamp,cuti_ended_by integer)
        WHERE v.action='update' AND u.id=v.local_id;
      INSERT INTO ems2_roster_leave_states(source_id,local_id,source_payload,baseline_dump_sha256)
        SELECT v.source_id,v.local_id,v.payload,coalesce(v.digest,s.baseline_dump_sha256)
        FROM verified v LEFT JOIN ems2_roster_leave_states s ON s.source_id=v.source_id
        WHERE v.action='capture' OR v.digest IS NOT NULL OR s.source_id IS NOT NULL
        ON CONFLICT(source_id) DO UPDATE SET source_payload=excluded.source_payload,captured_at=CURRENT_TIMESTAMP
          WHERE ems2_roster_leave_states.local_id=excluded.local_id;
      COMMIT;""")


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Synchronize verified employment changes while preserving conflicting local edits."""
import argparse
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import runpy
import subprocess

from ems2_roster_employment import employment
from ems2_staff_identity import medic_links

ROOT = Path(__file__).resolve().parents[1]
MEDICAL = {"trainee", "paramedic", "co_asst", "general_practitioner", "specialist"}


def plan(source, local, links, snapshots, original=None, original_links=None, normalize=employment):
    locals_by_id = {int(r["id"]): r for r in local}
    previous = {int(r["source_id"]): r for r in snapshots}
    old = {int(r["id"]): r for r in original or []}
    actions, counts = [], Counter()
    for row in source:
        sid = int(row["id"])
        snapshot = previous.get(sid)
        if not snapshot and row["position"] not in MEDICAL:
            continue
        lid = links.get(sid)
        if lid is None or (snapshot and int(snapshot["local_id"]) != lid):
            counts["identity_unverified"] += 1
            continue
        target = locals_by_id[lid]
        incoming, actual = normalize(row, links), normalize(target)
        if incoming is None or actual is None:
            counts["unresolved_actor_or_status"] += 1
            continue
        if snapshot:
            baseline = snapshot["source_payload"]
        elif original is not None and sid in old and original_links.get(sid) == lid:
            baseline = normalize(old[sid], original_links)
        else:
            baseline = None
        if actual == incoming:
            if snapshot and baseline == incoming:
                counts["unchanged"] += 1
            else:
                actions.append(("capture", sid, lid, incoming, target["fingerprint"]))
        elif baseline is not None and actual == baseline:
            actions.append(("update", sid, lid, incoming, target["fingerprint"]))
        else:
            counts["local_or_unverified_conflict"] += 1
    counts.update(a[0] for a in actions)
    return actions, counts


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
         is_active,resigned_at,resigned_by,resign_reason,reactivated_at,reactivated_by,reactivated_note,
         md5(to_jsonb(u)::text) AS fingerprint FROM user_rh u) x),
      'snapshots',(SELECT coalesce(json_agg(x),'[]') FROM ems2_roster_employment x)); ROLLBACK;"""))
    # Position is used only to select new medical accounts for tracking.
    for row in target["users"]:
        row["position"] = None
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
    actions, counts = plan(source, target["users"], links, target["snapshots"], original, old_links)
    current = {int(r["id"]): r for r in target["users"]}
    transitions = Counter(f"{current[lid]['is_active']}->{payload['is_active']}"
                          for action, _, lid, payload, _ in actions if action == "update")
    print(json.dumps({"actions": counts, "active_transitions": transitions}, indent=2))
    if not args.apply or not actions:
        return
    apply_actions(args.container, actions, digest)


def apply_actions(container, actions, digest):
    payload = json.dumps([{"action": action, "source_id": sid, "local_id": lid, "payload": data,
                           "fingerprint": fingerprint, "digest": digest}
                          for action, sid, lid, data, fingerprint in actions],
                         ensure_ascii=True).replace("'", "''")
    postgres(container, f"""SET standard_conforming_strings=on; BEGIN;
      SELECT pg_advisory_xact_lock(1804202627);
      CREATE TEMP TABLE incoming ON COMMIT DROP AS SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
        AS x(action text,source_id integer,local_id integer,payload jsonb,fingerprint text,digest text);
      SELECT u.id FROM user_rh u JOIN incoming i ON u.id=i.local_id FOR UPDATE OF u;
      CREATE TEMP TABLE verified ON COMMIT DROP AS SELECT i.*,u.is_active AS previous_active
        FROM incoming i JOIN user_rh u ON u.id=i.local_id
        WHERE md5(to_jsonb(u)::text)=i.fingerprint;
      UPDATE user_rh u SET is_active=p.is_active,resigned_at=p.resigned_at,resigned_by=p.resigned_by,
        resign_reason=p.resign_reason,reactivated_at=p.reactivated_at,reactivated_by=p.reactivated_by,
        reactivated_note=p.reactivated_note FROM verified v,
        LATERAL jsonb_to_record(v.payload) AS p(is_active integer,resigned_at timestamp,resigned_by integer,
          resign_reason text,reactivated_at timestamp,reactivated_by integer,reactivated_note text)
        WHERE v.action='update' AND u.id=v.local_id;
      UPDATE login_devices d SET expires_at=CURRENT_TIMESTAMP FROM verified v
        WHERE v.action='update' AND d.user_id=v.local_id
          AND v.previous_active IS DISTINCT FROM (v.payload->>'is_active')::smallint;
      INSERT INTO ems2_roster_employment(source_id,local_id,source_payload,baseline_dump_sha256)
        SELECT v.source_id,v.local_id,v.payload,coalesce(v.digest,s.baseline_dump_sha256)
        FROM verified v LEFT JOIN ems2_roster_employment s ON s.source_id=v.source_id
        WHERE v.action='capture' OR v.digest IS NOT NULL OR s.source_id IS NOT NULL
        ON CONFLICT(source_id) DO UPDATE SET source_payload=excluded.source_payload,captured_at=CURRENT_TIMESTAMP
          WHERE ems2_roster_employment.local_id=excluded.local_id;
      COMMIT;""")


if __name__ == "__main__":
    main()

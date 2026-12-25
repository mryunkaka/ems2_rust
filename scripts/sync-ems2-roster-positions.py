#!/usr/bin/env python3
"""Synchronize verified source positions without overwriting local position changes."""
import argparse
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import runpy
import subprocess

from ems2_staff_identity import medic_links

ROOT = Path(__file__).resolve().parents[1]
MEDICAL = {"trainee", "paramedic", "co_asst", "general_practitioner", "specialist"}


def plan(source, local, links, snapshots, original=None, original_links=None):
    local_by_id = {int(row["id"]): row for row in local}
    existing = {int(row["source_id"]): row for row in snapshots}
    baseline = {int(row["id"]): row for row in original or []}
    actions, counts = [], Counter()
    for row in source:
        sid = int(row["id"])
        lid = links.get(sid)
        snapshot = existing.get(sid)
        if not snapshot and row["position"] not in MEDICAL:
            continue
        if lid is None or (snapshot and int(snapshot["local_id"]) != lid):
            counts["identity_unverified"] += 1
            continue
        current = local_by_id[lid]
        position = row["position"]
        if snapshot:
            previous = snapshot["source_position"]
            if current["position"] == position:
                if previous != position:
                    actions.append(("capture", row, current))
                else:
                    counts["unchanged"] += 1
            elif current["position"] == previous:
                actions.append(("update", row, current))
            else:
                counts["local_conflict"] += 1
            continue
        if current["position"] == position:
            actions.append(("capture", row, current))
        elif (sid in baseline and original_links and original_links.get(sid) == lid
              and current["position"] == baseline[sid]["position"]):
            actions.append(("update", row, current))
        else:
            counts["unverified_baseline"] += 1
    counts.update(action for action, _, _ in actions)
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
         position,md5(to_jsonb(u)::text) AS fingerprint FROM user_rh u) x),
      'snapshots',(SELECT coalesce(json_agg(x),'[]') FROM ems2_roster_positions x)); ROLLBACK;"""))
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
    print(json.dumps(counts, indent=2))
    if not args.apply or not actions:
        return
    incoming = []
    for action, row, lid in ((action, row, links[int(row["id"])]) for action, row, _ in actions):
        local = next(u for u in target["users"] if int(u["id"]) == lid)
        incoming.append({"action": action, "source_id": int(row["id"]), "local_id": lid,
                         "position": row["position"], "updated_at": row["updated_at"],
                         "fingerprint": local["fingerprint"], "digest": digest})
    payload = json.dumps(incoming, ensure_ascii=True).replace("'", "''")
    postgres(args.container, f"""SET standard_conforming_strings=on; BEGIN;
      SELECT pg_advisory_xact_lock(1804202626);
      CREATE TEMP TABLE incoming ON COMMIT DROP AS SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
        AS x(action text,source_id integer,local_id integer,position text,updated_at timestamp,
             fingerprint text,digest text);
      SELECT u.id FROM user_rh u JOIN incoming i ON u.id=i.local_id FOR UPDATE OF u;
      CREATE TEMP TABLE verified ON COMMIT DROP AS SELECT i.* FROM incoming i JOIN user_rh u ON u.id=i.local_id
        WHERE md5(to_jsonb(u)::text)=i.fingerprint;
      UPDATE user_rh u SET position=i.position FROM verified i WHERE i.action='update' AND u.id=i.local_id;
      INSERT INTO ems2_roster_positions(source_id,local_id,source_position,source_updated_at,baseline_dump_sha256)
        SELECT i.source_id,i.local_id,i.position,i.updated_at,coalesce(i.digest,p.baseline_dump_sha256)
        FROM verified i LEFT JOIN ems2_roster_positions p ON p.source_id=i.source_id
        WHERE i.action='capture' OR i.digest IS NOT NULL OR p.source_id IS NOT NULL
        ON CONFLICT(source_id) DO UPDATE SET source_position=excluded.source_position,
          source_updated_at=excluded.source_updated_at,captured_at=CURRENT_TIMESTAMP
          WHERE ems2_roster_positions.local_id=excluded.local_id;
      COMMIT;""")


if __name__ == "__main__":
    main()

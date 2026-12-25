#!/usr/bin/env python3
"""Refresh forensic display snapshots without changing local account documents."""
import argparse
from collections import Counter
import json
import os
from pathlib import Path
import runpy
import subprocess

from ems2_forensic_medics import DATES, DOCUMENTS, plan_fields
from ems2_staff_identity import medic_links

ROOT = Path(__file__).resolve().parents[1]


def postgres(container, sql):
    return subprocess.check_output(
        ["docker", "exec", "-i", container, "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=sql, text=True,
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source-root", type=Path, default=os.environ.get("EMS2_SOURCE_ROOT"))
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--seed-dump", type=Path)
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if not args.source_root:
        parser.error("--source-root or EMS2_SOURCE_ROOT required")
    source = json.loads(subprocess.check_output(
        ["php", str(ROOT / "scripts/audit-ems2-forensic-medics.php")],
        env={**os.environ, "EMS2_SOURCE_ROOT": str(args.source_root.resolve())}, text=True))
    columns = ",".join(("id", "full_name", "citizen_id", "unit_code", "kode_nomor_induk_rs",
                        "tanggal_lahir_ic", "no_hp_ic", *DOCUMENTS, *DATES))
    target = json.loads(postgres(args.container, f"""BEGIN READ ONLY; SELECT json_build_object(
        'users',(SELECT coalesce(json_agg(x),'[]') FROM
          (SELECT {columns},md5(to_jsonb(u)::text) AS fingerprint FROM user_rh u) x),
        'snapshots',(SELECT coalesce(json_agg(s),'[]') FROM ems2_forensic_medics_snapshots s)
        ); ROLLBACK;"""))
    users = target["users"]
    local = {int(row["id"]): row for row in users}
    snapshots = {int(row["source_id"]): row for row in target["snapshots"]}
    links = medic_links(source, users)
    baseline, baseline_links = {}, {}
    if args.seed_dump:
        read_dump = runpy.run_path(str(ROOT / "scripts/audit-ems2-roster-dump-provenance.py"))["read_dump"]
        original = read_dump(args.seed_dump, include_forensic=True)["forensic"]
        baseline = {int(row["id"]): row for row in original}
        baseline_links = medic_links(original, users)
    changes, counts = [], Counter()
    for row in source:
        sid = int(row["id"])
        lid = links.get(sid)
        snapshot = snapshots.get(sid)
        if lid is None or (snapshot and int(snapshot["local_id"]) != lid):
            counts["identity_unverified"] += 1
            continue
        current = local[lid]
        old = baseline.get(sid) if baseline_links.get(sid) == lid else None
        planned = plan_fields(row, current, old, snapshot)
        if snapshot and all(planned[key] == snapshot[key] for key in planned):
            counts["unchanged"] += 1
            continue
        if not planned["source_fields"]:
            counts["local_conflict"] += 1
            continue
        changes.append({"source_id": sid, "local_id": lid, "fingerprint": current["fingerprint"], **planned})
    counts["snapshots_to_write"] = len(changes)
    print(json.dumps(counts, indent=2))
    if not args.apply or not changes:
        return
    payload = json.dumps(changes, ensure_ascii=True).replace("'", "''")
    result = postgres(args.container, f"""SET standard_conforming_strings=on; BEGIN;
      CREATE TEMP TABLE incoming ON COMMIT DROP AS SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
        AS x(source_id integer,local_id integer,fingerprint text,source_fields jsonb,local_fields jsonb);
      SELECT u.id FROM user_rh u JOIN incoming i ON u.id=i.local_id FOR UPDATE OF u;
      WITH saved AS (
        INSERT INTO ems2_forensic_medics_snapshots(source_id,local_id,source_fields,local_fields)
        SELECT i.source_id,i.local_id,i.source_fields,i.local_fields FROM incoming i JOIN user_rh u ON u.id=i.local_id
        WHERE md5(to_jsonb(u)::text)=i.fingerprint
        ON CONFLICT(source_id) DO UPDATE SET source_fields=excluded.source_fields,
          local_fields=excluded.local_fields,captured_at=CURRENT_TIMESTAMP
          WHERE ems2_forensic_medics_snapshots.local_id=excluded.local_id
        RETURNING source_id
      ) SELECT count(*) FROM saved; COMMIT;""")
    print("Snapshots written:", next((line for line in reversed(result.splitlines()) if line.isdigit()), "unknown"))


if __name__ == "__main__":
    main()

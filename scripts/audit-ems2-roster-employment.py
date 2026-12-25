#!/usr/bin/env python3
"""Check whether employment differences have a verified source-only baseline."""
import argparse
from collections import Counter
from datetime import datetime
import json
import os
from pathlib import Path
import runpy
import subprocess

from ems2_staff_identity import medic_links

ROOT = Path(__file__).resolve().parents[1]
FIELDS = ("is_active", "resigned_at", "resigned_by", "resign_reason",
          "reactivated_at", "reactivated_by", "reactivated_note")
REFERENCES = {"resigned_by", "reactivated_by"}


def employment(row, links=None):
    values = []
    for field in FIELDS:
        value = row.get(field)
        if value is not None and field in REFERENCES and links is not None:
            if int(value) not in links:
                return None
            value = links[int(value)]
        if value is not None and field.endswith("_at"):
            value = datetime.fromisoformat(str(value)).replace(tzinfo=None).isoformat()
        values.append(None if value is None else str(value))
    return tuple(values)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("dump", type=Path)
    parser.add_argument("--source-root", type=Path, required=True)
    parser.add_argument("--container", default="ems2-rust-postgres")
    args = parser.parse_args()
    env = dict(os.environ, EMS2_SOURCE_ROOT=str(args.source_root.resolve()))
    source = json.loads(subprocess.check_output(
        ["php", str(ROOT / "scripts/export-ems2-roster-positions.php")], env=env, text=True))
    original = runpy.run_path(str(ROOT / "scripts/audit-ems2-roster-dump-provenance.py"))["read_dump"](args.dump)["users"]
    sql = """BEGIN READ ONLY; SELECT coalesce(json_agg(x),'[]') FROM
      (SELECT id,full_name,citizen_id,unit_code,kode_nomor_induk_rs,tanggal_masuk,tanggal_lahir_ic,no_hp_ic,
       is_active,resigned_at,resigned_by,resign_reason,reactivated_at,reactivated_by,reactivated_note FROM user_rh) x;
       ROLLBACK;"""
    local = json.loads(subprocess.check_output(
        ["docker", "exec", "-i", args.container, "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'], input=sql, text=True))
    links, old_links = medic_links(source, local), medic_links(original, local)
    current = {int(r["id"]): r for r in local}
    old = {int(r["id"]): r for r in original}
    counts = Counter()
    for row in source:
        sid = int(row["id"])
        lid = links.get(sid)
        if lid is None or old_links.get(sid) != lid or sid not in old:
            continue
        target = current[lid]
        if str(row["is_active"]) == str(target["is_active"]):
            continue
        before, live, actual = employment(old[sid], old_links), employment(row, links), employment(target)
        if before is None or live is None:
            counts["unresolved_actor"] += 1
        elif actual == before:
            counts["source_changed"] += 1
        elif live == actual:
            counts["equal"] += 1
        else:
            counts["local_or_conflicting"] += 1
        counts["reactivation_evidence" if row.get("reactivated_at") and
               row["reactivated_at"] != old[sid].get("reactivated_at") else "no_new_reactivation"] += 1
    print(json.dumps(counts, indent=2))


if __name__ == "__main__":
    main()

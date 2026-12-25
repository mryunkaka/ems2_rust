#!/usr/bin/env python3
"""Preserve historical records while excluding verified source-removed records from roster counts."""
import argparse
from collections import Counter, defaultdict
import hashlib
import json
import os
from pathlib import Path
import runpy
import subprocess

from ems2_staff_identity import medic_links

ROOT = Path(__file__).resolve().parents[1]


def postgres(container, sql):
    return subprocess.run(["docker", "exec", "-i", container, "sh", "-c",
                           'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
                          input=sql, text=True, capture_output=True, check=True).stdout


def candidates(local, live_codes, original, links, code, user, value):
    originals = defaultdict(list)
    for row in original:
        originals[row[code]].append(row)
    found = []
    for row in local:
        key = row[code]
        matches = [old for old in originals[key] if links.get(int(old[user])) == int(row[user])
                   and str(old[value]) == str(row[value])]
        if key and key not in live_codes and len(originals[key]) == 1 and len(matches) == 1:
            found.append(row)
    return found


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
    codes = json.loads(subprocess.check_output(
        ["php", str(ROOT / "scripts/export-ems2-roster-archive-codes.php")], env=env, text=True))
    if not codes["leaves"] or not codes["cases"]:
        raise RuntimeError("Empty source data; archive evidence preserved")
    live_codes = {kind: set(values) for kind, values in codes.items()}
    target = json.loads(postgres(args.container, """BEGIN READ ONLY; SELECT json_build_object(
      'users',(SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT id,full_name,citizen_id,unit_code,kode_nomor_induk_rs,tanggal_masuk,tanggal_lahir_ic,no_hp_ic FROM user_rh) x),
      'leaves',(SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT id,user_id,request_code,status,md5(to_jsonb(c)::text) AS fingerprint FROM cuti_requests c) x),
      'cases',(SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT id,subject_user_id,case_code,total_points,md5(to_jsonb(c)::text) AS fingerprint FROM disciplinary_cases c) x),
      'archives',(SELECT coalesce(json_agg(x),'[]') FROM ems2_roster_archives x)); ROLLBACK;"""))
    entries = []
    if args.seed_dump:
        read_dump = runpy.run_path(str(ROOT / "scripts/audit-ems2-roster-dump-provenance.py"))["read_dump"]
        original = read_dump(args.seed_dump)
        links = medic_links(original["users"], target["users"])
        with args.seed_dump.open("rb") as file:
            digest = hashlib.file_digest(file, "sha256").hexdigest()
        for kind, label, code, user, value in (
            ("leaves", "leave", "request_code", "user_id", "status"),
            ("cases", "discipline", "case_code", "subject_user_id", "total_points"),
        ):
            rows = candidates(target[kind], live_codes[kind], original[kind], links, code, user, value)
            entries.extend({"kind": label, "local_id": r["id"], "source_code": r[code],
                            "local_fingerprint": r["fingerprint"], "dump_sha256": digest} for r in rows)
    existing = target["archives"]
    restored = [a for a in existing if a["source_code"] in live_codes[
        "leaves" if a["kind"] == "leave" else "cases"]]
    print(json.dumps({"verified_candidates": dict(Counter(a["kind"] for a in entries)),
                      "source_reappeared": len(restored)}, indent=2))
    if not args.apply:
        return
    payload = json.dumps(entries, ensure_ascii=True).replace("'", "''")
    restored_payload = json.dumps(restored, ensure_ascii=True).replace("'", "''")
    postgres(args.container, f"""SET standard_conforming_strings=on; BEGIN;
      SELECT pg_advisory_xact_lock(1804202625);
      DELETE FROM ems2_roster_archives a USING jsonb_to_recordset('{restored_payload}'::jsonb)
        AS x(kind text,local_id bigint,source_code text,local_fingerprint text)
        WHERE a.kind=x.kind AND a.local_id=x.local_id AND a.source_code=x.source_code;
      WITH incoming AS (SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
        AS x(kind text,local_id bigint,source_code text,local_fingerprint text,dump_sha256 text)),
      verified AS (
        SELECT i.* FROM incoming i JOIN cuti_requests c ON i.kind='leave' AND c.id=i.local_id
          AND c.request_code=i.source_code AND md5(to_jsonb(c)::text)=i.local_fingerprint
        UNION ALL
        SELECT i.* FROM incoming i JOIN disciplinary_cases c ON i.kind='discipline' AND c.id=i.local_id
          AND c.case_code=i.source_code AND md5(to_jsonb(c)::text)=i.local_fingerprint
      ) INSERT INTO ems2_roster_archives(kind,local_id,source_code,local_fingerprint,dump_sha256)
        SELECT * FROM verified ON CONFLICT(kind,local_id) DO NOTHING;
      COMMIT;""")


if __name__ == "__main__":
    main()

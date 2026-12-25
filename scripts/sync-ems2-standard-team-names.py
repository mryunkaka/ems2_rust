#!/usr/bin/env python3
"""Refresh source team names only for matching record and staff identities."""
import argparse
from collections import Counter
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import tempfile

from ems2_record_identity import identity_status

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("snapshots", ROOT / "scripts/sync-ems2-standard-record-snapshots.py")
snapshots = importlib.util.module_from_spec(spec)
spec.loader.exec_module(snapshots)


def staff_id(person):
    value = str(person.get("citizen_id") or "").strip().casefold()
    return "" if value in ("", "-", "—") else value


def team_name_change(record, old, local_staff):
    if record.get("provider") != "medical_center" or not old:
        return None
    if identity_status(old, record["cells"][1], record["patient"][:2]) != "same":
        return None
    source = record.get("team", [])
    roles = {"Asisten Operasi", "Diinput Oleh"}
    def key(person):
        return (person.get("role"), staff_id(person))
    source_counts = Counter(key(person) for person in source if person.get("role") in roles)
    local_counts = Counter(key(person) for person in local_staff if person.get("role") in roles)
    verified = []
    for person in source:
        identity = key(person)
        name = str(person.get("name") or "").strip()
        if (identity[0] in roles and identity[1] and source_counts[identity] == 1
                and local_counts[identity] == 1 and name not in ("", "-", "—")):
            verified.append({"role": identity[0], "citizen_id": identity[1], "name": name})
    verified.sort(key=key)
    if old["data"].get("verified_team_names", []) == verified:
        return None
    return {"id": record["id"], "code": old["record_code"], "created": old["source_created_at"],
            "data": {**old["data"], "verified_team_names": verified}, "old": old["data"],
            "old_created": old["source_created_at"]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    command = ["docker", "exec", "-i", "ems2-rust-postgres", "sh", "-c",
               'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq']

    def query(sql):
        result = subprocess.run(command, input=sql, text=True, capture_output=True)
        if result.returncode:
            raise RuntimeError("Snapshot operation failed")
        return result.stdout

    for unit in ("roxwood", "alta"):
        source = json.loads(subprocess.check_output(
            ["php", str(ROOT / "scripts/audit-ems2-source-medical-records.php")],
            env={**os.environ, "EMS2_UNIT_CODE": unit}, text=True))
        rows = json.loads(query(f"""BEGIN READ ONLY; SELECT coalesce(json_agg(x),'[]') FROM
          (SELECT s.source_id,s.record_code,s.source_created_at::text AS source_created_at,s.data,
            r.patient_name,r.patient_citizen_id,
            (SELECT coalesce(json_agg(p),'[]') FROM (
              SELECT 'Asisten Operasi' AS role,u.citizen_id FROM effective_medical_record_assistants m
                JOIN user_rh u ON u.id=m.assistant_user_id WHERE m.medical_record_id=r.id
              UNION ALL SELECT 'Diinput Oleh',c.citizen_id WHERE c.id IS NOT NULL
            ) p) AS staff
           FROM medical_record_source_snapshots s
           JOIN medical_records r ON r.record_code=s.record_code
           LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by
           WHERE s.unit_code='{unit}' AND NOT s.identity_conflict
             AND coalesce(r.visibility_scope,'standard')='standard'
             AND lower(coalesce(d.unit_code,c.unit_code,'roxwood'))='{unit}') x; ROLLBACK;"""))
        old = {row["source_id"]: row for row in rows}
        changes = []
        for record in source:
            row = old.get(record["id"])
            if not row or row["patient_name"] != record["patient"][0]:
                continue
            if str(row["patient_citizen_id"] or "").strip() != str(record["patient"][1] or "").strip():
                continue
            if change := team_name_change(record, row, row["staff"]):
                changes.append(change)
        print(f"{unit}: team snapshots to refresh={len(changes)}", flush=True)
        if args.apply and changes:
            directory = ROOT / "storage/app/private/migration-backups"
            directory.mkdir(parents=True, exist_ok=True, mode=0o700)
            with tempfile.NamedTemporaryFile(mode="w", dir=directory, prefix="team-names-", suffix=".json", delete=False) as backup:
                json.dump([{"id": c["id"], "code": c["code"],
                            "verified_team_names": c["old"].get("verified_team_names")}
                           for c in changes], backup, ensure_ascii=False)
            print(snapshots.apply_changes(query, unit, changes).strip(), flush=True)


if __name__ == "__main__":
    main()

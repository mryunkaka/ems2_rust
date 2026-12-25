#!/usr/bin/env python3
"""Compare displayed medical team names with the source without printing identities."""
import json
import os
from pathlib import Path
import subprocess
from collections import Counter

ROOT = Path(__file__).resolve().parents[1]


def normalized(value):
    return " ".join(str(value or "").split()).casefold()


def main():
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        raise SystemExit("EMS2_SOURCE_ROOT required")
    command = ["docker", "exec", "-i", "ems2-rust-postgres", "sh", "-c",
               'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq']
    counts = Counter()
    for unit in ("roxwood", "alta"):
        source = json.loads(subprocess.check_output(
            ["php", str(ROOT / "scripts/audit-ems2-source-medical-records.php")],
            env={**os.environ, "EMS2_UNIT_CODE": unit}, text=True))
        sql = f"""BEGIN READ ONLY; SELECT coalesce(json_agg(x),'[]') FROM (
          SELECT r.record_code,r.patient_name,r.patient_citizen_id,
            coalesce(cn.full_name,c.full_name) AS creator,c.citizen_id AS creator_citizen,
            (SELECT coalesce(json_agg(json_build_object('name',a.name,'citizen',a.citizen)
               ORDER BY a.sort_order),'[]') FROM (
               SELECT coalesce(t.full_name,u.full_name) AS name,u.citizen_id AS citizen,m.sort_order
               FROM effective_medical_record_assistants m JOIN user_rh u ON u.id=m.assistant_user_id
               LEFT JOIN ems2_standard_record_team_names t ON t.medical_record_id=r.id
                 AND t.team_role='Asisten Operasi' AND t.citizen_id=lower(btrim(u.citizen_id))
               WHERE m.medical_record_id=r.id
               UNION ALL SELECT full_name || ' (riwayat sumber)',NULL,sort_order
               FROM medical_record_unlinked_assistants WHERE medical_record_id=r.id AND resolved_user_id IS NULL
            ) a) AS assistants
          FROM medical_records r LEFT JOIN user_rh d ON d.id=r.doctor_id
          LEFT JOIN user_rh c ON c.id=r.created_by
          LEFT JOIN ems2_standard_record_team_names cn ON cn.medical_record_id=r.id
            AND cn.team_role='Diinput Oleh' AND cn.citizen_id=lower(btrim(c.citizen_id))
          WHERE coalesce(r.visibility_scope,'standard')='standard'
            AND lower(coalesce(d.unit_code,c.unit_code,'roxwood'))='{unit}'
        ) x; ROLLBACK;"""
        local = json.loads(subprocess.check_output(command, input=sql, text=True))
        by_code = {r["record_code"]: r for r in local}
        for record in source:
            cells = record["cells"]
            target = by_code.get(cells[1])
            if not target or normalized(target["patient_name"]) != normalized(cells[2]) or \
                normalized(target["patient_citizen_id"]).strip("-—") != normalized(cells[4]).strip("-—"):
                counts["unmatched_record"] += 1
                continue
            counts["matched_record"] += 1
            for person in record["team"]:
                role = person["role"]
                if role not in ("Diinput Oleh", "Asisten Operasi"):
                    continue
                citizen = normalized(person.get("citizen_id"))
                if not citizen or citizen in ("-", "—"):
                    counts[role + "_without_citizen"] += 1
                    continue
                candidates = ([{"name": target["creator"], "citizen": target["creator_citizen"]}]
                              if role == "Diinput Oleh" else target["assistants"])
                matches = [p for p in candidates if normalized(p["citizen"]) == citizen]
                if len(matches) != 1:
                    counts[role + "_unmatched_identity"] += 1
                elif normalized(matches[0]["name"]) != normalized(person["name"]):
                    counts[role + "_name_difference"] += 1
                else:
                    counts[role + "_name_match"] += 1
    print(json.dumps(counts, indent=2))


if __name__ == "__main__":
    main()

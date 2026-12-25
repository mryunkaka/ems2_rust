#!/usr/bin/env python3
"""Prepare synthetic role accounts and source-derived navigation expectations for isolated QA."""
import argparse
from ems2_page_access import dashboard_denied
import json
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]
CASES = [
    ("roxwood", "Probation Manager", "Medis", "doctor"),
    ("alta", "Assisten Manager", "Human Capital", "doctor"),
    ("roxwood", "Lead Manager", "General Affair", "doctor"),
    ("alta", "Vice Director", "Executive", "doctor"),
    ("roxwood", "Staff", "Medis", "doctor"),
    ("alta", "Staff", "Medis", "trainee"),
    ("roxwood", "Head Manager", "Human Resource", "doctor"),
    ("alta", "Head Manager", "General Affair", "doctor"),
    ("roxwood", "Director", "Executive", "doctor"),
    ("alta", "Director", "Secretary", "doctor"),
    ("roxwood", "Interviewer & Trainer", "Human Resource", "doctor"),
    ("roxwood", "Interviewer & Trainer", "General Affair", "doctor"),
    ("alta", "Interviewer & Trainer", "Human Capital", "doctor"),
    ("roxwood", "Head Manager", "Forensic", "doctor"),
    ("roxwood", "Head Manager", "Disciplinary Committee", "doctor"),
    ("alta", "Head Manager", "Medical Affair", "doctor"),
]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source-root", required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--sql", type=Path, required=True)
    args = parser.parse_args()
    legacy = (ROOT / "src/http/handlers/legacy_dashboard.rs").read_text()
    aliases = dict(re.findall(r'\(\s*"(/dashboard/[^"]+\.php)"\s*,\s*"([^"]+)"', legacy))
    nav = dict((href, id_) for id_, href in re.findall(
        r'\{\s*id:\s*"([^"]+)"[^{}]*?href:\s*"([^"]+)"',
        (ROOT / "resources/js/components/app-shell/data.tsx").read_text()))
    mapping = {page.removeprefix("/dashboard/"): href for page, href in aliases.items() if href in nav}
    mapping["police_partnership_recap.php"] = "/dashboard/police-partnership/recap"
    mapping["event_manage.php"] = "/dashboard/events"
    mapping.pop("events.php", None)
    universe = sorted(set(mapping.values()))
    cases = []
    sql = ["CREATE EXTENSION IF NOT EXISTS pgcrypto;"]
    def quote(value):
        return "'" + value.replace("'", "''") + "'"
    for index, (unit, role, division, position) in enumerate(CASES, 1):
        name = f"Role QA {index:02}"
        user = dict(full_name=name, unit_code=unit, role=role, division=division, position=position)
        pages = json.loads(subprocess.check_output([
            "php", str(ROOT / "scripts/audit-ems2-navigation-source.php"), args.source_root, json.dumps(user)
        ], text=True))
        expected = {mapping[page] for page in pages if page in mapping}
        blocked = {mapping[page] for page in pages if page in mapping and mapping[page] in expected
                   and dashboard_denied(args.source_root, user, page)}
        cases.append({"name": name, "unit": unit, "role": role, "expected": sorted(expected - blocked), "blocked": sorted(blocked)})
        full_name, role_sql, unit_sql, position_sql, division_sql = map(quote, (name, role, unit, position, division))
        sql.append("INSERT INTO user_rh(full_name,pin,is_active,is_verified,role,unit_code,position,division,tanggal_lahir_ic,file_kontrak_kerja) "
                   f"VALUES ({full_name},crypt('1234',gen_salt('bf')),1,1,{role_sql},{unit_sql},{position_sql},{division_sql},'1998-04-28','qa/contract.png');")
    args.output.write_text(json.dumps({"universe": universe, "cases": cases}))
    args.sql.write_text("\n".join(sql))


if __name__ == "__main__":
    main()

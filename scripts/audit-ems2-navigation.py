#!/usr/bin/env python3
"""Compare the synthetic Rust navigation matrix with the source PHP sidebar."""
import argparse
from ems2_page_access import dashboard_denied
import collections
import json
import re
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

UNKNOWN_DENIED = {"user-management", "user-validations", "assistant-manager-candidates",
                  "recruitment-candidates", "medical-regulations", "pharmacy-packages"}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source-root", required=True)
    parser.add_argument("--rust-log", type=Path, required=True)
    parser.add_argument("--shared-hr-policy", action="store_true", help="Use Roxwood menus for both units and HR-only user management")
    args = parser.parse_args()
    aliases = dict(re.findall(
        r'\(\s*"/dashboard/([^"]+\.php)"\s*,\s*"([^"]+)"',
        (ROOT / "src/http/handlers/legacy_dashboard.rs").read_text(),
    ))
    nav = dict((href, id_) for id_, href in re.findall(
        r'\{\s*id:\s*"([^"]+)"[^{}]*?href:\s*"([^"]+)"',
        (ROOT / "resources/js/components/app-shell/data.tsx").read_text(),
    ))
    mapping = {page: nav[path] for page, path in aliases.items() if path in nav}
    mapping["police_partnership_recap.php"] = "police-partnership-recap"
    mapping["event_manage.php"] = "events"
    mapping.pop("events.php", None)
    rows = [
        json.loads(line.split("NAV_AUDIT ", 1)[1])
        for line in args.rust_log.read_text().splitlines() if "NAV_AUDIT " in line
    ]
    cases = {(r["unit"], r["role"], r["division"], r["position"]) for r in rows}
    roles = {"Staff", "Probation Manager", "Assisten Manager", "Lead Manager", "Head Manager",
             "Vice Director", "Director", "Interviewer & Trainer"}
    divisions = {"Medis", "Executive", "Secretary", "Human Capital", "Human Resource",
                 "Disciplinary Committee", "General Affair", "Medical Affair", "Forensic", "Unknown"}
    expected_cases = {(u, r, d, p) for u in ("roxwood", "alta") for r in roles
                      for d in divisions for p in ("doctor", "trainee")}
    if len(rows) != len(expected_cases) or cases != expected_cases or len(mapping) < 80:
        raise SystemExit("Incomplete navigation matrix or route mapping")

    universe = set(mapping.values())
    differences = collections.defaultdict(list)
    blocked = collections.Counter()
    for row in rows:
        user = {key: row[key] for key in ("role", "division", "position")}
        user.update(full_name=row["name"], unit_code="roxwood" if args.shared_hr_policy else row["unit"])
        source = json.loads(subprocess.check_output([
            "php", str(ROOT / "scripts/audit-ems2-navigation-source.php"),
            args.source_root, json.dumps(user),
        ]))
        expected = {mapping[page] for page in source if page in mapping}
        if args.shared_hr_policy and row["division"] == "General Affair":
            expected.discard("user-management")
        actual = universe - set(row["hidden"])
        if "documents" in row["hidden"]:
            actual.difference_update(["document-library", "document-management"])
        case = (row["unit"], row["role"], row["division"], row["position"])
        if row["division"] == "Unknown":
            forbidden = (UNKNOWN_DENIED - {"medical-regulations", "pharmacy-packages"}) & actual
            if forbidden:
                raise SystemExit(f"Unexpected administrative access for {case}: {sorted(forbidden)}")
        for kind, ids in (("missing", expected - actual), ("extra", actual - expected)):
            for id_ in ids:
                if kind == "missing":
                    pages = [page for page in source if mapping.get(page) == id_]
                    if pages and all(dashboard_denied(args.source_root, user, page) for page in pages):
                        blocked[id_] += 1
                        continue
                differences[kind, id_].append(case)

    print(f"Cases={len(rows)} mapped={len(mapping)} differences={len(differences)}")
    print("Hidden links denied by PHP guard:", dict(sorted(blocked.items())))
    unexpected = False
    for (kind, id_), cases in sorted(differences.items()):
        restricted = kind == "missing" and id_ in UNKNOWN_DENIED and all(case[2] == "Unknown" for case in cases)
        print(f"{'Restricted' if restricted else 'Mismatch'} {kind} {id_}: {len(cases)}")
        if not restricted:
            print("Examples:", cases[:3])
        unexpected |= not restricted
    return int(unexpected)


if __name__ == "__main__":
    raise SystemExit(main())

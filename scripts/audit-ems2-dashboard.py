#!/usr/bin/env python3
"""Compare dashboard metrics against the read-only EMS2 database."""
import argparse
import json
import os
import re
from datetime import date
from pathlib import Path
import subprocess
import unicodedata
from urllib.parse import unquote

import requests
from html.parser import HTMLParser

ROOT = Path(__file__).resolve().parents[1]

def source_name_key(value):
    if value is None:
        return None
    return "".join(c for c in unicodedata.normalize("NFKD", value.casefold()) if not unicodedata.combining(c))


def compare_winners(expected, actual):
    differences = []
    for period in expected.keys() | actual.keys():
        source, target = expected.get(period), actual.get(period)
        if not source or not target:
            differences.append(period)
            continue
        names = {source_name_key(name) for name in source["names"]}
        if source_name_key(target["medic"] or "-") not in names or abs(source["total"] - target["total"]) > 0.001:
            differences.append(period)
    return sorted(differences)


def dashboard_database_winners(container, unit, start, end):
    if unit not in ("roxwood", "alta") or date.fromisoformat(start) > date.fromisoformat(end):
        raise ValueError("Invalid winner query parameters")
    source = (ROOT / "src/http/handlers/dashboard.rs").read_text().split("async fn pharmacy_winner_values(", 1)[1]
    match = re.search(r'r#"(WITH clock AS .*?)"#', source, re.S)
    if not match:
        raise ValueError("Dashboard winner SQL not found")
    query = match.group(1)
    for key, value in (("unit", unit), ("first", start), ("last", end)):
        query = query.replace("{" + key + "}", "'" + value + "'")
    return postgres_readonly(container, """SELECT json_object_agg(period,
        json_build_object('medic',name,'total',total)) FROM (""" + query + ") winners")


def postgres_readonly(container, query):
    sql = "BEGIN READ ONLY; " + query + "; ROLLBACK;"
    output = subprocess.check_output(
        ["docker", "exec", "-i", container, "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=sql, text=True)
    return json.loads(output)


def dashboard_database_metrics(container, unit, start, end):
    """Run the dashboard's aggregate SQL in a read-only PostgreSQL transaction."""
    if unit not in ("roxwood", "alta"):
        raise ValueError("Invalid unit")
    if date.fromisoformat(start) > date.fromisoformat(end):
        raise ValueError("Invalid date range")
    source = (ROOT / "src/http/handlers/dashboard.rs").read_text()
    source = source.split("async fn weekly_summary(", 1)[1].split("    let weeks =", 1)[0]
    result = {}
    for group in ("pharmacy", "medical"):
        match = re.search(r'let ' + group + r' = db::query!\(\s*r#"(.*?)"#', source, re.S)
        if not match:
            raise ValueError(f"Dashboard SQL not found for {group}")
        query = match.group(1)
        for key, value in (("unit", unit), ("first", start), ("last", end)):
            query = query.replace("{" + key + "}", "'" + value + "'")
        result[group] = list(postgres_readonly(container, "SELECT row_to_json(metrics) FROM (" + query + ") metrics").items())
    return result


def dashboard_database_weeks(container, unit, anchor):
    if unit not in ("roxwood", "alta"):
        raise ValueError("Invalid unit")
    anchor = date.fromisoformat(anchor).isoformat()
    source = (ROOT / "src/http/handlers/dashboard.rs").read_text()
    source = source.split("async fn weekly_summary(", 1)[1]
    match = re.search(r'let weeks = db::query!\(\s*r#"(.*?)"#', source, re.S)
    if not match:
        raise ValueError("Dashboard weekly SQL not found")
    query = match.group(1)
    clock = "CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'"
    if clock not in query:
        raise ValueError("Dashboard weekly clock not found")
    query = query.replace(clock, "TIMESTAMP '" + anchor + "'").replace("{unit}", "'" + unit + "'")
    return postgres_readonly(container, "SELECT json_agg(weeks ORDER BY start) FROM (" + query + ") weeks")


class PageProps(HTMLParser):
    def __init__(self):
        super().__init__()
        self.active = False
        self.data = ""

    def handle_starttag(self, tag, attrs):
        if tag == "script" and dict(attrs).get("type") == "application/json":
            self.active = True

    def handle_endtag(self, tag):
        if tag == "script":
            self.active = False

    def handle_data(self, data):
        if self.active:
            self.data += data


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--unit", choices=("roxwood", "alta"), default="roxwood")
    parser.add_argument("--from", dest="start", required=True)
    parser.add_argument("--to", dest="end", required=True)
    parser.add_argument("--database-container", help="Compare read-only PostgreSQL aggregates without creating a live login session")
    parser.add_argument("--weeks", action="store_true", help="Also compare the four weeks ending in the selected week")
    parser.add_argument("--winners", action="store_true", help="Compare current weekly, monthly and range winners")
    args = parser.parse_args()
    if args.weeks and not args.database_container:
        parser.error("--weeks requires --database-container")
    if args.winners and not args.database_container:
        parser.error("--winners requires --database-container")
    expected = json.loads(subprocess.check_output(
        ["php", str(ROOT / "scripts/audit-ems2-dashboard.php"), args.unit, args.start, args.end]
        + (["--weeks"] if args.weeks else []) + (["--winners"] if args.winners else []), text=True))
    if args.database_container:
        actual = dashboard_database_metrics(args.database_container, args.unit, args.start, args.end)
        mismatch = 0
        for group in ("pharmacy", "medical"):
            if len(actual[group]) != len(expected[group]):
                raise ValueError(f"Unexpected metric count for {group}")
            for (label, value), source in zip(actual[group], expected[group]):
                if value != source:
                    print(f"{group}.{label}: source={source} rust={value}")
                    mismatch += 1
        if args.weeks:
            weeks = dashboard_database_weeks(args.database_container, args.unit, args.end)
            if len(weeks) != len(expected["weeks"]):
                raise ValueError("Unexpected weekly result count")
            for actual, source in zip(weeks, expected["weeks"]):
                for field in ("start", "finish", "income", "winner", "bonus"):
                    left, right = actual[field], source[field]
                    if field == "winner":
                        left, right = source_name_key(left), source_name_key(right)
                    if left != right:
                        print(f"week {source['start']} {field} differs")
                        mismatch += 1
        if args.winners:
            differences = compare_winners(expected["winners"], dashboard_database_winners(
                args.database_container, args.unit, args.start, args.end))
            for period in differences:
                print(f"Winner {period} differs")
            mismatch += len(differences)
        print(f"Compared 20 metrics{', 4 weeks' if args.weeks else ''}{', 7 winners' if args.winners else ''}, mismatches={mismatch}")
        return int(mismatch > 0)
    session = requests.Session()
    base = os.environ.get("EMS2_RUST_URL", "https://roxwoodhospitalime.my.id")
    session.get(base + "/login", timeout=30).raise_for_status()
    session.post(base + "/login", json={"full_name": os.environ["EMS2_SOURCE_NAME"],
        "pin": os.environ["EMS2_SOURCE_PIN"]}, headers={
        "X-XSRF-TOKEN": unquote(session.cookies.get("XSRF-TOKEN", "")),
        "X-Requested-With": "XMLHttpRequest", "Accept": "application/json"}, timeout=30).raise_for_status()
    response = session.get(base + "/dashboard", params={"unit": args.unit, "range": "custom",
        "from": args.start, "to": args.end}, timeout=60)
    response.raise_for_status()
    page = PageProps()
    page.feed(response.text)
    weekly = json.loads(page.data)["props"]["dashboard"]["weekly"]
    mismatch = 0
    for group in ("pharmacy", "medical"):
        actual = weekly[group]
        if len(actual) != len(expected[group]):
            raise ValueError("Unexpected metric count")
        for metric, source in zip(actual, expected[group]):
            if metric["value"] != source:
                print(f"{metric['label']}: source={source} rust={metric['value']}")
                mismatch += 1
    print(f"Compared 20 metrics, mismatches={mismatch}")
    return int(mismatch > 0)


if __name__ == "__main__":
    raise SystemExit(main())

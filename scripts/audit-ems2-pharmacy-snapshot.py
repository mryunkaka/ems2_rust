#!/usr/bin/env python3
"""Compare EMS2 pharmacy anomaly aggregates with the Rust audit endpoint."""
import argparse
import collections
import json
import os
import pathlib
import re
from datetime import date
import subprocess
import unicodedata
from urllib.parse import unquote

import requests

ROOT = pathlib.Path(__file__).resolve().parents[1]


def comparison_key(value):
    return "".join(c for c in unicodedata.normalize("NFKD", (value or "").casefold())
                   if not unicodedata.combining(c))


def database_rankings(container, unit, start, end):
    if not re.fullmatch(r"[A-Za-z0-9_-]+", container) or unit not in ("roxwood", "alta"):
        raise ValueError("Invalid database or unit")
    start, end = date.fromisoformat(start).isoformat(), date.fromisoformat(end).isoformat()
    if start > end:
        raise ValueError("Invalid date range")
    handler = (ROOT / "src/http/handlers/pharmacy_audits.rs").read_text()
    section = handler.split("async fn rankings(", 1)[1]
    match = re.search(r'r#"(.+?)"#', section, re.S)
    if not match:
        raise ValueError("Ranking query not found")
    query = match[1]
    for key, value in (("source", "true"), ("unit", "'" + unit + "'"),
                       ("from", "'" + start + "'"), ("to", "'" + end + "'")):
        query = query.replace("{" + key + "}", value)
    sql = "BEGIN READ ONLY; SELECT coalesce(json_agg(r),'[]'::json) FROM (" + query + ") r; ROLLBACK;"
    return json.loads(subprocess.check_output(
        ["docker", "exec", "-i", container, "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=sql, text=True))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--from", dest="start", required=True)
    parser.add_argument("--to", dest="end", required=True)
    parser.add_argument("--unit", choices=("roxwood", "alta"), default="roxwood")
    parser.add_argument("--database-container", help="Compare read-only PostgreSQL ranking query without a live login")
    args = parser.parse_args()
    export = json.loads(subprocess.check_output(
        ["php", str(ROOT / "scripts/export-ems2-pharmacy-audit.php")], text=True))
    rows = [r for r in export["sales"] if (r["unit_code"] or "roxwood").lower() == args.unit
            and args.start <= r["created_at"][:10] <= args.end and r["medic_user_id"] is not None]
    rows.sort(key=lambda r: (r["medic_user_id"], r["created_at"], r["id"]))
    groups = {}
    batches = collections.defaultdict(list)
    previous = {}
    for row in rows:
        medic = row["medic_user_id"]
        day = row["created_at"][:10]
        key = (day, medic)
        group = groups.setdefault(key, {"name": "", "transactions": 0, "revenue": 0,
            "under_ten": 0, "under_sixty": 0, "same_package": 0})
        group["name"] = max(group["name"], row["medic_name"] or "", key=comparison_key)
        group["transactions"] += 1
        group["revenue"] += int(row["price"])
        batches[(day, medic, row["created_at"])].append(comparison_key(row["consumer_name"]))
        prev = previous.get(medic)
        if prev:
            import datetime
            seconds = int((datetime.datetime.fromisoformat(row["created_at"]) -
                           datetime.datetime.fromisoformat(prev["created_at"])).total_seconds())
            different = comparison_key(row["consumer_name"]) != comparison_key(prev["consumer_name"])
            group["under_ten"] += int(seconds < 10 and different)
            group["under_sixty"] += int(10 <= seconds <= 59 and different)
            group["same_package"] += int(60 <= seconds <= 300 and different and comparison_key(row["package_name"]) == comparison_key(prev["package_name"]))
        previous[medic] = row
    for (day, medic, _), consumers in batches.items():
        if len(consumers) >= 3 and len(set(consumers)) >= 2:
            group = groups[(day, medic)]
            group["batches"] = group.get("batches", 0) + 1
            group["batch_rows"] = group.get("batch_rows", 0) + len(consumers)
            group["max_batch"] = max(group.get("max_batch", 0), len(consumers))
    expected = collections.Counter()
    for (day, _), g in groups.items():
        batches_count, max_batch = g.get("batches", 0), g.get("max_batch", 0)
        score = g["under_ten"]*12 + g["under_sixty"]*5 + g["same_package"]*3 + batches_count*18 + max_batch*2
        if score:
            level = (3 if g["under_ten"] >= 3 or batches_count >= 1 or max_batch >= 10 or score >= 80
                     else 2 if g["under_ten"] >= 1 or score >= 35 else 1)
            expected[(day, comparison_key(g["name"]), g["transactions"], g["revenue"], g["under_ten"],
                      g["under_sixty"], g["same_package"], batches_count, g.get("batch_rows", 0),
                      max_batch, g["under_ten"] + g["under_sixty"] + g["same_package"], score, level)] += 1
    if args.database_container:
        rankings = database_rankings(args.database_container, args.unit, args.start, args.end)
    else:
        session = requests.Session()
        base = "https://roxwoodhospitalime.my.id"
        session.get(base + "/login", timeout=30).raise_for_status()
        session.post(base + "/login", json={"full_name": os.environ["EMS2_SOURCE_NAME"],
            "pin": os.environ["EMS2_SOURCE_PIN"]}, headers={
            "X-XSRF-TOKEN": unquote(session.cookies.get("XSRF-TOKEN", "")),
            "X-Requested-With": "XMLHttpRequest", "Accept": "application/json"}, timeout=30).raise_for_status()
        response = session.get(base + "/dashboard/pharmacy-billing-audit", params={
            "range": "custom", "from": args.start, "to": args.end, "unit": args.unit}, timeout=120)
        response.raise_for_status()
        import importlib.util
        spec = importlib.util.spec_from_file_location("audit_parser", ROOT / "scripts/audit-ems2-pharmacy-billing.py")
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        props = module.Props()
        props.feed(response.text)
        rankings = json.loads(props.data)["props"]["rankings"]
    actual = collections.Counter((r["day"], comparison_key(r["name"]), r["transactions"], r["revenue"],
        r["under_ten"], r["under_sixty"], r["same_package"], r["batches"], r["batch_rows"],
        r["max_batch"], r["suspicious"], r["score"], r["level"])
        for r in rankings)
    print(json.dumps({"source_rankings": sum(expected.values()), "target_rankings": sum(actual.values()),
        "matching": sum((expected & actual).values()), "source_only": sum((expected - actual).values()),
        "target_only": sum((actual - expected).values())}))
    return int(expected != actual)


if __name__ == "__main__":
    raise SystemExit(main())

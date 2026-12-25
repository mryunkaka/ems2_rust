#!/usr/bin/env python3
"""Compare authorized EMS2 billing audit aggregates without printing medic identities."""
import argparse
import importlib.util
import json
import os
import re
from collections import Counter
from datetime import datetime
from html.parser import HTMLParser
from urllib.parse import unquote
import requests

spec = importlib.util.spec_from_file_location("parser", "scripts/fetch-ems2-medical-record-snapshots.py")
parser = importlib.util.module_from_spec(spec)
spec.loader.exec_module(parser)

def walk(node):
    if isinstance(node, parser.Node):
        yield node
        for child in node.children:
            yield from walk(child)

class Props(HTMLParser):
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
    args = argparse.ArgumentParser()
    args.add_argument("--from", dest="start", required=True)
    args.add_argument("--to", dest="end", required=True)
    options = args.parse_args()
    name, pin = os.environ["EMS2_SOURCE_NAME"], os.environ["EMS2_SOURCE_PIN"]
    source = requests.Session()
    base = "https://ems2.saijaan.my.id"
    source.get(base + "/auth/login.php", timeout=30).raise_for_status()
    source.post(base + "/auth/login_process.php", data={"full_name": name, "pin": pin, "login_unit": "roxwood", "force_login": "1"}, timeout=30).raise_for_status()
    params = {"range": "custom", "from": options.start, "to": options.end}
    response = source.get(base + "/dashboard/farmasi_billing_audit.php", params=params, timeout=120)
    response.raise_for_status()
    tree = parser.parse(response.text)
    tables = [node for node in walk(tree) if node.tag == "table"]
    ranking_table = next(t for t in tables if any(n.tag == "th" and n.text().strip() == "Pola" for n in walk(t)))
    source_rows = Counter()
    for row in (n for n in walk(ranking_table) if n.tag == "tr"):
        cells = [n for n in row.children if isinstance(n, parser.Node) and n.tag == "td"]
        if len(cells) != 6:
            continue
        day = datetime.strptime(cells[0].text().strip(), "%d %b %Y").date().isoformat()
        medic = next(n.text().strip() for n in walk(cells[1]) if n.tag == "strong")
        level_text = cells[3].text()
        score = int(re.search(r"Skor\s+(\d+)", level_text).group(1))
        values = [int(n.text().strip()) for n in walk(cells[4]) if n.tag == "strong"]
        source_rows[(day, medic, score, *values[:4])] += 1
    daily_table = next(t for t in tables if any(n.tag == "th" and n.text().strip() == "Skor Janggal" for n in walk(t)))
    source_days = set()
    source_daily = Counter()
    for row in (n for n in walk(daily_table) if n.tag == "tr"):
        cells = [n for n in row.children if isinstance(n, parser.Node) and n.tag == "td"]
        if len(cells) == 5:
            day = datetime.strptime(next(n.text().strip() for n in walk(cells[0]) if n.tag == "strong"), "%d %b %Y").date().isoformat()
            source_days.add(day)
            transactions = int(re.search(r"(\d+)\s+transaksi", cells[0].text()).group(1))
            revenue = int(re.search(r"\$([\d.]+)", cells[1].text()).group(1).replace(".", ""))
            medics = int(cells[3].text().strip())
            score = int(cells[4].text().strip())
            source_daily[(day, transactions, revenue, medics, score)] += 1
    target = requests.Session()
    base = "https://roxwoodhospitalime.my.id"
    target.get(base + "/login", timeout=30).raise_for_status()
    target.post(base + "/login", json={"full_name": name, "pin": pin}, headers={
        "X-XSRF-TOKEN": unquote(target.cookies.get("XSRF-TOKEN", "")),
        "X-Requested-With": "XMLHttpRequest", "Accept": "application/json"}, timeout=30).raise_for_status()
    response = target.get(base + "/dashboard/pharmacy-billing-audit", params=params, timeout=120)
    response.raise_for_status()
    props = Props()
    props.feed(response.text)
    data = json.loads(props.data)["props"]
    target_daily = Counter((r["day"], r["transactions"], r["revenue"], r["medics"], r["score"])
                           for r in data["daily"])
    print("daily", json.dumps({"source": sum(source_daily.values()), "target": sum(target_daily.values()),
        "matching": sum((source_daily & target_daily).values()),
        "source_only": sum((source_daily - target_daily).values()),
        "target_only": sum((target_daily - source_daily).values())}))
    target_rows = Counter((r["day"], r["name"], r["score"], r["under_ten"], r["under_sixty"], r["same_package"], r["batches"]) for r in data["rankings"])
    if os.environ.get("AUDIT_DIAGNOSTICS") == "1":
        extra = target_rows - source_rows
        print("target-only rows on dates absent in source", sum(n for row,n in extra.items() if row[0] not in source_days),
              "source day range", min(source_days, default="-"), max(source_days, default="-"))
        for label, diff in [("source_only", source_rows - target_rows), ("target_only", target_rows - source_rows)]:
            by_day = Counter()
            for row, count in diff.items():
                by_day[row[0]] += count
            print(label, "days", len(by_day), "first_days", sorted(by_day.items())[:8])
        for row, count in (source_rows - target_rows).items():
            alternatives = [r[2:] for r in target_rows if r[:2] == row[:2]]
            same_metrics = sum(n for key,n in target_rows.items() if key[0] == row[0] and key[2:] == row[2:])
            print("source mismatch day/metrics", row[0], row[2:], "same metrics other name", same_metrics, "target metrics", alternatives[:5])
    print(json.dumps({"source_rows": sum(source_rows.values()), "target_rows": sum(target_rows.values()),
                      "matching_rows": sum((source_rows & target_rows).values()),
                      "source_only": sum((source_rows - target_rows).values()),
                      "target_only": sum((target_rows - source_rows).values())}))
if __name__ == "__main__":
    main()

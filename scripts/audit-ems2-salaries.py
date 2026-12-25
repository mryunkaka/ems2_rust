#!/usr/bin/env python3
"""Compare live Rust salary history against the read-only EMS2 export."""
import argparse
import collections
import json
import os
import pathlib
import subprocess
from html.parser import HTMLParser
from urllib.parse import unquote

import requests

ROOT = pathlib.Path(__file__).resolve().parents[1]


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
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--from", dest="start", required=True)
    parser.add_argument("--to", dest="end", required=True)
    parser.add_argument("--unit", choices=("roxwood", "alta"), default="roxwood")
    args = parser.parse_args()
    export = json.loads(subprocess.check_output(["php", str(ROOT / "scripts/export-ems2-salaries.php")], text=True))
    expected = {r["id"]: r for r in export["rows"] if r["unit_code"] == args.unit
                and args.start <= r["period_end"] <= args.end}
    base = "https://roxwoodhospitalime.my.id"
    session = requests.Session()
    session.get(base + "/login", timeout=30).raise_for_status()
    session.post(base + "/login", json={"full_name": os.environ["EMS2_SOURCE_NAME"],
        "pin": os.environ["EMS2_SOURCE_PIN"]}, headers={
        "X-XSRF-TOKEN": unquote(session.cookies.get("XSRF-TOKEN", "")),
        "X-Requested-With": "XMLHttpRequest", "Accept": "application/json"}, timeout=30).raise_for_status()
    response = session.get(base + "/dashboard/salaries", params={"range": "custom", "from": args.start,
        "to": args.end, "view": "source"}, timeout=60)
    response.raise_for_status()
    props = Props()
    props.feed(response.text)
    data = json.loads(props.data)["props"]
    if data["unit"] != args.unit or not data["source"] or not data["can_pay"]:
        raise ValueError("Audit requires a non-staff account in the selected unit")
    actual = {r["id"]: r for r in data["salaries"]}
    fields = {"medic_name": "name", "medic_jabatan": "position", "period_start": "start",
        "period_end": "end", "total_transaksi": "transactions", "total_item": "items",
        "total_rupiah": "revenue", "bonus_40": "bonus", "status": "status", "paid_by": "paid_by"}
    differences = collections.Counter()
    for id in expected.keys() & actual.keys():
        for source, target in fields.items():
            if expected[id][source] != actual[id][target]:
                differences[source] += 1
        if (expected[id]["paid_at"] or "")[:16] != (actual[id]["paid_at"] or "")[:16]:
            differences["paid_at"] += 1
    result = {"source": len(expected), "target": len(actual), "missing": len(expected.keys() - actual.keys()),
        "extra": len(actual.keys() - expected.keys()), "field_differences": dict(differences)}
    print(json.dumps(result))
    if result["missing"] or result["extra"] or differences:
        raise SystemExit(1)


if __name__ == "__main__":
    main()

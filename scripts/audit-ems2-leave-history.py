#!/usr/bin/env python3
"""Compare leave history codes, statuses and durations without printing personal data."""
import importlib.util
import json
import os
import re
from collections import Counter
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
    name, pin = os.environ["EMS2_SOURCE_NAME"], os.environ["EMS2_SOURCE_PIN"]
    source = requests.Session()
    base = "https://ems2.saijaan.my.id"
    source.get(base + "/auth/login.php", timeout=30).raise_for_status()
    source.post(base + "/auth/login_process.php", data={"full_name": name, "pin": pin,
        "login_unit": "roxwood", "force_login": "1"}, timeout=30).raise_for_status()
    response = source.get(base + "/dashboard/history_cuti_resign.php", timeout=60)
    response.raise_for_status()
    table = next(n for n in walk(parser.parse(response.text)) if n.tag == "table" and
        any(h.tag == "th" and h.text().strip() == "Periode Pengajuan" for h in walk(n)))
    src = Counter()
    for row in (n for n in walk(table) if n.tag == "tr"):
        cells = [n for n in row.children if isinstance(n, parser.Node) and n.tag == "td"]
        if len(cells) < 8:
            continue
        status = next((c.removeprefix("request-status-") for n in walk(cells[6])
            for c in n.attrs.get("class", "").split()
            if c in ("request-status-approved", "request-status-pending", "request-status-rejected")), None)
        days = re.search(r"(\d+)\s+hari", cells[5].text())
        if status and days:
            src[(cells[3].text().strip(), status, int(days.group(1)))] += 1
    target = requests.Session()
    base = "https://roxwoodhospitalime.my.id"
    target.get(base + "/login", timeout=30).raise_for_status()
    target.post(base + "/login", json={"full_name": name, "pin": pin}, headers={
        "X-XSRF-TOKEN": unquote(target.cookies.get("XSRF-TOKEN", "")),
        "X-Requested-With": "XMLHttpRequest", "Accept": "application/json"}, timeout=30).raise_for_status()
    response = target.get(base + "/dashboard/leave-history", timeout=60)
    response.raise_for_status()
    props = Props()
    props.feed(response.text)
    dst = Counter((r["code"], r["status"], r["days"]) for r in json.loads(props.data)["props"]["history"])
    src_codes = {code: (status, days) for code, status, days in src}
    dst_codes = {code: (status, days) for code, status, days in dst}
    mismatches = [(src_codes[c], dst_codes[c]) for c in src_codes.keys() & dst_codes.keys() if src_codes[c] != dst_codes[c]]
    print(json.dumps({"mismatch_status_days": mismatches, "shared_codes": len(src_codes.keys() & dst_codes.keys()),
                      "shared_status_or_days_differ": sum(src_codes[c] != dst_codes[c] for c in src_codes.keys() & dst_codes.keys()),
                      "source": sum(src.values()), "target": sum(dst.values()), "matching": sum((src & dst).values()),
                      "source_only": sum((src - dst).values()), "target_only": sum((dst - src).values())}))

if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Compare user exports without printing personal data."""
import importlib.util
import json
import os
import io
import zipfile
from xml.etree import ElementTree as ET
from collections import Counter
from pathlib import Path
from urllib.parse import unquote

import requests

spec = importlib.util.spec_from_file_location("candidate_audit", Path(__file__).with_name("audit-ems2-candidate-exports.py"))
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)


def indexed(rows):
    result = {}
    for row in rows[4:]:
        if row.get("A", "").isdigit() and row.get("B"):
            key = row["B"].strip().casefold()
            if key in result:
                raise ValueError("Duplicate user name")
            result[key] = row
    return result


def layout(content):
    ns = audit.NS
    with zipfile.ZipFile(io.BytesIO(content)) as archive:
        sheet = ET.fromstring(archive.read("xl/worksheets/sheet1.xml"))
        styles = ET.fromstring(archive.read("xl/styles.xml"))
        pane = sheet.find(".//m:pane", ns)
        view = sheet.find(".//m:sheetView", ns)
        cell = sheet.find(".//m:c[@r='A4']", ns)
        style = styles.find("m:cellXfs", ns)[int(cell.get("s", "0"))]
        fill = styles.find("m:fills", ns)[int(style.get("fillId", "0"))]
        fg = fill.find(".//m:fgColor", ns)
        return {"freeze_rows": pane.get("ySplit") if pane is not None else None,
                "zoom": view.get("zoomScale", "100") if view is not None else None,
                "header_color": fg.get("rgb", "")[-6:].upper() if fg is not None else None,
                "title_merged": any(n.get("ref") == "A1:M1" for n in sheet.findall(".//m:mergeCell", ns))}

def main():
    name, pin = os.environ["EMS2_SOURCE_NAME"], os.environ["EMS2_SOURCE_PIN"]
    source, target = requests.Session(), requests.Session()
    source.get("https://ems2.saijaan.my.id/auth/login.php", timeout=30).raise_for_status()
    source.post("https://ems2.saijaan.my.id/auth/login_process.php", data={
        "full_name": name, "pin": pin, "login_unit": "roxwood", "force_login": "1"},
        allow_redirects=False, timeout=30).raise_for_status()
    base = "https://roxwoodhospitalime.my.id"
    target.get(base + "/login", timeout=30).raise_for_status()
    target.post(base + "/login", json={"full_name": name, "pin": pin}, headers={
        "X-XSRF-TOKEN": unquote(target.cookies.get("XSRF-TOKEN", "")),
        "X-Requested-With": "XMLHttpRequest", "Accept": "application/json"}, timeout=30).raise_for_status()
    for mode in ("per_batch", "all"):
        a = source.get("https://ems2.saijaan.my.id/dashboard/manage_users_export.php", params={"view": mode}, timeout=120)
        b = target.get(base + "/dashboard/user-management/export", params={"view": mode, "source": "ems2"}, timeout=120)
        a.raise_for_status()
        b.raise_for_status()
        ar, br = audit.workbook(a.content), audit.workbook(b.content)
        ai, bi = indexed(ar), indexed(br)
        differences = Counter()
        for key in ai.keys() & bi.keys():
            for col in "BCDEFGHIJKLM":
                if ai[key].get(col, "") != bi[key].get(col, ""):
                    differences[col] += 1
        print(json.dumps({"mode": mode, "source": len(ai), "target": len(bi),
            "missing": len(ai.keys() - bi.keys()), "extra": len(bi.keys() - ai.keys()),
            "field_differences": dict(differences),
            "header_matches": ar[3] == br[3], "source_layout": layout(a.content),
            "target_layout": layout(b.content)}, ensure_ascii=False))


if __name__ == "__main__":
    main()

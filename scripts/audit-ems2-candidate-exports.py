#!/usr/bin/env python3
"""Compare medical candidate Excel exports without logging applicant data."""
import io
import json
import os
import zipfile
from collections import Counter
from xml.etree import ElementTree as ET
from urllib.parse import unquote

import requests

NS = {"m": "http://schemas.openxmlformats.org/spreadsheetml/2006/main"}


def workbook(content):
    with zipfile.ZipFile(io.BytesIO(content)) as archive:
        strings = []
        if "xl/sharedStrings.xml" in archive.namelist():
            strings = ["".join(node.itertext()) for node in
                       ET.fromstring(archive.read("xl/sharedStrings.xml")).findall("m:si", NS)]
        sheet = ET.fromstring(archive.read("xl/worksheets/sheet1.xml"))
        rows = []
        for row in sheet.findall(".//m:row", NS):
            cells = {}
            for cell in row.findall("m:c", NS):
                value = cell.findtext("m:v", default="", namespaces=NS)
                if cell.get("t") == "s" and value:
                    value = strings[int(value)]
                elif cell.get("t") == "inlineStr":
                    value = "".join(cell.find("m:is", NS).itertext())
                elif cell.get("t") not in ("str", "s") and value:
                    try:
                        number = float(value)
                        value = str(int(number)) if number.is_integer() else str(number)
                    except ValueError:
                        pass
                cells["".join(c for c in cell.get("r", "") if c.isalpha())] = value
            while len(rows) < int(row.get("r")) - 1:
                rows.append({})
            rows.append(cells)
        return rows


def indexed(rows):
    result = {}
    for row in rows[5:]:
        key = (row.get("B", "").strip().casefold(), row.get("C", "").strip().casefold())
        if not any(key):
            continue
        if key in result:
            raise ValueError("Duplicate candidate identity in export")
        result[key] = row
    return result


def layout(content):
    with zipfile.ZipFile(io.BytesIO(content)) as archive:
        sheet = ET.fromstring(archive.read("xl/worksheets/sheet1.xml"))
        styles = ET.fromstring(archive.read("xl/styles.xml"))
        pane = sheet.find(".//m:pane", NS)
        view = sheet.find(".//m:sheetView", NS)
        merges = sorted(n.get("ref") for n in sheet.findall(".//m:mergeCell", NS))
        cell = sheet.find(".//m:c[@r='A5']", NS)
        header_style = styles.find("m:cellXfs", NS)[int(cell.get("s", "0"))]
        fill = styles.find("m:fills", NS)[int(header_style.get("fillId", "0"))]
        foreground = fill.find(".//m:fgColor", NS)
        return {"freeze_rows": pane.get("ySplit") if pane is not None else None,
                "zoom": view.get("zoomScale") if view is not None else None,
                "merges": merges, "header_color": foreground.get("rgb", "")[-6:].upper()
                if foreground is not None else None}


def main():
    name, pin = os.environ["EMS2_SOURCE_NAME"], os.environ["EMS2_SOURCE_PIN"]
    source = requests.Session()
    source.get("https://ems2.saijaan.my.id/auth/login.php", timeout=30).raise_for_status()
    force = os.environ.get("EMS2_FORCE_LOGIN") == "1"
    source.post("https://ems2.saijaan.my.id/auth/login_process.php", data={
        "full_name": name, "pin": pin, "login_unit": "roxwood", "force_login": "1" if force else "0"},
        allow_redirects=False, timeout=30).raise_for_status()
    response = source.get("https://ems2.saijaan.my.id/dashboard/candidates_export.php", timeout=120)
    response.raise_for_status()
    source_content = response.content
    source_rows = workbook(source_content)
    target = requests.Session()
    base = "https://roxwoodhospitalime.my.id"
    target.get(base + "/login", timeout=30).raise_for_status()
    target.post(base + "/login", json={"full_name": name, "pin": pin, "confirm_device": force}, headers={
        "X-XSRF-TOKEN": unquote(target.cookies.get("XSRF-TOKEN", "")),
        "X-Requested-With": "XMLHttpRequest", "Accept": "application/json"}, timeout=30).raise_for_status()
    response = target.get(base + "/dashboard/candidates/export", params={
        "range": "custom", "from": "2020-01-01", "to": "2030-12-31"}, timeout=120)
    response.raise_for_status()
    target_content = response.content
    target_rows = workbook(target_content)
    a, b = indexed(source_rows), indexed(target_rows)
    differences = Counter()
    for key in a.keys() & b.keys():
        for column in "BCDEFGHIJKLM":
            if a[key].get(column, "") != b[key].get(column, ""):
                differences[column] += 1
    print(json.dumps({"source": len(a), "target": len(b), "missing": len(a.keys() - b.keys()),
        "extra": len(b.keys() - a.keys()), "field_differences": dict(differences),
        "header_differences": {c: [source_rows[4].get(c), target_rows[4].get(c)] for c in "ABCDEFGHIJKLM"
                               if source_rows[4].get(c) != target_rows[4].get(c)},
        "source_layout": layout(source_content), "target_layout": layout(target_content)}))


if __name__ == "__main__":
    main()

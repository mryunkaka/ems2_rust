#!/usr/bin/env python3
"""Capture authorized EMS2 medical records for unit-scoped migration review."""
import argparse
import concurrent.futures
import html
import json
import os
import time
from html.parser import HTMLParser
from urllib.parse import parse_qs, urlsplit

import requests

BASE = "https://ems2.saijaan.my.id"
VOID = {"area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta",
        "param", "source", "track", "wbr", "path"}


class Node:
    def __init__(self, tag="", attrs=None):
        self.tag = tag
        self.attrs = dict(attrs or [])
        self.children = []

    def has(self, name):
        return name in self.attrs.get("class", "").split()

    def find(self, name):
        if self.has(name):
            yield self
        for child in self.children:
            if isinstance(child, Node):
                yield from child.find(name)

    def text(self):
        if self.tag == "br":
            return "\n"
        return "".join(c.text() if isinstance(c, Node) else c for c in self.children)


class Tree(HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.root = Node()
        self.stack = [self.root]

    def handle_starttag(self, tag, attrs):
        node = Node(tag, attrs)
        self.stack[-1].children.append(node)
        if tag not in VOID:
            self.stack.append(node)

    def handle_startendtag(self, tag, attrs):
        self.handle_starttag(tag, attrs)
        if tag not in VOID:
            self.handle_endtag(tag)

    def handle_endtag(self, tag):
        for i in range(len(self.stack) - 1, 0, -1):
            if self.stack[i].tag == tag:
                del self.stack[i:]
                break

    def handle_data(self, data):
        self.stack[-1].children.append(data)


def parse(text):
    tree = Tree()
    tree.feed(text)
    return tree.root


def compact(node):
    return " ".join(node.text().split())


def direct(node, tag):
    return [c for c in node.children if isinstance(c, Node) and c.tag == tag]


def document_url(url):
    parsed = urlsplit(url)
    return ((not parsed.netloc and parsed.path == "/ajax/secure_file.php")
            or (parsed.netloc == "medicalcenterime.my.id" and parsed.scheme == "https"
                and parsed.path.startswith("/uploads/")))


def report_html(node):
    allowed = {"h1", "h2", "h3", "p", "div", "span", "ul", "ol", "li", "strong", "b",
               "em", "i", "u", "s", "strike", "br"}
    if node.tag in ("script", "style"):
        return ""
    content = "".join(report_html(c) if isinstance(c, Node) else html.escape(c)
                      for c in node.children)
    if node.tag not in allowed:
        return content
    if node.tag == "br":
        return "<br>"
    return f"<{node.tag}>{content}</{node.tag}>"


def labeled(root, container, label_class, value_class=None):
    result = []
    for item in root.find(container):
        labels = list(item.find(label_class))
        if not labels:
            continue
        values = list(item.find(value_class)) if value_class else direct(item, "strong")
        if values:
            result.append([compact(labels[0]), values[0].text().strip()])
    return result


def list_records(root):
    tables = []

    def walk(node):
        if node.tag == "table":
            tables.append(node)
        for c in node.children:
            if isinstance(c, Node):
                walk(c)
    walk(root)
    for table in tables:
        records = []
        for row in table_rows(table):
            cells = direct(row, "td")
            if len(cells) != 11:
                continue
            links = []

            def links_in(node):
                if node.tag == "a":
                    links.append(node.attrs.get("href", ""))
                for c in node.children:
                    if isinstance(c, Node):
                        links_in(c)
            links_in(row)
            link = next((l for l in links if urlsplit(l).path == "rekam_medis_view.php"), None)
            if not link:
                continue
            source_id = parse_qs(urlsplit(link).query).get("id", [""])[0]
            if not source_id.isdigit():
                raise ValueError("ID sumber tidak valid")
            records.append({"source_id": int(source_id), "cells": [compact(c) for c in cells]})
        if records:
            return records
    raise ValueError("Tabel rekam medis tidak ditemukan")


def table_rows(node):
    if node.tag == "tr":
        yield node
    else:
        for c in node.children:
            if isinstance(c, Node):
                yield from table_rows(c)


def detail_record(root, record):
    meta = labeled(root, "medical-meta-pill", "medical-meta-pill__label")
    info = labeled(root, "medical-info-item", "medical-info-item__label")
    blocks = labeled(root, "medical-detail-block", "medical-side-card__label", "medical-detail-value")
    sides = []
    team = []
    for card in root.find("medical-side-card"):
        labels = list(card.find("medical-side-card__label"))
        if labels:
            label = compact(labels[0])
            sides.append([label, card.text().strip()])
            if label in ("Dokter DPJP", "Asisten Operasi", "Diinput Oleh"):
                entries = list(card.find("medical-assistant-item")) if label == "Asisten Operasi" else [card]
                for entry in entries:
                    names = direct(entry, "strong")
                    identifiers = list(entry.find("meta-text-xs"))
                    if names:
                        citizen = compact(identifiers[0]).removeprefix("Citizen ID:").strip() if identifiers else ""
                        team.append({"role": label, "name": compact(names[0]), "citizen_id": citizen})
    code = record["cells"][1].split()[0]
    fields = dict(info)
    if not info:
        raise ValueError("Bagian detail tidak ditemukan")
    if not any(code in compact(title) for title in root.find("page-title")):
        raise ValueError("Kode rekam medis tidak cocok")
    documents = []
    document_groups = []
    for card in root.find("medical-document-card"):
        labels = list(card.find("medical-side-card__label"))
        if labels:
            label = compact(labels[0])
            documents.append(label)
            def card_links(node):
                if node.tag == "a" and node.attrs.get("href"):
                    yield node.attrs["href"]
                for child in node.children:
                    if isinstance(child, Node):
                        yield from card_links(child)
            urls = [url for url in card_links(card) if document_url(url)]
            document_groups.append({"label": label, "urls": list(dict.fromkeys(urls))})
    document_urls = []
    for section in root.find("medical-view-side"):
        def collect(node):
            if node.tag == "a" and node.attrs.get("href"):
                href = node.attrs["href"]
                if "/uploads/" in href or "/storage/" in href:
                    document_urls.append(href)
            for child in node.children:
                if isinstance(child, Node):
                    collect(child)
        collect(section)
    reports = list(root.find("medical-richtext"))
    identity_match = " ".join(fields.get("Nama Pasien", "").split()) == record["cells"][2]
    return {**record, "meta": meta, "info": info, "blocks": blocks, "sides": sides, "team": team,
            "documents": documents, "document_groups": document_groups,
            "document_urls": list(dict.fromkeys(document_urls)),
            "report_html": report_html(reports[0]) if reports else "",
            "identity_match": identity_match}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--unit", choices=["roxwood", "alta"], required=True)
    parser.add_argument("--output", required=True)
    parser.add_argument("--ids-file", help="JSON array of source IDs to capture")
    args = parser.parse_args()
    name, pin = os.environ["EMS2_SOURCE_NAME"], os.environ["EMS2_SOURCE_PIN"]
    session = requests.Session()
    session.get(BASE + "/auth/login.php", timeout=30).raise_for_status()
    session.post(BASE + "/auth/login_process.php", data={
        "full_name": name, "pin": pin, "login_unit": args.unit, "force_login": "1"
    }, allow_redirects=False, timeout=30).raise_for_status()
    response = session.get(BASE + "/dashboard/rekam_medis_list.php",
                           params={"search": "%", "unit": args.unit}, timeout=60)
    response.raise_for_status()
    records = list_records(parse(response.text))
    if args.ids_file:
        with open(args.ids_file) as source:
            requested = set(json.load(source))
        records = [record for record in records if record["source_id"] in requested]
        if {record["source_id"] for record in records} != requested:
            raise ValueError("Sebagian ID tidak ditemukan pada daftar sumber")
    if len({r["source_id"] for r in records}) != len(records):
        raise ValueError("ID sumber duplikat")
    cookies = session.cookies.copy()

    def fetch(record):
        with requests.Session() as worker:
            worker.cookies.update(cookies)
            for attempt in range(4):
                response = worker.get(BASE + "/dashboard/rekam_medis_view.php",
                                      params={"id": record["source_id"]}, timeout=45)
                if response.status_code in (429, 502, 503, 504):
                    time.sleep(2 ** attempt)
                    continue
                response.raise_for_status()
                time.sleep(0.15)
                return detail_record(parse(response.text), record)
            raise RuntimeError("Sumber tidak tersedia setelah percobaan ulang")

    def capture(record):
        try:
            return fetch(record), None
        except (ValueError, requests.RequestException, RuntimeError) as error:
            return None, {"source_id": record["source_id"], "error": str(error)}

    with concurrent.futures.ThreadPoolExecutor(max_workers=3) as pool:
        captured = list(pool.map(capture, records))
    result = [record for record, _ in captured if record is not None]
    errors = [error for _, error in captured if error is not None]
    failed_ids = {error["source_id"] for error in errors}
    list_only = [record for record in records if record["source_id"] in failed_ids]
    fd = os.open(args.output, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    os.fchmod(fd, 0o600)
    with os.fdopen(fd, "w") as output:
        json.dump({"unit": args.unit, "records": result, "list_only": list_only, "errors": errors},
                  output, ensure_ascii=False)
    print("Snapshot tersimpan", len(result), "gagal", len(errors))


if __name__ == "__main__":
    main()

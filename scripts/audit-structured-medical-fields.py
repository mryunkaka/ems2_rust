#!/usr/bin/env python3
"""Compare structured source fields with legacy report labels without printing patient data."""
import argparse
import collections
import json
import subprocess
from html.parser import HTMLParser


def normalize(value):
    return " ".join((value or "").split())


def fields(report, labels):
    aliases = {label: label for label in labels}
    aliases["Suhu"] = "Suhu Body"
    aliases["Aldrete Score"] = "SCORE PEMULIHAN PASCA ANESTESI (ALDRETE SCORE)"

    class LabeledFields(HTMLParser):
        def __init__(self):
            super().__init__(convert_charrefs=True)
            self.strong = False
            self.label_text = []
            self.active = None
            self.value = []
            self.result = collections.defaultdict(list)

        def finish(self):
            if self.active is not None:
                self.result[self.active].append(normalize("".join(self.value)))
            self.active = None
            self.value = []

        def handle_starttag(self, tag, attrs):
            if tag == "strong":
                self.finish()
                self.strong = True
                self.label_text = []
            elif tag == "br" and self.active:
                self.value.append("\n")

        def handle_endtag(self, tag):
            if tag == "strong":
                self.strong = False
                label = "".join(self.label_text).strip().removesuffix(":").strip()
                self.active = aliases.get(label)
            elif tag in ("p", "h1", "h2", "h3", "li", "div"):
                self.finish()

        def handle_data(self, data):
            if self.strong:
                self.label_text.append(data)
            elif self.active:
                self.value.append(data)

    parser = LabeledFields()
    parser.feed(report or "")
    parser.finish()
    return parser.result


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--input", required=True)
    parser.add_argument("--docker-container", required=True)
    args = parser.parse_args()
    with open(args.input) as f:
        source = json.load(f)
    unit = source["unit"]
    if unit not in ("roxwood", "alta"):
        raise ValueError("Unit tidak valid")
    sql = f"""SELECT coalesce(json_agg(x),'[]') FROM
      (SELECT r.record_code,r.patient_name,r.patient_citizen_id,r.patient_blood_type,r.medical_result_html
       FROM medical_records r LEFT JOIN user_rh d ON d.id=r.doctor_id
       LEFT JOIN user_rh c ON c.id=r.created_by
       WHERE coalesce(r.visibility_scope,'standard')='standard'
       AND lower(coalesce(d.unit_code,c.unit_code,'roxwood'))='{unit}') x;"""
    rows = json.loads(subprocess.check_output(
        ["docker", "exec", "-i", args.docker_container, "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -At'], input=sql.encode()))
    by_code = collections.defaultdict(list)
    for row in rows:
        by_code[row["record_code"]].append(row)
    counts = collections.Counter()
    differences = collections.defaultdict(collections.Counter)
    for record in source["records"]:
        if record.get("report_html") or not record.get("identity_match"):
            continue
        cells = record["cells"]
        candidates = by_code[cells[1].split()[0]]
        if len(candidates) != 1 or candidates[0]["patient_name"] != cells[2] or candidates[0]["patient_citizen_id"] != cells[4]:
            counts["identity_unmatched"] += 1
            continue
        row = candidates[0]
        report = row["medical_result_html"] or ""
        if "REKAM MEDIS MEDICAL CENTER" not in report:
            continue
        counts["legacy_records"] += 1
        sections = [(k, v) for k, v in record["info"][7:] + record["blocks"] if v.strip()]
        parsed = fields(report, [k for k, _ in sections])
        for label, value in sections:
            if label == "Golongan Darah":
                candidates = [normalize(row["patient_blood_type"])]
            else:
                candidates = parsed.get(label, [])
            if not candidates:
                result = "label_missing"
            elif normalize(value) in candidates:
                result = "match"
            else:
                result = "value_difference"
            counts[result] += 1
            if result != "match":
                differences[label][result] += 1
    print(json.dumps({"counts": counts, "differences": differences}, indent=2))


if __name__ == "__main__":
    main()

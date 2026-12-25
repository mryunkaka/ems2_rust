#!/usr/bin/env python3
"""Compare source snapshots and local records without printing patient information."""
import argparse
import collections
import json
import re
import subprocess
from html.parser import HTMLParser


class ReportText(HTMLParser):
    def __init__(self):
        super().__init__()
        self.parts = []
        self.hidden = 0

    def handle_starttag(self, tag, attrs):
        if tag in ("script", "style"):
            self.hidden += 1
        self.parts.append(" ")

    def handle_endtag(self, tag):
        if tag in ("script", "style"):
            self.hidden = max(0, self.hidden - 1)
        self.parts.append(" ")

    def handle_data(self, data):
        if not self.hidden:
            self.parts.append(data)


def text(value):
    parser = ReportText()
    parser.feed(value or "")
    return re.sub(r"\s+", " ", "".join(parser.parts)).strip().casefold()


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
    command = ["docker", "exec", "-i", args.docker_container, "sh", "-c",
               'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -At']
    sql = f"""SELECT coalesce(json_agg(x),'[]') FROM
      (SELECT r.record_code,r.patient_name,r.patient_citizen_id,r.patient_dob,r.patient_gender,
              r.medical_result_html,r.operasi_type FROM medical_records r
       LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by
       WHERE coalesce(r.visibility_scope,'standard')='standard'
       AND lower(coalesce(d.unit_code,c.unit_code,'roxwood'))='{unit}') x;"""
    rows = json.loads(subprocess.check_output(command, input=sql.encode()))
    by_code = collections.defaultdict(list)
    for row in rows:
        by_code[row["record_code"]].append(row)
    counts = collections.Counter()
    missing_sections = collections.Counter()
    for record in source["records"]:
        cells = record["cells"]
        candidates = by_code[cells[1].split()[0]]
        if len(candidates) != 1:
            counts["missing_or_duplicate_code"] += 1
            continue
        local = candidates[0]
        if local["patient_name"] != cells[2] or local["patient_citizen_id"] != cells[4]:
            counts["identity_difference"] += 1
            continue
        counts["identity_match"] += 1
        if not record.get("identity_match"):
            counts["source_detail_unverified"] += 1
            continue
        report = record.get("report_html") or ""
        if report:
            key = "html_report"
        else:
            sections = record["info"][7:] + record["blocks"]
            report = " ".join(label + " " + value for label, value in sections if value.strip())
            key = "structured_report"
        if not text(report):
            counts["source_report_empty"] += 1
        elif text(report) == text(local["medical_result_html"]):
            counts[key + "_match"] += 1
        else:
            counts[key + "_difference"] += 1
            if key == "structured_report":
                local_text = text(local["medical_result_html"])
                missing = [label for label, value in sections
                           if (text(label) not in local_text or
                               (len(text(value)) >= 5 and text(value) not in local_text))]
                counts["structured_difference_with_missing_fields" if missing else "structured_difference_values_present"] += 1
                missing_sections.update(missing)
    print(json.dumps({"counts": dict(sorted(counts.items())),
                      "missing_section_labels": dict(missing_sections.most_common())}, indent=2))


if __name__ == "__main__":
    main()

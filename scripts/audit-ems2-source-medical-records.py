#!/usr/bin/env python3
"""Compare live EMS2 source data with PostgreSQL snapshots without printing patient data."""

import json
import os
import pathlib
import runpy
import subprocess
from collections import Counter

REMOTE_FIELDS = [
    "remote_anamnesis",
    "remote_diagnosis",
    "remote_past_medical_history",
    "remote_family_history",
    "remote_allergy_history",
    "remote_medication_history",
    "remote_general_condition",
    "remote_gcs",
    "remote_blood_pressure",
    "remote_pulse",
    "remote_respiratory_rate",
    "remote_temperature",
    "remote_oxygen_saturation",
    "patient_blood_type",
    "remote_operation_name",
    "remote_operation_start_at",
    "remote_operation_end_at",
    "remote_operation_steps",
    "remote_operation_result",
    "remote_anesthesia_type",
    "remote_anesthesia_officer",
    "remote_preop_medications",
    "remote_postop_medications",
    "remote_aldrete",
    "remote_laboratory_result",
    "remote_radiology_result",
    "remote_postop_advice",
]


def main():
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        raise SystemExit("EMS2_SOURCE_ROOT required")
    directory = pathlib.Path(__file__).resolve().parent
    text = runpy.run_path(str(directory / "audit-ems2-medical-records.py"))["text"]
    source = json.loads(
        subprocess.check_output(
            ["php", str(directory / "audit-ems2-source-medical-records.php")], text=True
        )
    )
    sql = """SELECT coalesce(json_agg(x),'[]') FROM (
        SELECT source_id, record_code, data FROM medical_record_source_snapshots
        WHERE unit_code='roxwood'
    ) x;"""
    snapshots = json.loads(
        subprocess.run(
            [
                "docker",
                "exec",
                "-i",
                "ems2-rust-postgres",
                "sh",
                "-c",
                'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq',
            ],
            input=sql,
            text=True,
            capture_output=True,
            check=True,
        ).stdout
    )
    by_id = {row["source_id"]: row for row in snapshots}
    counts, missing_fields = Counter(), Counter()
    for row in source:
        snapshot = by_id.pop(row["id"], None)
        if not snapshot:
            counts["missing_snapshot"] += 1
            continue
        data = snapshot["data"]
        cells = data["cells"]
        if snapshot["record_code"] != row["cells"][1]:
            counts["code_difference"] += 1
        for i, expected in enumerate(row["cells"]):
            actual = snapshot["record_code"] if i == 1 else cells[i]
            if " ".join(str(actual or "").split()) != " ".join(
                str(expected or "").split()
            ):
                counts[f"column_{i}_difference"] += 1
        if data.get("detail_error"):
            counts["detail_error"] += 1
        if row["provider"] != "medical_center":
            match = text(row["fields"].get("medical_result_html")) == text(
                data.get("report_html")
            )
            counts[
                "standard_report_match" if match else "standard_report_difference"
            ] += 1
        else:
            counts["medical_center_records"] += 1
            combined = text(
                (data.get("report_html") or "")
                + " "
                + " ".join(
                    str(value)
                    for key in ("info", "blocks")
                    for _, value in data.get(key, [])
                )
            )
            for field in REMOTE_FIELDS:
                value = text(str(row["fields"].get(field) or ""))
                if len(value) >= 5 and value not in combined:
                    missing_fields[field] += 1
    counts["extra_snapshots"] = len(by_id)
    print("Source records:", len(source))
    print("Results:", dict(counts))
    print("Medical Center values absent by field:", dict(missing_fields))
    if missing_fields or any(
        value
        for key, value in counts.items()
        if key.endswith("difference")
        or key in ("missing_snapshot", "detail_error", "extra_snapshots")
    ):
        raise SystemExit(1)


if __name__ == "__main__":
    main()

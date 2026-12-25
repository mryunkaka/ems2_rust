#!/usr/bin/env python3
"""Mirror source pharmacy reviews without overwriting reviews entered in Rust."""
import argparse
import datetime
import json
import os
import pathlib
import subprocess

ROOT = pathlib.Path(__file__).resolve().parents[1]
FIELDS = ("source_id", "unit_code", "review_date", "source_medic_id", "anomaly_score_snapshot",
          "suspicious_tx_count", "same_second_batch_count", "estimated_loss_amount", "status",
          "question_prompt", "medic_statement", "reviewer_notes", "source_reviewed_by",
          "reviewed_at", "created_at", "updated_at")


def postgres(sql):
    return subprocess.run([
        "docker", "exec", "-i", "ems2-rust-postgres", "sh", "-c",
        'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'
    ], input=sql, text=True, capture_output=True, check=True).stdout


def normalize(row):
    def timestamp(value):
        return datetime.datetime.fromisoformat(value).isoformat() if value else None

    return dict(zip(FIELDS, (
        int(row["id"]), row["unit_code"], row["review_date"], int(row["medic_user_id"]),
        int(row["anomaly_score_snapshot"]), int(row["suspicious_tx_count"]),
        int(row["same_second_batch_count"]), int(row["estimated_loss_amount"]), row["status"],
        row["question_prompt"], row["medic_statement"], row["reviewer_notes"],
        int(row["reviewed_by"]) if row["reviewed_by"] else None, timestamp(row["reviewed_at"]),
        timestamp(row["created_at"]), timestamp(row["updated_at"]))))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    incoming = [normalize(row) for row in json.loads(subprocess.check_output(
        ["php", str(ROOT / "scripts/export-ems2-pharmacy-reviews.php")], text=True))]
    if any(r["unit_code"] not in ("roxwood", "alta") or r["source_medic_id"] <= 0 for r in incoming):
        raise ValueError("Invalid source identity")
    keys = {(r["unit_code"], r["review_date"], r["source_medic_id"]) for r in incoming}
    if len(keys) != len(incoming) or len({r["source_id"] for r in incoming}) != len(incoming):
        raise ValueError("Duplicate source review")
    previous = json.loads(postgres("SELECT coalesce(json_agg(x),'[]') FROM "
        "(SELECT * FROM ems2_pharmacy_review_snapshots ORDER BY source_id) x;"))
    if previous and not incoming:
        raise ValueError("Empty source would remove existing review snapshots")
    changed = sorted(incoming, key=lambda r: r["source_id"]) != previous
    print(f"Pharmacy review snapshots source={len(incoming)} stored={len(previous)} changed={changed}")
    if not args.apply or not changed:
        return
    directory = pathlib.Path.home() / ".local/share/ems2-rust-backups"
    directory.mkdir(parents=True, exist_ok=True, mode=0o700)
    path = directory / ("pharmacy-reviews-" + datetime.datetime.now(datetime.UTC).strftime("%Y%m%dT%H%M%S%f") + ".json")
    with os.fdopen(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w") as file:
        json.dump(previous, file)
    payload = json.dumps(incoming).replace("'", "''")
    columns = ",".join(FIELDS)
    postgres(f"""SET standard_conforming_strings=on; BEGIN;
        SELECT pg_advisory_xact_lock(1804202634);
        CREATE TEMP TABLE incoming_reviews (LIKE ems2_pharmacy_review_snapshots INCLUDING DEFAULTS) ON COMMIT DROP;
        INSERT INTO incoming_reviews SELECT * FROM jsonb_populate_recordset(
          NULL::ems2_pharmacy_review_snapshots, '{payload}'::jsonb);
        DELETE FROM ems2_pharmacy_review_snapshots;
        INSERT INTO ems2_pharmacy_review_snapshots ({columns}) SELECT {columns} FROM incoming_reviews;
        COMMIT;""")


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Compare the PHP and Rust billing audit aggregates using read-only databases."""
import argparse
import datetime
import json
import pathlib
import re
import subprocess
from collections import Counter

ROOT = pathlib.Path(__file__).resolve().parents[1]


def source_rows(start, end, unit):
    return json.loads(subprocess.check_output([
        "php", str(ROOT / "scripts/audit-ems2-pharmacy-billing-source.php"), start, end, unit
    ], text=True))


def target_rows(start, end, unit):
    handler = (ROOT / "src/http/handlers/pharmacy_audits.rs").read_text()
    ranking = handler.split("async fn rankings(", 1)[1].split("pub async fn store(", 1)[0]
    query = re.search(r'db::query!\(r#"(.*?)"#', ranking, re.S).group(1)
    query = query.replace("SELECT t.day::text", "SELECT t.source_medic_id, t.day::text", 1)
    for key, value in {"source": "true", "unit": f"'{unit}'",
                       "from": f"'{start}'", "to": f"'{end}'"}.items():
        query = query.replace("{" + key + "}", value)
    if re.search(r"\{[a-z_]+\}", query):
        raise ValueError("Unbound query parameter")
    sql = "BEGIN READ ONLY; SELECT coalesce(json_agg(x),'[]') FROM (" + query + ") x; ROLLBACK;"
    result = subprocess.run([
        "docker", "exec", "-i", "ems2-rust-postgres", "sh", "-c",
        'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'
    ], input=sql, text=True, capture_output=True, check=True)
    return json.loads(result.stdout)


def source_key(row):
    under_ten, under_sixty, same, batches, batch_rows, maximum = (
        int(row[key] or 0) for key in (
            "diff_consumer_lt10", "diff_consumer_10_59", "same_package_1_5m",
            "batch_event_count", "batch_row_count", "max_rows_same_second"))
    score = under_ten * 12 + under_sixty * 5 + same * 3 + batches * 18 + maximum * 2
    if score <= 0:
        return None
    level = 3 if under_ten >= 3 or batches or maximum >= 10 or score >= 80 else 2 if under_ten or score >= 35 else 1
    return (row["audit_date"], int(row["medic_user_id"]), int(row["tx_count"]),
            int(row["farmasi_amount"]), under_ten, under_sixty, same, batches,
            batch_rows, maximum, score, level)


def target_key(row):
    return (row["day"], row["source_medic_id"], row["transactions"], row["revenue"],
            row["under_ten"], row["under_sixty"], row["same_package"], row["batches"],
            row["batch_rows"], row["max_batch"], row["score"], row["level"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--from", dest="start", required=True, type=datetime.date.fromisoformat)
    parser.add_argument("--to", dest="end", required=True, type=datetime.date.fromisoformat)
    parser.add_argument("--unit", choices=["roxwood", "alta"], default="roxwood")
    args = parser.parse_args()
    if args.start > args.end:
        parser.error("Invalid date range")
    start, end = str(args.start), str(args.end)
    source = Counter(key for row in source_rows(start, end, args.unit) if (key := source_key(row)))
    rows = target_rows(start, end, args.unit)
    target = Counter(target_key(row) for row in rows if row["source_medic_id"] is not None)
    print(json.dumps({"source": sum(source.values()), "target_linked": sum(target.values()),
                      "matching": sum((source & target).values()),
                      "source_only": sum((source - target).values()),
                      "target_only": sum((target - source).values()),
                      "target_local_only": sum(row["source_medic_id"] is None for row in rows)}))
    if source != target:
        for label, difference in (("source_only", source - target), ("target_only", target - source)):
            print(label, "sample aggregate keys", list(difference)[:5])


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Compare EMS2 regulation and package data with PostgreSQL, using read-only queries."""
import argparse
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parent
TABLES = {
    "medical_regulations": (
        "id,category,code,name,location,price_type,price_min,price_max,cash_amount,"
        "cash_max_amount,billing_amount,billing_max_amount,payment_type,duration_minutes,"
        "notes,is_active,to_char(created_at AT TIME ZONE 'Asia/Jakarta','YYYY-MM-DD HH24:MI:SS') AS created_at"
    ),
    "packages": "id,name,bandage_qty,ifaks_qty,painkiller_qty,price,unit_code",
}


def normalize(value):
    return None if value is None else str(value)


def compare(source, target):
    left = {int(row["id"]): row for row in source}
    right = {int(row["id"]): row for row in target}
    if len(left) != len(source) or len(right) != len(target):
        raise ValueError("Duplicate primary key")
    differences = {}
    for key in left.keys() & right.keys():
        fields = sorted(field for field, value in left[key].items()
                        if field not in right[key] or normalize(value) != normalize(right[key][field]))
        if fields:
            differences[key] = fields
    return {
        "source": len(left), "target": len(right),
        "missing": len(left.keys() - right.keys()), "extra": len(right.keys() - left.keys()),
        "field_differences": differences,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    args = parser.parse_args()
    source = json.loads(subprocess.check_output(["php", str(ROOT / "audit-ems2-regulation-data.php")]))
    failed = False
    for table, columns in TABLES.items():
        query = f"BEGIN READ ONLY; SELECT coalesce(json_agg(t),'[]'::json) FROM (SELECT {columns} FROM {table} ORDER BY id) t; ROLLBACK;"
        output = subprocess.check_output([
            "docker", "exec", "-i", args.container, "sh", "-c",
            'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq',
        ], input=query, text=True)
        result = compare(source[table], json.loads(output))
        print(json.dumps({"table": table, **result}, ensure_ascii=False))
        failed |= bool(result["missing"] or result["extra"] or result["field_differences"])
    return int(failed)


if __name__ == "__main__":
    raise SystemExit(main())

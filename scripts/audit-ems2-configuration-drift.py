#!/usr/bin/env python3
"""Compare EMS2 configuration with PostgreSQL without changing either database."""
import argparse
from collections import Counter
from datetime import datetime
from decimal import Decimal, InvalidOperation
from importlib.machinery import SourceFileLoader
import importlib.util
import json
import os
from pathlib import Path
import subprocess
from zoneinfo import ZoneInfo

ROOT = Path(__file__).resolve().parents[1]
TABLES = (
    "packages", "position_promotion_requirements", "medical_regulations",
    "restaurant_settings", "sertifikat_heli_settings", "recruitment_portal_settings",
    "farmasi_online_settings",
)
POSTGRES = SourceFileLoader("pharmacy_audit", str(ROOT / "scripts/sync-ems2-pharmacy-audit.py")).load_module().postgres
JAKARTA = ZoneInfo("Asia/Jakarta")


def normalize(value, column_type):
    if value is None:
        return None
    if column_type in ("numeric", "integer", "bigint", "smallint", "real", "double precision"):
        try:
            return Decimal(str(value))
        except InvalidOperation:
            return value
    if column_type.startswith("timestamp"):
        try:
            date = datetime.fromisoformat(str(value).replace("Z", "+00:00"))
            if column_type == "timestamp with time zone":
                date = date.replace(tzinfo=JAKARTA) if date.tzinfo is None else date
            return date
        except ValueError:
            return value
    return value


def compare(source, local, types):
    left = {str(row["id"]): row for row in source}
    right = {str(row["id"]): row for row in local}
    fields = Counter()
    newer = Counter()
    for key in left.keys() & right.keys():
        a, b = left[key], right[key]
        changed = [field for field, value in a.items()
                   if field not in ("id", "created_at", "updated_at")
                   and field in types and normalize(value, types[field]) != normalize(b.get(field), types[field])]
        fields.update(changed)
        if changed:
            kind = types.get("updated_at", "timestamp without time zone")
            source_time, local_time = normalize(a.get("updated_at"), kind), normalize(b.get("updated_at"), kind)
            if isinstance(source_time, datetime) and isinstance(local_time, datetime):
                newer["source" if source_time > local_time else "local" if local_time > source_time else "equal"] += 1
            else:
                newer["unknown"] += 1
    return {"source": len(left), "local": len(right), "source_only": len(left.keys() - right.keys()),
            "local_only": len(right.keys() - left.keys()), "different_fields": dict(fields),
            "changed_rows_by_latest_timestamp": dict(newer)}


def compare_linked(source, local, links, types):
    local_by_id = {int(row["id"]): row for row in local}
    source_by_id = {int(row["id"]): row for row in source}
    pairs = [(int(link["source_id"]), int(link["local_id"])) for link in links]
    linked_source = {source_id for source_id, _ in pairs}
    linked_local = {local_id for _, local_id in pairs}
    matched = [(source_by_id[s], local_by_id[l]) for s, l in pairs if s in source_by_id and l in local_by_id]
    left = [dict(a, id=index) for index, (a, _) in enumerate(matched)]
    right = [dict(b, id=index) for index, (_, b) in enumerate(matched)]
    comparison = compare(left, right, types)
    return {
        "source": len(source_by_id), "local": len(local_by_id), "linked_pairs": len(matched),
        "unlinked_source": len(source_by_id.keys() - linked_source),
        "unlinked_local": len(local_by_id.keys() - linked_local),
        "missing_linked_source": len(linked_source - source_by_id.keys()),
        "missing_linked_local": len(linked_local - local_by_id.keys()),
        "different_fields": comparison["different_fields"],
        "changed_rows_by_latest_timestamp": comparison["changed_rows_by_latest_timestamp"],
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    spec = importlib.util.spec_from_file_location("configuration_sync", ROOT / "scripts/sync-ems2-configuration.py")
    sync = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(sync)
    source = json.loads(subprocess.check_output(["php", str(ROOT / "scripts/export-ems2-configuration.php")]))
    users = json.loads(POSTGRES("SELECT coalesce(json_agg(u),'[]') FROM "
        "(SELECT id,full_name,citizen_id,unit_code FROM user_rh) u;"))
    prepared = sync.prepare(source, sync.leave_sync.user_mapping(source["users"], users))
    links = json.loads(POSTGRES("SELECT coalesce(json_agg(l),'[]') FROM "
        "(SELECT kind,source_id,local_id FROM ems2_configuration_sync_links) l;"))
    report = {}
    for table in TABLES:
        local = json.loads(POSTGRES(f"SELECT coalesce(json_agg(x),'[]') FROM {table} x;"))
        types = json.loads(POSTGRES("SELECT coalesce(json_object_agg(column_name,data_type),'{}') "
            f"FROM information_schema.columns WHERE table_schema='public' AND table_name='{table}';"))
        timestamps = {int(row["id"]): row.get("updated_at") for row in source[table]}
        rows = [dict(item["payload"], updated_at=timestamps.get(int(item["id"]))) for item in prepared[table]]
        result = compare_linked(rows, local, [link for link in links if link["kind"] == table], types)
        result["unresolved_users"] = sum(item["unresolved"] for item in prepared[table])
        result["ambiguous_source"] = sum(item["ambiguous"] for item in prepared[table])
        report[table] = result
    print(json.dumps(report, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()

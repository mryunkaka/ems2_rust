#!/usr/bin/env python3
"""Reconcile source changes while preserving conflicting local edits."""
import argparse
import importlib.util
import json
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("sales_sync", ROOT / "scripts/sync-ems2-pharmacy-sales.py")
sync = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sync)

EXCLUDED = "ARRAY['id','consumer_id','tx_hash','audit_origin']"
FIELDS = sync.FIELDS[2:]


def reconcile(container, rows, commit=False, allow_updates=True):
    payload = json.dumps(rows, ensure_ascii=True).replace("'", "''")
    columns = ",".join(FIELDS)
    values = ",".join("v." + field for field in FIELDS)
    writes = f"""
      UPDATE sales s SET ({columns}) =
        (SELECT {values} FROM jsonb_populate_record(s,r.patch) v)
        FROM reconcile r WHERE s.id=r.local_sale_id AND cardinality(r.conflicts)=0 AND r.patch <> '{{}}'::jsonb;
      UPDATE ems2_pharmacy_sale_links l SET
        source_snapshot=CASE WHEN cardinality(r.conflicts)=0 THEN r.source_data ELSE l.source_snapshot END,
        conflict_fields=r.conflicts
        FROM reconcile r WHERE l.source_id=r.source_id AND
          (l.source_snapshot IS DISTINCT FROM r.source_data OR l.conflict_fields IS DISTINCT FROM r.conflicts);
    """ if commit else ""
    sql = f"""SET standard_conforming_strings=on; BEGIN;
      SELECT pg_advisory_xact_lock(1804202621) IS NOT NULL;
      CREATE TEMP TABLE reconcile ON COMMIT DROP AS
        SELECT l.source_id,l.local_sale_id,l.source_snapshot AS previous,
          to_jsonb(s) - {EXCLUDED} AS current_data,
          data.source_data
        FROM jsonb_array_elements('{payload}'::jsonb) item
        JOIN ems2_pharmacy_sale_links l ON l.source_id=(item->>'source_id')::integer
        JOIN sales s ON s.id=l.local_sale_id
        CROSS JOIN LATERAL (SELECT to_jsonb(jsonb_populate_record(NULL::sales, item)) - {EXCLUDED} AS source_data) data
        WHERE l.tx_hash=item->>'tx_hash' AND
          (l.source_snapshot IS DISTINCT FROM data.source_data OR cardinality(l.conflict_fields)>0)
        FOR UPDATE OF l,s;
      ALTER TABLE reconcile ADD COLUMN patch jsonb, ADD COLUMN conflicts text[];
      UPDATE reconcile r SET
        patch=coalesce((SELECT jsonb_object_agg(e.key,e.value) FROM jsonb_each(r.source_data) e
          WHERE r.previous IS NOT NULL AND e.value IS DISTINCT FROM r.previous->e.key
            AND e.value IS DISTINCT FROM r.current_data->e.key), '{{}}'::jsonb),
        conflicts=ARRAY(SELECT e.key FROM jsonb_each(r.source_data) e
          WHERE r.previous IS NOT NULL AND e.value IS DISTINCT FROM r.previous->e.key
            AND r.current_data->e.key IS DISTINCT FROM r.previous->e.key
            AND r.current_data->e.key IS DISTINCT FROM e.value ORDER BY e.key);
      SELECT json_build_object(
        'initialized',count(*) FILTER (WHERE previous IS NULL),
        'updated',count(*) FILTER (WHERE cardinality(conflicts)=0 AND patch <> '{{}}'::jsonb),
        'conflicts',count(*) FILTER (WHERE cardinality(conflicts)>0)) FROM reconcile;
      {" " if allow_updates else """DO $$ BEGIN IF EXISTS (SELECT 1 FROM reconcile WHERE cardinality(conflicts)=0 AND patch <> '{}'::jsonb) THEN RAISE EXCEPTION 'Backup required before updating sales'; END IF; END $$;"""}
      {writes}
      {"COMMIT" if commit else "ROLLBACK"};
    """
    output = sync.postgres(container, sql)
    return json.loads(next(line for line in output.splitlines() if line.startswith("{")))


def backup_sales(container):
    import datetime
    directory = Path.home() / ".local/share/ems2-rust-backups"
    directory.mkdir(parents=True, exist_ok=True, mode=0o700)
    name = "sales-reconcile-" + datetime.datetime.now(datetime.UTC).strftime("%Y%m%dT%H%M%S%f") + ".dump"
    with os.fdopen(os.open(directory / name, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "wb") as out:
        subprocess.run(["docker", "exec", container, "sh", "-c",
            'pg_dump -U "$POSTGRES_USER" -d "$POSTGRES_DB" --table=public.sales --format=custom'],
            stdout=out, check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--apply", action="store_true")
    parser.add_argument("--report", action="store_true", help="List unresolved source IDs and stored conflict fields")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    source = json.loads(subprocess.check_output(["php", str(ROOT / "scripts/export-ems2-pharmacy-sales.php")], text=True))
    if not source["sales"]:
        raise ValueError("Empty source export")
    rows, skipped = sync.build_imports(source, sync.load_target(args.container), set(), {})
    result = reconcile(args.container, rows)
    print(f"Pharmacy reconciliation {result} unresolved={skipped}")
    if args.apply:
        if result["updated"]:
            backup_sales(args.container)
        print(f"Applied {reconcile(args.container, rows, commit=True, allow_updates=bool(result['updated']))}")
    if args.report:
        mapped = {row["source_id"] for row in rows}
        print("Unresolved source IDs:", sorted(int(row["id"]) for row in source["sales"] if int(row["id"]) not in mapped))
        print("Stored conflicts:", sync.postgres(args.container, """
            SELECT coalesce(json_agg(x),'[]') FROM
              (SELECT source_id,local_sale_id,conflict_fields FROM ems2_pharmacy_sale_links
               WHERE cardinality(conflict_fields)>0 ORDER BY source_id) x;
        """).strip())


if __name__ == "__main__":
    main()

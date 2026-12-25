#!/usr/bin/env python3
"""Compare source integer primary IDs with PostgreSQL without reading row contents."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    source = json.loads(subprocess.check_output(
        ["php", str(Path(__file__).with_suffix(".php"))], text=True))
    command = ["docker", "exec", "-i", args.container, "sh", "-c",
               'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -At']

    def query(sql):
        return json.loads(subprocess.check_output(command, input=sql, text=True))

    targets = set(query("""SELECT coalesce(json_agg(t.relname),'[]') FROM pg_index i
        JOIN pg_class t ON t.oid=i.indrelid JOIN pg_namespace n ON n.oid=t.relnamespace
        JOIN pg_attribute a ON a.attrelid=t.oid AND a.attnum=i.indkey[0]
        WHERE n.nspname='public' AND i.indisprimary AND i.indnkeyatts=1 AND a.attname='id'
        AND a.atttypid IN ('smallint'::regtype,'integer'::regtype,'bigint'::regtype);"""))
    tables = sorted(t for t in source if t in targets and re.fullmatch(r"[a-zA-Z0-9_]+", t))
    differences = []
    for start in range(0, len(tables), 12):
        batch = tables[start:start + 12]
        selects = [f"""SELECT '{t}' AS name, coalesce(json_agg(id::text),'[]') AS ids FROM public."{t}" """ for t in batch]
        rows = query("SELECT coalesce(json_object_agg(name,ids),'{}') FROM (" + " UNION ALL ".join(selects) + ") x;")
        for table in batch:
            original, migrated = set(source[table]), set(rows[table])
            missing, extra = original - migrated, migrated - original
            if missing or extra:
                differences.append({"table": table, "source_missing_in_target": len(missing),
                                    "target_only": len(extra), "missing_id_sample": sorted(missing, key=int)[:10]})
    print(json.dumps({"compared_tables": len(tables), "source_without_matching_target_primary_key": sorted(set(source) - targets),
                      "differences": differences, "note": "ID equality does not establish row identity or content equality."}, indent=2))
    return int(any(item["source_missing_in_target"] for item in differences) or bool(set(source) - targets))


if __name__ == "__main__":
    raise SystemExit(main())

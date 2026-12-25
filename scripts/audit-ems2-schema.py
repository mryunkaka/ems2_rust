#!/usr/bin/env python3
"""Compare source and PostgreSQL schema coverage without exposing row contents."""
import argparse
import collections
from decimal import Decimal, InvalidOperation
import json
import os
from pathlib import Path
import re
import subprocess

TYPE_TARGETS = {
    "bigint": {"bigint"}, "char": {"character", "text"}, "varchar": {"character varying", "text"},
    "date": {"date"}, "datetime": {"timestamp without time zone"}, "timestamp": {"timestamp with time zone"},
    "time": {"time without time zone"}, "decimal": {"numeric"}, "enum": {"text", "character varying"},
    "int": {"integer", "bigint"}, "smallint": {"smallint", "integer", "bigint"},
    "tinyint": {"smallint", "integer", "bigint"}, "text": {"text"},
    "mediumtext": {"text"}, "longtext": {"text"},
}
TYPE_EXCEPTIONS = {("ai_test_results", "score_total"): {"numeric"}}
LOGICAL_COUNT_TABLES = {"farmasi_activities": "farmasi_activity_history"}


def count_select(table, logical=False):
    relation = LOGICAL_COUNT_TABLES.get(table, table) if logical else table
    if not re.fullmatch(r"[a-zA-Z0-9_]+", table) or not re.fullmatch(r"[a-zA-Z0-9_]+", relation):
        raise ValueError("Invalid relation")
    return f"""SELECT '{table}' AS name, count(*) AS count FROM public."{relation}" """


def normalize_default(value, source_type, postgres=False):
    if value is None:
        return None
    value = str(value)
    if postgres:
        if value.startswith("NULL::"):
            return None
        literal = re.fullmatch(r"'((?:''|[^'])*)'(?:::[a-z ]+)?", value)
        if literal:
            value = literal[1].replace("''", "'")
    if value.upper() in ("CURRENT_TIMESTAMP", "CURRENT_TIMESTAMP()", "NOW()"):
        return "CURRENT_TIMESTAMP"
    if source_type in {"tinyint", "smallint", "int", "bigint", "decimal", "float", "double"}:
        try:
            return Decimal(value)
        except InvalidOperation:
            pass
    return value


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--counts", action="store_true", help="Compare exact row counts (read-only)")
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    source = json.loads(subprocess.check_output(
        ["php", str(Path(__file__).with_suffix(".php"))] + (["--counts"] if args.counts else []), text=True))
    command = ["docker", "exec", "-i", args.container, "sh", "-c",
               'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -At']
    def query(sql):
        return json.loads(subprocess.check_output(command, input=sql, text=True))
    target = query("""SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT table_name,column_name,data_type,is_nullable,character_maximum_length,column_default,is_identity,
                numeric_precision,numeric_scale
         FROM information_schema.columns
         WHERE table_schema='public') x;""")
    a = {(c["TABLE_NAME"], c["COLUMN_NAME"]): c for c in source["columns"]}
    b = {(c["table_name"], c["column_name"]): c for c in target}
    source_tables = {t for t, _ in a}
    target_tables = {t for t, _ in b}
    missing = sorted(a.keys() - b.keys())
    types = collections.Counter((a[k]["DATA_TYPE"], b[k]["data_type"]) for k in a.keys() & b.keys())
    result = {"source_tables": len(source_tables), "target_tables": len(target_tables),
              "missing_tables": sorted(source_tables - target_tables), "missing_columns": missing,
              "type_pairs": [{"source": s, "target": t, "columns": n} for (s,t), n in sorted(types.items())]}
    result["type_differences"] = [
        {"table": t, "column": c, "source": a[t,c]["DATA_TYPE"], "target": b[t,c]["data_type"]}
        for t,c in sorted(a.keys() & b.keys())
        if b[t,c]["data_type"] not in TYPE_TARGETS.get(a[t,c]["DATA_TYPE"], set())
            | TYPE_EXCEPTIONS.get((t,c), set())]
    result["numeric_precision_differences"] = [
        {"table": t, "column": c}
        for t,c in sorted(a.keys() & b.keys())
        if a[t,c]["DATA_TYPE"] == "decimal" and b[t,c]["data_type"] == "numeric"
        and b[t,c]["numeric_precision"] is not None
        and (int(b[t,c]["numeric_scale"]) < int(a[t,c]["NUMERIC_SCALE"])
             or int(b[t,c]["numeric_precision"]) - int(b[t,c]["numeric_scale"])
                < int(a[t,c]["NUMERIC_PRECISION"]) - int(a[t,c]["NUMERIC_SCALE"]))]
    result["nullability_differences"] = [
        {"table": t, "column": c, "source": a[t,c]["IS_NULLABLE"], "target": b[t,c]["is_nullable"]}
        for t,c in sorted(a.keys() & b.keys()) if a[t,c]["IS_NULLABLE"] != b[t,c]["is_nullable"]]
    result["shorter_target_text_columns"] = [
        {"table": t, "column": c, "source_length": int(a[t,c]["CHARACTER_MAXIMUM_LENGTH"]),
         "target_length": b[t,c]["character_maximum_length"]}
        for t,c in sorted(a.keys() & b.keys())
        if a[t,c]["CHARACTER_MAXIMUM_LENGTH"] is not None and b[t,c]["character_maximum_length"] is not None
        and int(a[t,c]["CHARACTER_MAXIMUM_LENGTH"]) > b[t,c]["character_maximum_length"]]
    result["default_differences"] = [
        {"table": t, "column": c}
        for t,c in sorted(a.keys() & b.keys())
        if "auto_increment" not in a[t,c]["EXTRA"].lower()
        and normalize_default(a[t,c]["COLUMN_DEFAULT"], a[t,c]["DATA_TYPE"]) !=
            normalize_default(b[t,c]["column_default"], a[t,c]["DATA_TYPE"], postgres=True)]
    result["identity_differences"] = [
        {"table": t, "column": c}
        for t,c in sorted(a.keys() & b.keys())
        if ("auto_increment" in a[t,c]["EXTRA"].lower()) != (b[t,c]["is_identity"] == "YES")]
    source_indexes = collections.defaultdict(list)
    for index in source["unique_indexes"]:
        source_indexes[(index["TABLE_NAME"], index["INDEX_NAME"])].append(index)
    target_indexes = query("""SELECT coalesce(json_agg(x),'[]') FROM (
      SELECT t.relname AS table_name,
        ARRAY(SELECT a.attname FROM unnest(i.indkey::smallint[]) WITH ORDINALITY k(n,ord)
          JOIN pg_attribute a ON a.attrelid=i.indrelid AND a.attnum=k.n
          WHERE k.ord <= i.indnkeyatts ORDER BY k.ord) AS columns
      FROM pg_index i JOIN pg_class t ON t.oid=i.indrelid JOIN pg_namespace n ON n.oid=t.relnamespace
      WHERE n.nspname='public' AND i.indisunique AND i.indpred IS NULL AND i.indexprs IS NULL
    ) x;""")
    target_unique = {(i["table_name"], frozenset(i["columns"])) for i in target_indexes}
    result["missing_unique_indexes"] = [
        {"table": t, "index": n, "columns": [p["COLUMN_NAME"] for p in parts]}
        for (t,n), parts in source_indexes.items()
        if (t, frozenset(p["COLUMN_NAME"] for p in parts)) not in target_unique]
    partial = query("""SELECT coalesce(json_agg(x),'[]') FROM (
      SELECT t.relname AS table_name, pg_get_expr(i.indpred,i.indrelid) AS predicate,
        ARRAY(SELECT a.attname FROM unnest(i.indkey::smallint[]) WITH ORDINALITY k(n,ord)
          JOIN pg_attribute a ON a.attrelid=i.indrelid AND a.attnum=k.n
          WHERE k.ord <= i.indnkeyatts ORDER BY k.ord) AS columns
      FROM pg_index i JOIN pg_class t ON t.oid=i.indrelid JOIN pg_namespace n ON n.oid=t.relnamespace
      WHERE n.nspname='public' AND i.indisunique AND i.indisvalid AND i.indpred IS NOT NULL
        AND i.indexprs IS NULL
    ) x;""")
    result["intentional_partial_unique_indexes"] = [
        index for index in result["missing_unique_indexes"]
        if index["table"] == "sertifikat_heli_registrations"
        and set(index["columns"]) == {"user_id", "settings_id"}
        and any(p["table_name"] == index["table"] and set(p["columns"]) == set(index["columns"])
                and p["predicate"] == "(status = 'registered'::text)" for p in partial)]
    unexpected_unique = [index for index in result["missing_unique_indexes"]
                         if index not in result["intentional_partial_unique_indexes"]]
    result["source_prefix_unique_indexes"] = [
        {"table": t, "index": n} for (t,n), parts in source_indexes.items()
        if any(p["SUB_PART"] is not None for p in parts)]
    source_keys = collections.defaultdict(list)
    for key in source["foreign_keys"]:
        source_keys[(key["TABLE_NAME"], key["CONSTRAINT_NAME"])].append(key)
    source_fks = {}
    for (table, _), parts in source_keys.items():
        signature = (table, tuple(p["COLUMN_NAME"] for p in parts),
                     parts[0]["REFERENCED_TABLE_NAME"], tuple(p["REFERENCED_COLUMN_NAME"] for p in parts))
        source_fks[signature] = (parts[0]["UPDATE_RULE"], parts[0]["DELETE_RULE"])
    target_keys = query("""SELECT coalesce(json_agg(x),'[]') FROM (
      SELECT t.relname AS table_name, r.relname AS ref_table,
        ARRAY(SELECT a.attname FROM unnest(c.conkey) WITH ORDINALITY k(n,ord)
          JOIN pg_attribute a ON a.attrelid=c.conrelid AND a.attnum=k.n ORDER BY k.ord) AS columns,
        ARRAY(SELECT a.attname FROM unnest(c.confkey) WITH ORDINALITY k(n,ord)
          JOIN pg_attribute a ON a.attrelid=c.confrelid AND a.attnum=k.n ORDER BY k.ord) AS ref_columns,
        CASE c.confupdtype WHEN 'a' THEN 'NO ACTION' WHEN 'r' THEN 'RESTRICT' WHEN 'c' THEN 'CASCADE'
          WHEN 'n' THEN 'SET NULL' WHEN 'd' THEN 'SET DEFAULT' END AS update_rule,
        CASE c.confdeltype WHEN 'a' THEN 'NO ACTION' WHEN 'r' THEN 'RESTRICT' WHEN 'c' THEN 'CASCADE'
          WHEN 'n' THEN 'SET NULL' WHEN 'd' THEN 'SET DEFAULT' END AS delete_rule
      FROM pg_constraint c JOIN pg_class t ON t.oid=c.conrelid JOIN pg_class r ON r.oid=c.confrelid
      JOIN pg_namespace n ON n.oid=t.relnamespace JOIN pg_namespace rn ON rn.oid=r.relnamespace
      WHERE c.contype='f' AND n.nspname='public' AND rn.nspname='public'
    ) x;""")
    target_fks = {(k["table_name"], tuple(k["columns"]), k["ref_table"], tuple(k["ref_columns"])):
                  (k["update_rule"], k["delete_rule"]) for k in target_keys}
    result["source_foreign_keys"] = len(source_fks)
    result["missing_foreign_keys"] = sorted(source_fks.keys() - target_fks.keys())
    result["foreign_key_rule_differences"] = [
        {"key": key, "source": source_fks[key], "target": target_fks[key]}
        for key in sorted(source_fks.keys() & target_fks.keys()) if source_fks[key] != target_fks[key]]
    if args.counts:
        tables = sorted(t for t in source_tables & target_tables if re.fullmatch(r"[a-zA-Z0-9_]+", t))
        selects = [count_select(t) for t in tables]
        counts = query("SELECT coalesce(json_object_agg(name,count),'{}') FROM (" + " UNION ALL ".join(selects) + ") x;")
        logical_tables = sorted(set(tables) & LOGICAL_COUNT_TABLES.keys())
        logical_counts = query("SELECT coalesce(json_object_agg(name,count),'{}') FROM (" +
                               " UNION ALL ".join(count_select(t, logical=True) for t in logical_tables) + ") x;") if logical_tables else {}
        result["logical_counts"] = [{"table": t, "relation": LOGICAL_COUNT_TABLES[t],
            "source": source["counts"][t], "physical": counts[t], "target": logical_counts[t]} for t in logical_tables]
        effective = counts | logical_counts
        result["count_differences"] = [{"table": t, "source": source["counts"][t], "target": effective[t]}
            for t in tables if source["counts"].get(t) != effective[t]]
    print(json.dumps(result, indent=2))
    return int(bool(missing or result["type_differences"] or result["numeric_precision_differences"]
                    or result["nullability_differences"] or result["shorter_target_text_columns"]
                    or result["default_differences"] or result["identity_differences"] or unexpected_unique
                    or result["missing_foreign_keys"] or result["foreign_key_rule_differences"]))


if __name__ == "__main__":
    raise SystemExit(main())

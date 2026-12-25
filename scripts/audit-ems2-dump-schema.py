#!/usr/bin/env python3
"""Compare the original MariaDB dump's tables, columns and foreign keys with PostgreSQL."""
import argparse
import json
from pathlib import Path
import re
import subprocess

TYPES = {
    "bigint": {"bigint"}, "int": {"integer", "bigint"}, "smallint": {"smallint", "integer", "bigint"},
    "tinyint": {"smallint", "integer", "bigint", "boolean"}, "char": {"character", "text"},
    "varchar": {"character varying", "text"}, "enum": {"text", "character varying"},
    "text": {"text"}, "mediumtext": {"text"}, "longtext": {"text"},
    "date": {"date"}, "datetime": {"timestamp without time zone"}, "timestamp": {"timestamp with time zone"},
    "time": {"time without time zone"}, "decimal": {"numeric"}, "float": {"real", "double precision"},
    "double": {"double precision", "real"}, "json": {"json", "jsonb", "text"},
    "blob": {"bytea"}, "longblob": {"bytea"}, "mediumblob": {"bytea"},
}


def action(value):
    return "RESTRICT" if value in ("NO ACTION", "RESTRICT") else value


def enum_values(definition):
    match = re.search(r"\benum\(((?:'(?:\\.|''|[^'])*'\s*,?\s*)+)\)", definition, re.I)
    if not match:
        return None
    literals = re.findall(r"'((?:\\.|''|[^'])*)'", match[1])
    return {re.sub(r"\\(.)", r"\1", value.replace("''", "'")) for value in literals}


def dump_schema(lines, details=None, indexes=None):
    tables, foreign_keys = {}, set()
    table = None
    alter = None
    for line in lines:
        create = re.match(r"CREATE TABLE `([a-zA-Z0-9_]+)` \(", line)
        if create:
            table = create[1]
            tables[table] = {}
            alter = None
            continue
        if table:
            column = re.match(r"\s+`([a-zA-Z0-9_]+)`\s+([a-zA-Z]+)", line)
            if column:
                tables[table][column[1]] = column[2].lower()
                if details is not None:
                    size = re.match(r"\s*`[a-zA-Z0-9_]+`\s+[a-zA-Z]+\((\d+)(?:,(\d+))?\)", line)
                    details[table, column[1]] = {
                        "nullable": "NOT NULL" not in line.upper(),
                        "size": int(size[1]) if size else None,
                        "scale": int(size[2]) if size and size[2] else None,
                        "default": re.search(r"\bDEFAULT\s+(NULL|'(?:''|\\.|[^'])*'|[^\s,]+)", line, re.I),
                        "enum": enum_values(line) if column[2].lower() == "enum" else None,
                        "auto_update": "ON UPDATE CURRENT_TIMESTAMP" in line.upper(),
                    }
            if indexes is not None:
                read_index(line, table, indexes)
            if line.startswith(")"):
                table = None
            continue
        match = re.match(r"ALTER TABLE `([a-zA-Z0-9_]+)`", line)
        if match:
            alter = match[1]
        if alter:
            if indexes is not None:
                read_index(line, alter, indexes)
            for fk in re.finditer(
                r"FOREIGN KEY\s*\(([^)]+)\)\s*REFERENCES\s*`([a-zA-Z0-9_]+)`\s*\(([^)]+)\)([^,;\n]*)",
                line, re.I,
            ):
                columns = lambda value: tuple(re.findall(r"`([a-zA-Z0-9_]+)`", value))
                rules = []
                for kind in ("DELETE", "UPDATE"):
                    rule = re.search(r"ON\s+" + kind + r"\s+(CASCADE|RESTRICT|NO ACTION|SET NULL|SET DEFAULT)", fk[4], re.I)
                    rules.append(action(rule[1].upper() if rule else "RESTRICT"))
                foreign_keys.add((alter, columns(fk[1]), fk[2], columns(fk[3]), *rules))
            if ";" in line:
                alter = None
    return tables, foreign_keys


def read_index(line, table, indexes):
    match = re.search(r"(?:^\s*|\bADD\s+)(PRIMARY KEY|UNIQUE KEY|KEY)\s*(?:`[a-zA-Z0-9_]+`\s*)?\(([^)]+)\)", line, re.I)
    if match:
        columns = tuple(re.findall(r"`([a-zA-Z0-9_]+)`", match[2]))
        if columns:
            indexes.add((table, columns, match[1].upper() != "KEY"))


def postgres_schema(container):
    sql = """
    SELECT json_build_object(
      'columns', (SELECT coalesce(json_agg(x), '[]') FROM (
        SELECT table_name, column_name, data_type, is_nullable, character_maximum_length,
          numeric_precision, numeric_scale, column_default, is_identity FROM information_schema.columns
        WHERE table_schema='public') x),
      'keys', (SELECT coalesce(json_agg(x), '[]') FROM (
        SELECT c.relname AS child, p.relname AS parent, k.confdeltype::text AS on_delete,
          k.confupdtype::text AS on_update,
          ARRAY(SELECT a.attname FROM unnest(k.conkey) WITH ORDINALITY n(num, pos)
                JOIN pg_attribute a ON a.attrelid=k.conrelid AND a.attnum=n.num ORDER BY n.pos) AS columns,
          ARRAY(SELECT a.attname FROM unnest(k.confkey) WITH ORDINALITY n(num, pos)
                JOIN pg_attribute a ON a.attrelid=k.confrelid AND a.attnum=n.num ORDER BY n.pos) AS parent_columns
        FROM pg_constraint k JOIN pg_class c ON c.oid=k.conrelid
        JOIN pg_namespace ns ON ns.oid=c.relnamespace JOIN pg_class p ON p.oid=k.confrelid
        WHERE k.contype='f' AND ns.nspname='public') x),
      'indexes', (SELECT coalesce(json_agg(x), '[]') FROM (
        SELECT t.relname AS table_name, i.indisunique AS is_unique,
          pg_get_expr(i.indpred, i.indrelid) AS predicate,
          ARRAY(SELECT a.attname FROM unnest(i.indkey::smallint[]) WITH ORDINALITY k(n, pos)
                JOIN pg_attribute a ON a.attrelid=i.indrelid AND a.attnum=k.n
                WHERE k.pos <= i.indnkeyatts ORDER BY k.pos) AS columns
        FROM pg_index i JOIN pg_class t ON t.oid=i.indrelid
        JOIN pg_namespace ns ON ns.oid=t.relnamespace JOIN pg_class ix ON ix.oid=i.indexrelid
        JOIN pg_am am ON am.oid=ix.relam
        WHERE ns.nspname='public' AND i.indisvalid AND i.indexprs IS NULL AND am.amname='btree') x),
      'checks', (SELECT coalesce(json_agg(x), '[]') FROM (
        SELECT c.relname AS table_name, pg_get_expr(k.conbin,k.conrelid) AS expression,
          ARRAY(SELECT a.attname FROM unnest(k.conkey) n(num)
                JOIN pg_attribute a ON a.attrelid=k.conrelid AND a.attnum=n.num) AS columns
        FROM pg_constraint k JOIN pg_class c ON c.oid=k.conrelid
        JOIN pg_namespace ns ON ns.oid=c.relnamespace
        WHERE k.contype='c' AND ns.nspname='public') x),
      'touch_triggers', (SELECT coalesce(json_agg(x), '[]') FROM (
        SELECT c.relname AS table_name, p.prosrc AS function_source
        FROM pg_trigger t JOIN pg_class c ON c.oid=t.tgrelid JOIN pg_proc p ON p.oid=t.tgfoid
        JOIN pg_namespace ns ON ns.oid=c.relnamespace
        WHERE ns.nspname='public' AND NOT t.tgisinternal AND t.tgenabled IN ('O','A')
          AND (t.tgtype & 2) <> 0 AND (t.tgtype & 16) <> 0) x));
    """
    command = ["docker", "exec", "-i", container, "sh", "-c",
               'psql -X -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -At']
    return json.loads(subprocess.check_output(command, input=sql, text=True))


def compare(tables, foreign_keys, target):
    columns = {(row["table_name"], row["column_name"]): row["data_type"] for row in target["columns"]}
    rules = {"a": "RESTRICT", "r": "RESTRICT", "c": "CASCADE", "n": "SET NULL", "d": "SET DEFAULT"}
    keys = {(row["child"], tuple(row["columns"]), row["parent"], tuple(row["parent_columns"]),
             rules[row["on_delete"]], rules[row["on_update"]])
            for row in target["keys"]}
    target_tables = {name for name, _ in columns}
    missing_tables = sorted(set(tables) - target_tables)
    missing_columns = sorted(f"{table}.{column}" for table, fields in tables.items()
                             for column in fields if (table, column) not in columns)
    missing_keys = sorted(foreign_keys - keys)
    type_differences = sorted(
        (f"{table}.{column}", source_type, columns[table, column])
        for table, fields in tables.items() for column, source_type in fields.items()
        if (table, column) in columns and source_type in TYPES
        and columns[table, column] not in TYPES[source_type]
        and (table, column, columns[table, column]) != ("ai_test_results", "score_total", "numeric")
    )
    unknown_types = sorted({source_type for fields in tables.values() for source_type in fields.values()
                            if source_type not in TYPES})
    return {"source_tables": len(tables), "source_columns": sum(map(len, tables.values())),
            "source_foreign_keys": len(foreign_keys), "missing_tables": missing_tables,
            "missing_columns": missing_columns, "missing_foreign_keys": missing_keys,
            "type_differences": type_differences, "unknown_types": unknown_types}


def compare_constraints(tables, details, indexes, target):
    columns = {(r["table_name"], r["column_name"]): r for r in target["columns"]}
    nullable, lengths, numeric, defaults = [], [], [], []
    for (table, column), source in details.items():
        row = columns.get((table, column))
        if row is None:
            continue
        name = f"{table}.{column}"
        if source["nullable"] != (row["is_nullable"] == "YES"):
            nullable.append(name)
        if tables[table][column] in ("varchar", "char") and source["size"] is not None:
            limit = row["character_maximum_length"]
            if limit is not None and limit < source["size"]:
                lengths.append((name, source["size"], limit))
        if tables[table][column] == "decimal" and source["size"] is not None:
            precision, scale = row["numeric_precision"], row["numeric_scale"]
            if precision is not None and scale is not None and (
                scale < (source["scale"] or 0) or precision - scale < source["size"] - (source["scale"] or 0)
            ):
                numeric.append(name)
        default = source["default"]
        if default and row["is_identity"] != "YES":
            expected = normalize_default(default[1])
            actual = normalize_default(row["column_default"], postgres=True)
            if expected != actual:
                defaults.append(name)
    enum_differences, enum_extensions = [], []
    for (table, column), source in details.items():
        if tables[table][column] != "enum":
            continue
        checks = [check["expression"] for check in target["checks"]
                  if check["table_name"] == table and column in check["columns"]
                  and "= ANY (ARRAY[" in check["expression"]]
        values = []
        for check in checks:
            match = re.search(r"\b" + re.escape(column) + r"\s*=\s*ANY \(ARRAY\[(.*?)\]\)", check)
            if match:
                values.append({literal.replace("''", "'") for literal in re.findall(r"'((?:''|[^'])*)'", match[1])})
        expected = source["enum"]
        if expected is None or not any(expected <= actual for actual in values):
            enum_differences.append(f"{table}.{column}")
        elif any(expected < actual for actual in values):
            enum_extensions.append(f"{table}.{column}")
    missing_touch = []
    for (table, column), source in details.items():
        if source.get("auto_update") and not any(
            trigger["table_name"] == table and
            re.search(r'NEW\.("?'+re.escape(column)+r'"?)\s*:=', trigger["function_source"], re.I) and
            "to_jsonb(NEW)" in trigger["function_source"]
            for trigger in target.get("touch_triggers", [])
        ):
            missing_touch.append(f"{table}.{column}")
    missing_indexes = []
    for table, fields, unique in sorted(indexes):
        candidates = [i for i in target["indexes"] if i["table_name"] == table]
        if unique:
            found = any(i["is_unique"] and tuple(i["columns"]) == fields and i["predicate"] is None for i in candidates)
        else:
            found = any(i["predicate"] is None and tuple(i["columns"][:len(fields)]) == fields for i in candidates)
        if not found:
            missing_indexes.append((table, fields, unique))
    return {"nullability_differences": sorted(nullable), "shorter_text_columns": sorted(lengths),
            "numeric_capacity_differences": sorted(numeric), "default_differences": sorted(defaults),
            "missing_indexes": missing_indexes, "enum_differences": sorted(enum_differences),
            "enum_extensions": sorted(enum_extensions), "missing_update_triggers": sorted(missing_touch)}


def normalize_default(value, postgres=False):
    if value is None:
        return None
    if postgres:
        value = re.sub(r"::[a-z ]+(?:\[\])?$", "", value)
    if value.upper() == "NULL":
        return None
    if value.upper() in ("CURRENT_TIMESTAMP", "CURRENT_TIMESTAMP()", "NOW()"):
        return "CURRENT_TIMESTAMP"
    if value.startswith("'") and value.endswith("'"):
        return value[1:-1].replace("''", "'")
    return value


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("dump", type=Path)
    parser.add_argument("--container", default="ems2-rust-postgres")
    args = parser.parse_args()
    details, indexes = {}, set()
    with args.dump.open(encoding="utf-8") as source:
        tables, keys = dump_schema(source, details, indexes)
    if not tables or not keys:
        parser.error("Dump table or foreign key definitions could not be read")
    target = postgres_schema(args.container)
    result = compare(tables, keys, target)
    result.update(compare_constraints(tables, details, indexes, target))
    result["source_indexes"] = len(indexes)
    print(json.dumps(result, indent=2))
    raise SystemExit(bool(result["missing_tables"] or result["missing_columns"] or result["missing_foreign_keys"]
                          or result["type_differences"] or result["unknown_types"]
                          or result["nullability_differences"] or result["shorter_text_columns"]
                          or result["numeric_capacity_differences"] or result["default_differences"]
                          or result["missing_indexes"] or result["enum_differences"]
                          or result["missing_update_triggers"]))


if __name__ == "__main__":
    main()

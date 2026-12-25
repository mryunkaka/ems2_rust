#!/usr/bin/env python3
"""Compare PostgreSQL values against source MySQL enum definitions without exposing rows."""
import json
import os
import re
import subprocess

IDENTIFIER = re.compile(r"^[A-Za-z0-9_]+$")
TARGET_EXTRAS = {
    ("bot_messages", "answer_source"): {""},
    ("sertifikat_heli_registrations", "status"): {"cancelled"},
    ("medical_records", "visibility_scope"): {"source_archived"},
}

ARCHIVED_SCOPE_CHECK = (
    "CHECK (((visibility_scope = ANY (ARRAY['standard'::text, 'forensic_private'::text, "
    "'source_archived'::text])) AND ((visibility_scope <> 'source_archived'::text) "
    "OR (source_provider IS NULL) OR ((source_provider)::text = 'ems2'::text))))"
)


def enum_values(column_type):
    if not column_type.startswith("enum(") or not column_type.endswith(")"):
        raise ValueError("Invalid enum definition")
    values = re.findall(r"'((?:\\.|''|[^'\\])*)'", column_type[5:-1])
    escapes = {"n": "\n", "r": "\r", "t": "\t", "0": "\0", "Z": "\x1a"}
    return [re.sub(r"\\(.)", lambda m: escapes.get(m[1], m[1]), value.replace("''", "'"))
            for value in values]


def literal(value):
    return "'" + value.replace("'", "''") + "'"


def constraint_values(definition):
    pattern = r"CHECK \(\(([A-Za-z_][A-Za-z0-9_]*|\"[^\"]+\") = ANY \(ARRAY\[(?:'(?:''|[^'])*'::text(?:, )?)+\]\)\)\)"
    if not re.fullmatch(pattern, definition):
        return None
    return {value.replace("''", "'") for value in re.findall(r"'((?:''|[^'])*)'", definition)}


def compare_constraints(columns, checks):
    by_column = {}
    for check in checks:
        by_column.setdefault((check["table_name"], check["column_name"]), []).append(check)
    differences = []
    for column in columns:
        key = (column["TABLE_NAME"], column["COLUMN_NAME"])
        expected = set(enum_values(column["COLUMN_TYPE"])) | TARGET_EXTRAS.get(key, set())
        candidates = by_column.get(key, [])
        if key == ("medical_records", "visibility_scope"):
            matches = lambda check: (check["definition"] == ARCHIVED_SCOPE_CHECK
                                     and expected == {"standard", "forensic_private", "source_archived"})
        else:
            matches = lambda check: constraint_values(check["definition"]) == expected
        if any(check["validated"] and matches(check) for check in candidates):
            continue
        differences.append({"table_name": key[0], "column_name": key[1],
                            "reason": "missing_or_different_validated_check"})
    return differences


def main():
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        raise SystemExit("EMS2_SOURCE_ROOT required")
    source = json.loads(subprocess.check_output(
        ["php", "scripts/audit-ems2-schema.php"], text=True))
    columns = [c for c in source["columns"] if c["DATA_TYPE"] == "enum"]
    queries = []
    for column in columns:
        table, name = column["TABLE_NAME"], column["COLUMN_NAME"]
        if not IDENTIFIER.fullmatch(table) or not IDENTIFIER.fullmatch(name):
            raise ValueError("Unsupported identifier")
        values = enum_values(column["COLUMN_TYPE"])
        if not values:
            raise ValueError("Empty enum")
        allowed = ",".join(map(literal, values))
        target_allowed = ",".join(map(literal, set(values) | TARGET_EXTRAS.get((table, name), set())))
        queries.append(f"""SELECT {literal(table)} AS table_name, {literal(name)} AS column_name,
            count(*) AS invalid_rows,
            count(*) FILTER (WHERE "{name}"::text NOT IN ({target_allowed})) AS invalid_target_rows
            FROM public."{table}"
            WHERE "{name}" IS NOT NULL AND "{name}"::text NOT IN ({allowed})""")
    command = ["docker", "exec", "-i", "ems2-rust-postgres", "sh", "-c",
               'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq']
    constraint_sql = """
        SELECT coalesce(json_agg(x), '[]') FROM (
          SELECT t.relname AS table_name, a.attname AS column_name,
                 pg_get_constraintdef(c.oid) AS definition, c.convalidated AS validated
          FROM pg_constraint c
          JOIN pg_class t ON t.oid = c.conrelid
          JOIN pg_namespace n ON n.oid = t.relnamespace
          JOIN pg_attribute a ON a.attrelid = t.oid AND a.attnum = ANY(c.conkey)
          WHERE c.contype = 'c' AND n.nspname = 'public' AND (
            cardinality(c.conkey) = 1 OR
            (t.relname = 'medical_records' AND c.conname = 'medical_records_visibility_scope_check'
              AND a.attname = 'visibility_scope')
          )
        ) x;
    """
    checks = json.loads(subprocess.run(command, input=constraint_sql, text=True,
                                       capture_output=True, check=True).stdout)
    constraint_differences = compare_constraints(columns, checks)
    results = []
    for start in range(0, len(queries), 12):
        sql = "SET standard_conforming_strings=on; SELECT coalesce(json_agg(x),'[]') FROM (" + \
              " UNION ALL ".join(queries[start:start + 12]) + ") x;"
        output = subprocess.run(command, input=sql, text=True, capture_output=True, check=True)
        results.extend(json.loads(output.stdout))
    invalid = [row for row in results if row["invalid_rows"]]
    invalid_target = [row for row in results if row["invalid_target_rows"]]
    print(json.dumps({"enum_columns": len(columns),
                      "matching_validated_checks": len(columns) - len(constraint_differences),
                      "constraint_differences": constraint_differences,
                      "target_invalid_rows": sum(row["invalid_target_rows"] for row in invalid_target),
                      "columns_with_invalid_values": len(invalid),
                      "invalid_rows": sum(row["invalid_rows"] for row in invalid),
                      "differences": invalid}, indent=2))
    if constraint_differences or invalid_target:
        raise SystemExit(1)


if __name__ == "__main__":
    main()

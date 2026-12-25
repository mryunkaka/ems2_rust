#!/usr/bin/env python3
"""Compare original phpMyAdmin dump row counts with PostgreSQL without exposing row values."""
import argparse
import collections
import json
from pathlib import Path
import re
import subprocess

SPECIAL = re.compile(r"""['"\\();]""")
INSERT = re.compile(r"^\s*INSERT\s+INTO\s+\x60([a-zA-Z0-9_]+)\x60", re.I)
VALUES = re.compile(r"\bVALUES\b", re.I)
LOGICAL = {"farmasi_activities": "farmasi_activity_history"}


def dump_counts(lines):
    counts = collections.Counter()
    table = quote = None
    depth = 0
    awaiting_values = False
    for line in lines:
        if table is None:
            match = INSERT.match(line)
            if not match:
                continue
            table = match[1]
            awaiting_values = True
            line = line[match.end():]
        if awaiting_values:
            match = VALUES.search(line)
            if not match:
                continue
            line = line[match.end():]
            awaiting_values = False
        pos = 0
        while match := SPECIAL.search(line, pos):
            char = match[0]
            pos = match.end()
            if quote:
                if char == "\\":
                    pos += 1
                elif char == quote:
                    if pos < len(line) and line[pos] == quote:
                        pos += 1
                    else:
                        quote = None
            elif char in ("'", '"'):
                quote = char
            elif char == "(":
                if depth == 0:
                    counts[table] += 1
                depth += 1
            elif char == ")":
                depth -= 1
                if depth < 0:
                    raise ValueError("Unbalanced INSERT parentheses")
            elif char == ";" and depth == 0:
                table = None
                break
            elif char == "\\":
                raise ValueError("Unexpected escape outside SQL string")
    if table is not None or quote or depth:
        raise ValueError("Incomplete INSERT at end of dump")
    return counts


def postgres_counts(container, tables):
    selects = []
    for table in sorted(tables):
        relation = LOGICAL.get(table, table)
        if not re.fullmatch(r"[a-zA-Z0-9_]+", relation) or not re.fullmatch(r"[a-zA-Z0-9_]+", table):
            raise ValueError("Invalid relation name")
        selects.append(f'SELECT \'{table}\' AS name, count(*) AS total FROM public."{relation}"')
    sql = "SELECT coalesce(json_object_agg(name,total),'{}') FROM (" + " UNION ALL ".join(selects) + ") x;"
    command = ["docker", "exec", "-i", container, "sh", "-c",
               'psql -X -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -At']
    return json.loads(subprocess.check_output(command, input=sql, text=True))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("dump", type=Path)
    parser.add_argument("--container", default="ems2-rust-postgres")
    args = parser.parse_args()
    with args.dump.open(encoding="utf-8") as source:
        original = dump_counts(source)
    if not original:
        parser.error("No INSERT rows found")
    target = postgres_counts(args.container, original)
    differences = [{"table": t, "dump": n, "postgres": target[t]}
                   for t, n in sorted(original.items()) if n != target[t]]
    print(json.dumps({"tables_with_dump_rows": len(original), "dump_rows": sum(original.values()),
                      "postgres_rows_in_same_tables": sum(target.values()),
                      "lower_counts": [r for r in differences if r["postgres"] < r["dump"]],
                      "higher_counts": [r for r in differences if r["postgres"] > r["dump"]]}, indent=2))


if __name__ == "__main__":
    main()

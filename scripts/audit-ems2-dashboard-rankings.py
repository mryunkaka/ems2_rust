#!/usr/bin/env python3
"""Compare dashboard ranking snapshots with read-only EMS2 exports."""
import json
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def export(name):
    return json.loads(subprocess.check_output(
        ["php", str(ROOT / "scripts" / f"export-ems2-{name}.php")], text=True))


def postgres(sql):
    return json.loads(subprocess.check_output(
        ["docker", "exec", "-i", "ems2-rust-postgres", "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=sql, text=True))


def main():
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        raise SystemExit("EMS2_SOURCE_ROOT required")
    work = export("work-sessions")
    salary = export("salaries")["rows"]
    snapshots = postgres("""SELECT json_build_object(
      'work', (SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT source_id AS id, unit_code, duration_seconds FROM ems2_work_session_snapshots) x),
      'salary', (SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT source_id AS id, unit_code, bonus_40 FROM ems2_current_salary_snapshots) x));""")
    expected = {
        "work": {int(r["id"]): (str(r["unit_code"] or "roxwood").strip().lower(),
                 int(r["duration_seconds"]) if r["duration_seconds"] is not None else None) for r in work},
        "salary": {int(r["id"]): (str(r["unit_code"] or "").strip().lower(), int(r["bonus_40"])) for r in salary}
    }
    failures = 0
    for kind, rows in snapshots.items():
        actual = {int(r["id"]): (str(r["unit_code"] or "").strip().lower(),
                  int(r["duration_seconds"]) if r["duration_seconds"] is not None else None)
                  if kind == "work" else (str(r["unit_code"] or "").strip().lower(), int(r["bonus_40"]))
                  for r in rows}
        missing = len(expected[kind].keys() - actual.keys())
        extra = len(actual.keys() - expected[kind].keys())
        changed = sum(expected[kind][key] != actual[key] for key in expected[kind].keys() & actual.keys())
        failures += missing + extra + changed
        print(f"{kind}: source={len(expected[kind])} snapshot={len(actual)} missing={missing} extra={extra} changed={changed}")
    return int(failures > 0)


if __name__ == "__main__":
    raise SystemExit(main())

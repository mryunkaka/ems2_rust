#!/usr/bin/env python3
"""Compare EMS2 letter registers and attachment metadata with PostgreSQL."""
import argparse
import concurrent.futures
import datetime
import json
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def normalize(value):
    if value is None:
        return None
    value = str(value)
    if len(value) >= 19 and value[4:5] == "-" and value[7:8] == "-":
        try:
            return str(datetime.datetime.fromisoformat(value))
        except ValueError:
            pass
    return value


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--probe-source", action="store_true", help="Check source attachment availability using EMS2_LOGIN_NAME and EMS2_LOGIN_PIN")
    parser.add_argument("--force-login", action="store_true", help="Replace the source account's existing session if required")
    args = parser.parse_args()
    source = json.loads(subprocess.check_output(["php", str(ROOT / "scripts/export-ems2-letter-registers.php")]))
    tables = list(source)
    sql = "SELECT json_build_object(" + ",".join(
        f"'{table}',(SELECT coalesce(json_agg(x),'[]') FROM {table} x)" for table in tables) + ");"
    local = json.loads(subprocess.check_output(
        ["docker", "exec", "-i", "ems2-rust-postgres", "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'], input=sql, text=True))
    restoration_sql = """SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT kind,attachment_id,original_path,restored_path FROM letter_attachment_restorations) x;"""
    restorations = json.loads(subprocess.check_output(
        ["docker", "exec", "-i", "ems2-rust-postgres", "sh", "-c",
         'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=restoration_sql, text=True))
    attachment_kinds = {
        "incoming_letter_attachments": "incoming", "outgoing_letter_attachments": "outgoing",
        "meeting_minutes_attachments": "minutes", "secretary_file_record_attachments": "files",
        "secretary_visit_agenda_attachments": "visits",
        "secretary_internal_coordination_attachments": "coordination",
        "secretary_confidential_letter_attachments": "confidential",
    }
    restored = {(r["kind"], int(r["attachment_id"]), r["restored_path"]): r["original_path"] for r in restorations}
    discrepancies = 0
    for table in tables:
        expected = {int(row["id"]): row for row in source[table]}
        actual = {int(row["id"]): row for row in local[table]}
        for key, row in actual.items():
            original = restored.get((attachment_kinds.get(table), key, row.get("file_path")))
            if original is not None:
                row["file_path"] = original
        missing = len(expected.keys() - actual.keys())
        extra = len(actual.keys() - expected.keys())
        changed = sum(any(normalize(value) != normalize(actual[key].get(column))
                          for column, value in expected[key].items())
                      for key in expected.keys() & actual.keys())
        discrepancies += missing + changed
        print(f"{table}: source={len(expected)} local={len(actual)} missing={missing} extra={extra} changed={changed}")
    if args.probe_source:
        import requests
        name, pin = os.environ["EMS2_LOGIN_NAME"], os.environ["EMS2_LOGIN_PIN"]
        session = requests.Session()
        base = "https://ems2.saijaan.my.id"
        response = session.post(base + "/auth/login_process.php",
                                data={"full_name": name, "pin": pin, "login_unit": "roxwood"},
                                allow_redirects=False, timeout=20)
        if "confirm=" in response.headers.get("Location", ""):
            if not args.force_login:
                raise SystemExit("Source requires session replacement. Use --force-login only when authorized.")
            response = session.post(base + "/auth/login_process.php", data={"force_login": "1"},
                                    allow_redirects=False, timeout=20)
        if "dashboard" not in response.headers.get("Location", ""):
            raise SystemExit("Source login failed")
        paths = [(table, row["file_path"]) for table in tables if "attachments" in table
                 for row in source[table] if row.get("file_path")]

        def probe(item):
            table, path = item
            try:
                with requests.get(base + "/ajax/secure_file.php", params={"path": path},
                                  cookies=session.cookies, stream=True, allow_redirects=False, timeout=20) as result:
                    return table, str(result.status_code)
            except requests.RequestException:
                return table, "error"

        from collections import Counter
        with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
            counts = Counter(pool.map(probe, paths))
        for (table, status), count in sorted(counts.items()):
            print(f"{table}: source HTTP {status} = {count}")
    return int(discrepancies > 0)


if __name__ == "__main__":
    raise SystemExit(main())

#!/usr/bin/env python3
"""Compare disputed salary statuses with the original SQL dump in isolated MySQL."""
import argparse
import collections
import datetime
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile
import time


def compare(dump, local):
    counts = collections.Counter()
    for row in local:
        original = dump.get(row["id"])
        if not original:
            counts["missing_dump"] += 1
            continue
        if any(str(row[key]) != str(original[key]) for key in
               ("name", "unit", "start", "end", "bonus", "transactions", "items", "revenue")):
            counts["identity_or_amount_mismatch"] += 1
            continue
        counts["identity_period_amount_match"] += 1
        counts["dump_" + str(original["status"])] += 1
        if row["paid_by"] == original["paid_by"]:
            counts["paid_by_match"] += 1
        local_time = datetime.datetime.fromisoformat(row["paid_at"]) if row["paid_at"] else None
        dump_time = datetime.datetime.fromisoformat(original["paid_at"]) if original["paid_at"] else None
        if local_time == dump_time:
            counts["paid_at_match"] += 1
        elif local_time and dump_time:
            delta = (local_time - dump_time).total_seconds()
            counts["time_offset_seconds_" + str(int(delta))] += 1
    return dict(counts)


def read_dump(path, include_users=False):
    with tempfile.TemporaryDirectory(prefix="ems2-salary-") as directory:
        root = Path(directory)
        socket = str(root / "mysql.sock")
        args = ["mysqld", "--no-defaults", f"--datadir={root}/data", "--secure-file-priv=NULL",
                "--skip-log-bin", "--innodb-redo-log-capacity=8M", "--innodb-buffer-pool-size=32M"]
        subprocess.run(args + ["--initialize-insecure", f"--log-error={root}/init.log"],
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=True)
        client = ["mysql", "--no-defaults", f"--socket={socket}", "-uroot", "--batch", "--skip-column-names"]
        with (root / "server.log").open("wb") as log:
            server = subprocess.Popen(args + ["--skip-networking", f"--socket={socket}", f"--pid-file={root}/mysql.pid"],
                                      stdout=log, stderr=log)
            try:
                for _ in range(60):
                    if subprocess.run(client + ["-e", "SELECT 1"], capture_output=True).returncode == 0:
                        break
                    if server.poll() is not None:
                        raise RuntimeError("Isolated MySQL stopped")
                    time.sleep(1)
                else:
                    raise RuntimeError("Isolated MySQL startup timed out")
                statements, taking = [], False
                with path.open(encoding="utf-8") as file:
                    for line in file:
                        tables = ("salary", "user_rh") if include_users else ("salary",)
                        prefixes = tuple(f"{verb} `{table}`" for table in tables
                                         for verb in ("CREATE TABLE", "INSERT INTO"))
                        if line.startswith(prefixes):
                            taking = True
                        if taking:
                            statements.append(line)
                            if line.rstrip().endswith(";"):
                                taking = False
                subprocess.run(client + ["-e", "CREATE DATABASE salary_qa CHARACTER SET utf8mb4"],
                               capture_output=True, check=True)
                imported = subprocess.run(client + ["salary_qa"], input='SET SESSION sql_mode="";\n' + "".join(statements),
                                          text=True, capture_output=True)
                if imported.returncode:
                    raise RuntimeError("Isolated salary import failed")
                query = """SELECT JSON_OBJECT('id',id,'medic_user_id',medic_user_id,'name',medic_name,'unit',unit_code,
                    'start',period_start,'end',period_end,'transactions',total_transaksi,
                    'items',total_item,'revenue',total_rupiah,'bonus',bonus_40,'status',status,
                    'paid_at',paid_at,'paid_by',paid_by) FROM salary"""
                output = subprocess.check_output(client + ["salary_qa", "-e", query], text=True)
                salaries = {row["id"]: row for row in map(json.loads, output.splitlines())}
                if not include_users:
                    return salaries
                user_query = """SELECT JSON_OBJECT('id',id,'full_name',full_name,'citizen_id',citizen_id,
                    'unit_code',unit_code,'kode_nomor_induk_rs',kode_nomor_induk_rs,
                    'tanggal_masuk',tanggal_masuk,'tanggal_lahir_ic',tanggal_lahir_ic,'no_hp_ic',no_hp_ic)
                    FROM user_rh"""
                users = subprocess.check_output(client + ["salary_qa", "-e", user_query], text=True)
                return salaries, list(map(json.loads, users.splitlines()))
            finally:
                server.terminate()
                try:
                    server.wait(timeout=20)
                except subprocess.TimeoutExpired:
                    server.kill()
                    server.wait()


def postgres(container, sql):
    result = subprocess.run(["docker", "exec", "-i", container, "sh", "-c",
        'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
        input=sql, text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError("PostgreSQL provenance operation failed")
    return result.stdout


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("dump", type=Path)
    parser.add_argument("--container", default="ems2-rust-postgres")
    parser.add_argument("--apply", action="store_true")
    args = parser.parse_args()
    sql = """BEGIN READ ONLY; SELECT coalesce(json_agg(x),'[]') FROM (
      SELECT s.id,s.medic_name AS name,s.unit_code AS unit,s.period_start AS start,s.period_end AS "end",
        s.total_transaksi AS transactions,s.total_item AS items,s.total_rupiah AS revenue,
        s.bonus_40 AS bonus,s.paid_at,s.paid_by FROM salary s
      JOIN ems2_current_salary_snapshots e ON e.source_id=s.id
      WHERE s.status='paid' AND e.status='pending' AND e.medic_name=s.medic_name
        AND e.period_start=s.period_start AND e.period_end=s.period_end AND e.bonus_40=s.bonus_40
        AND e.medic_user_id IS NOT DISTINCT FROM s.medic_user_id
        AND e.unit_code IS NOT DISTINCT FROM s.unit_code
        AND (e.total_transaksi,e.total_item,e.total_rupiah)=(s.total_transaksi,s.total_item,s.total_rupiah)
    ) x; ROLLBACK;"""
    local = json.loads(postgres(args.container, sql))
    dump = read_dump(args.dump)
    counts = compare(dump, local)
    print(json.dumps({"discrepant": len(local), "dump_rows": counts, "payment_execution_proven": False}, indent=2))
    if not args.apply:
        return
    verified = [row for row in local if (original := dump.get(row["id"])) and original["status"] == "paid"
                and original["paid_by"] and original["paid_at"]
                and compare(dump, [row]).get("paid_at_match") == 1
                and compare(dump, [row]).get("paid_by_match") == 1
                and compare(dump, [row]).get("identity_period_amount_match") == 1]
    if not verified:
        raise SystemExit("No verified archive records to apply")
    with args.dump.open("rb") as file:
        digest = hashlib.file_digest(file, "sha256").hexdigest()
    payload = json.dumps(verified, ensure_ascii=True).replace("'", "''")
    result = postgres(args.container, f"""SET standard_conforming_strings=on; BEGIN;
      SELECT pg_advisory_xact_lock(1804202622) IS NOT NULL;
      WITH incoming AS (SELECT * FROM jsonb_to_recordset('{payload}'::jsonb)
        AS x(id integer,name text,unit text,start date,"end" date,bonus integer,paid_by text,paid_at timestamp,
             transactions integer,items integer,revenue integer)),
      inserted AS (INSERT INTO salary_archive_evidence
        (salary_id,source_id,dump_sha256,medic_name,unit_code,period_start,period_end,amount,paid_by,paid_at)
        SELECT s.id,e.source_id,'{digest}',s.medic_name,s.unit_code,s.period_start,s.period_end,s.bonus_40,s.paid_by,s.paid_at
        FROM incoming i JOIN salary s ON s.id=i.id
        JOIN ems2_current_salary_snapshots e ON e.source_id=s.id
        WHERE s.status='paid' AND e.status='pending' AND s.medic_name=i.name AND s.unit_code IS NOT DISTINCT FROM i.unit
          AND s.period_start=i.start AND s.period_end=i."end" AND s.bonus_40=i.bonus
          AND s.paid_by=i.paid_by AND s.paid_at=i.paid_at
          AND e.medic_name=s.medic_name AND e.period_start=s.period_start AND e.period_end=s.period_end
          AND e.bonus_40=s.bonus_40 AND e.medic_user_id IS NOT DISTINCT FROM s.medic_user_id
          AND e.unit_code IS NOT DISTINCT FROM s.unit_code
          AND (e.total_transaksi,e.total_item,e.total_rupiah)=(s.total_transaksi,s.total_item,s.total_rupiah)
          AND (s.total_transaksi,s.total_item,s.total_rupiah)=(i.transactions,i.items,i.revenue)
        ON CONFLICT (salary_id) DO NOTHING RETURNING salary_id)
      SELECT 'inserted=' || count(*) FROM inserted; COMMIT;""")
    print(result.strip())


if __name__ == "__main__":
    main()

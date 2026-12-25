#!/usr/bin/env python3
"""Classify roster leave and discipline records against the original SQL dump."""
import argparse
from collections import Counter, defaultdict
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

from ems2_staff_identity import medic_links

ROOT = Path(__file__).resolve().parents[1]


def read_dump(path, include_forensic=False):
    with tempfile.TemporaryDirectory(prefix="ems2-roster-qa-") as directory:
        root = Path(directory)
        socket = str(root / "mysql.sock")
        args = ["mysqld", "--no-defaults", f"--datadir={root}/data", "--secure-file-priv=NULL", "--skip-log-bin"]
        subprocess.run(args + ["--initialize-insecure", f"--log-error={root}/init.log"],
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=True)
        client = ["mysql", "--no-defaults", f"--socket={socket}", "-uroot", "--batch",
                  "--skip-column-names", "--raw"]
        with (root / "server.log").open("wb") as log:
            server = subprocess.Popen(args + ["--skip-networking", f"--socket={socket}",
                                              f"--pid-file={root}/mysql.pid"], stdout=log, stderr=log)
            try:
                for _ in range(60):
                    if subprocess.run(client + ["-e", "SELECT 1"], capture_output=True).returncode == 0:
                        break
                    if server.poll() is not None:
                        raise RuntimeError("Isolated MySQL stopped")
                    time.sleep(1)
                else:
                    raise RuntimeError("Isolated MySQL startup timed out")
                subprocess.run(client + ["-e", "CREATE DATABASE roster_qa CHARACTER SET utf8mb4"],
                               capture_output=True, check=True)
                tables = ("user_rh", "cuti_requests", "disciplinary_cases")
                prefixes = tuple(f"{verb} `{table}`" for table in tables for verb in ("CREATE TABLE", "INSERT INTO"))
                with path.open(encoding="utf-8") as file:
                    statements = []
                    taking = False
                    for line in file:
                        if line.startswith(prefixes):
                            taking = True
                        if taking:
                            statements.append(line)
                            if line.rstrip().endswith(";"):
                                taking = False
                imported = subprocess.run(client + ["roster_qa"], input='SET SESSION sql_mode="";\n' + "".join(statements),
                                          text=True, capture_output=True)
                if imported.returncode:
                    raise RuntimeError("Isolated roster import failed")
                queries = {
                    "users": """SELECT JSON_OBJECT('id',id,'full_name',full_name,'citizen_id',citizen_id,
                        'unit_code',unit_code,'kode_nomor_induk_rs',kode_nomor_induk_rs,
                        'tanggal_masuk',tanggal_masuk,'tanggal_lahir_ic',tanggal_lahir_ic,
                        'no_hp_ic',no_hp_ic,'position',position,'is_active',is_active,
                        'cuti_status',cuti_status,'cuti_start_date',cuti_start_date,'cuti_end_date',cuti_end_date,
                        'resigned_at',resigned_at,'resigned_by',resigned_by,'resign_reason',resign_reason,'reactivated_at',reactivated_at,
                        'reactivated_note',reactivated_note,
                        'reactivated_by',reactivated_by,'cuti_start_date',cuti_start_date,
                        'cuti_end_date',cuti_end_date,'cuti_days_total',cuti_days_total,
                        'cuti_original_days',cuti_original_days,'cuti_status',cuti_status,
                        'cuti_approved_by',cuti_approved_by,'cuti_approved_at',cuti_approved_at,
                        'cuti_ended_at',cuti_ended_at,'cuti_ended_by',cuti_ended_by,'updated_at',updated_at) FROM user_rh""",
                    "leaves": """SELECT JSON_OBJECT('id',id,'user_id',user_id,'request_code',request_code,
                        'status',status,'created_at',created_at,'updated_at',updated_at) FROM cuti_requests""",
                    "cases": """SELECT JSON_OBJECT('id',id,'subject_user_id',subject_user_id,'case_code',case_code,
                        'total_points',total_points,'created_at',created_at,'updated_at',updated_at) FROM disciplinary_cases""",
                }
                if include_forensic:
                    fields = """id,full_name,citizen_id,unit_code,kode_nomor_induk_rs,tanggal_lahir_ic,no_hp_ic,
                        position,batch,is_active,resigned_at,resign_reason,
                        cuti_status,cuti_start_date,cuti_end_date,tanggal_masuk,tanggal_naik_paramedic,
                        tanggal_naik_co_asst,tanggal_naik_dokter,tanggal_naik_dokter_spesialis,
                        sertifikat_operasi_plastik,sertifikat_operasi_kecil,sertifikat_operasi_besar,
                        sertifikat_class_paramedic,sertifikat_class_co_asst,file_visum,file_ktp,file_kta,file_skb"""
                    pairs = ",".join(f"'{field.strip()}',{field.strip()}" for field in fields.split(","))
                    queries["forensic"] = f"SELECT JSON_OBJECT({pairs}) FROM user_rh"
                return {key: [json.loads(line) for line in subprocess.check_output(
                    client + ["roster_qa", "-e", query], text=True).splitlines()] for key, query in queries.items()}
            finally:
                server.terminate()
                try:
                    server.wait(timeout=20)
                except subprocess.TimeoutExpired:
                    server.kill()
                    server.wait()


def classify(local, live, original, mapping, code_field, user_field, value_field):
    live_codes = defaultdict(list)
    dump_codes = defaultdict(list)
    for row in live:
        live_codes[row[code_field]].append(row)
    for row in original:
        dump_codes[row[code_field]].append(row)
    counts = Counter()
    for row in local:
        code = row.get(code_field)
        if not code:
            counts["missing_code"] += 1
            continue
        def matches(candidates):
            return [item for item in candidates if mapping.get(int(item[user_field])) == int(row[user_field])]
        live_matches = matches(live_codes[code])
        if live_matches:
            if len(live_matches) != 1:
                counts["live_ambiguous"] += 1
            else:
                counts["live_equal" if str(live_matches[0][value_field]) == str(row[value_field])
                       else "live_value_differs"] += 1
            continue
        if live_codes[code]:
            counts["live_identity_unverified"] += 1
            continue
        historical = matches(dump_codes[code])
        if len(historical) == 1:
            counts["dump_only_equal" if str(historical[0][value_field]) == str(row[value_field])
                   else "dump_only_value_differs"] += 1
        elif historical:
            counts["dump_ambiguous"] += 1
        elif dump_codes[code]:
            counts["dump_identity_unverified"] += 1
        else:
            counts["absent_from_both"] += 1
    return dict(counts)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("dump", type=Path)
    parser.add_argument("--source-root", type=Path, required=True)
    parser.add_argument("--container", default="ems2-rust-postgres")
    args = parser.parse_args()
    env = dict(os.environ, EMS2_SOURCE_ROOT=str(args.source_root.resolve()))
    live = json.loads(subprocess.check_output(["php", str(ROOT / "scripts/audit-ems2-medical-directory.php")],
                                              env=env, text=True))
    sql = """BEGIN READ ONLY; SELECT json_build_object(
      'users',(SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT id,full_name,citizen_id,unit_code,kode_nomor_induk_rs,tanggal_masuk,tanggal_lahir_ic,no_hp_ic,position FROM user_rh) x),
      'leaves',(SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT id,user_id,request_code,status,created_at,updated_at FROM cuti_requests) x),
      'cases',(SELECT coalesce(json_agg(x),'[]') FROM
        (SELECT id,subject_user_id,case_code,total_points,created_at,updated_at FROM disciplinary_cases) x)); ROLLBACK;"""
    result = subprocess.run(["docker", "exec", "-i", args.container, "sh", "-c",
                            'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq'],
                           input=sql, text=True, capture_output=True, check=True)
    target = json.loads(result.stdout)
    live_links = medic_links(live["users"], target["users"])
    roster = {live_links[int(u["id"])] for u in live["roster"] if int(u["id"]) in live_links}
    original = read_dump(args.dump)
    original_links = medic_links(original["users"], target["users"])
    result = {}
    for kind, code, user, value in (("leaves", "request_code", "user_id", "status"),
                                   ("cases", "case_code", "subject_user_id", "total_points")):
        rows = [row for row in target[kind] if int(row[user]) in roster]
        result[kind] = classify(rows, live[kind], original[kind], live_links, code, user, value)
        historical = classify(rows, [], original[kind], original_links, code, user, value)
        result[kind + "_dump_coverage"] = historical
        dump_by_code = {row[code]: row for row in original[kind]}
        live_codes = {row[code] for row in live[kind]}
        timing = Counter()
        for row in rows:
            original_row = dump_by_code.get(row[code])
            if row[code] in live_codes or not original_row or original_links.get(int(original_row[user])) != int(row[user]):
                continue
            for field in ("created_at", "updated_at"):
                timing[field + (":equal" if str(row[field]).replace(" ", "T") == str(original_row[field]).replace(" ", "T")
                                else ":different")] += 1
        result[kind + "_historical_timing"] = dict(timing)
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()

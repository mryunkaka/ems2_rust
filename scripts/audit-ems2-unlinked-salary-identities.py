#!/usr/bin/env python3
"""Audit missing salary staff links against the original dump and current identities."""
import argparse
import collections
import importlib.util
import json
import os
from pathlib import Path
import subprocess

from ems2_salary_links import SALES_GROUPS, confirmed_links
from ems2_staff_identity import medic_links, normalized

ROOT = Path(__file__).resolve().parents[1]


def salary_evidence():
    spec = importlib.util.spec_from_file_location("salary_evidence", ROOT / "scripts/audit-ems2-salary-dump-provenance.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def resolve(rows, dump, source_users, local_users, historical_users=()):
    links = medic_links(source_users, local_users)
    users = {int(user["id"]): user for user in source_users}
    historical = {int(user["id"]): user for user in historical_users}
    historical_links = medic_links(historical_users, local_users)
    verified, reasons = [], collections.Counter()
    for row in rows:
        original = dump.get(row["source_id"])
        if not original:
            reasons["missing_dump"] += 1
            continue
        if any(row[key] != original[key] for key in
               ("name", "unit", "start", "end", "transactions", "items", "revenue", "bonus")):
            reasons["changed_identity_or_amount"] += 1
            continue
        source_id = original.get("medic_user_id")
        if source_id is None:
            reasons["dump_without_medic_id"] += 1
            continue
        source_id = int(source_id)
        if row["source_medic_id"] is not None and int(row["source_medic_id"]) != source_id:
            reasons["source_id_changed"] += 1
            continue
        source = users.get(source_id)
        if source is None:
            source = historical.get(source_id)
            if source and normalized(source["full_name"]) == normalized(row["name"]) and (
                normalized(source["unit_code"]) or "roxwood"
            ) == (normalized(row["unit"]) or "roxwood") and source_id in historical_links:
                verified.append({"source_id": row["source_id"], "source_medic_id": source_id,
                                 "medic_user_id": historical_links[source_id], "evidence": "dump"})
                continue
        if not source or normalized(source["full_name"]) != normalized(row["name"]):
            reasons["source_name_unverified"] += 1
            continue
        if (normalized(source["unit_code"]) or "roxwood") != (normalized(row["unit"]) or "roxwood"):
            reasons["source_unit_mismatch"] += 1
            continue
        if source_id not in links:
            reasons["local_identity_unverified"] += 1
            continue
        verified.append({"source_id": row["source_id"], "source_medic_id": source_id,
                         "medic_user_id": links[source_id]})
    return verified, reasons


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("dump", type=Path)
    args = parser.parse_args()
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        parser.error("EMS2_SOURCE_ROOT required")
    evidence = salary_evidence()
    dump, historical_users = evidence.read_dump(args.dump, include_users=True)
    source_sql = """
      require getenv('EMS2_SOURCE_ROOT') . '/config/database.php';
      $pdo->exec('SET TRANSACTION READ ONLY'); $pdo->beginTransaction();
      $rows=$pdo->query('SELECT id,full_name,citizen_id,unit_code,kode_nomor_induk_rs,
        tanggal_masuk,tanggal_lahir_ic,no_hp_ic FROM user_rh')->fetchAll(PDO::FETCH_ASSOC);
      $pdo->rollBack(); echo json_encode($rows, JSON_THROW_ON_ERROR);
    """
    source = json.loads(subprocess.check_output(["php", "-r", source_sql], text=True))
    sql = """BEGIN READ ONLY; SELECT coalesce(json_agg(x),'[]') FROM (
      SELECT source_id,source_medic_id,medic_name AS name,unit_code AS unit,period_start AS start,period_end AS "end",
       total_transaksi AS transactions,total_item AS items,total_rupiah AS revenue,bonus_40 AS bonus
      FROM ems2_current_salary_snapshots WHERE medic_user_id IS NULL) x; ROLLBACK;"""
    rows = json.loads(evidence.postgres("ems2-rust-postgres", sql))
    users = json.loads(evidence.postgres("ems2-rust-postgres", """BEGIN READ ONLY;
      SELECT coalesce(json_agg(x),'[]') FROM (SELECT id,full_name,citizen_id,unit_code,
      kode_nomor_induk_rs,tanggal_masuk,tanggal_lahir_ic,no_hp_ic FROM user_rh) x; ROLLBACK;"""))
    verified, reasons = resolve(rows, dump, source, users, historical_users)
    snapshots = json.loads(evidence.postgres("ems2-rust-postgres", """BEGIN READ ONLY;
      SELECT coalesce(json_agg(x),'[]') FROM (SELECT source_id,source_medic_id,medic_user_id,unit_code,
        medic_name,period_start,period_end,total_transaksi,total_item,total_rupiah,bonus_40
        FROM ems2_current_salary_snapshots) x; ROLLBACK;"""))
    groups = json.loads(evidence.postgres("ems2-rust-postgres", "BEGIN READ ONLY; " + SALES_GROUPS + " ROLLBACK;"))
    candidates = confirmed_links(snapshots, groups, source, users)
    historical = {int(user["id"]): user for user in historical_users}
    historical_links = medic_links(historical_users, users)
    corroborated = collections.Counter()
    for row in rows:
        local_id = candidates.get(row["source_id"])
        if local_id is None:
            continue
        original = dump.get(row["source_id"])
        if not original or original.get("medic_user_id") is not None or any(
            row[k] != original[k] for k in ("name", "unit", "start", "end", "transactions", "items", "revenue", "bonus")
        ):
            corroborated["dump_mismatch"] += 1
            continue
        matches = [historical[key] for key, value in historical_links.items() if value == local_id]
        if len(matches) != 1:
            corroborated["missing_historical_account"] += 1
        elif normalized(matches[0]["full_name"]) != normalized(row["name"]):
            corroborated["historical_name_mismatch"] += 1
        else:
            corroborated["historical_name_match"] += 1
    print(json.dumps({"unlinked": len(rows), "verified_from_dump": len(verified), "remaining": reasons,
                      "sales_candidates": len(candidates), "candidate_accounts": len(set(candidates.values())),
                      "sales_evidence": corroborated}))


if __name__ == "__main__":
    main()

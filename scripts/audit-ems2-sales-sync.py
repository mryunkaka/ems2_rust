#!/usr/bin/env python3
"""Compare the source and local pending-sales API batches without logging sales."""

import json
import os
import subprocess


def main():
    if not os.environ.get("EMS2_SOURCE_ROOT"):
        raise SystemExit("EMS2_SOURCE_ROOT required")
    source_query = """
        require getenv('EMS2_SOURCE_ROOT') . '/config/database.php';
        $pdo->exec('SET TRANSACTION READ ONLY');
        $pdo->beginTransaction();
        try {
            $rows = $pdo->query('SELECT id,medic_user_id,medic_name,package_name,price,
                qty_bandage,qty_ifaks,qty_painkiller,created_at,tx_hash
                FROM sales WHERE synced_to_sheet=0 ORDER BY id ASC LIMIT 100')->fetchAll(PDO::FETCH_ASSOC);
            $pdo->rollBack();
            echo json_encode($rows, JSON_THROW_ON_ERROR);
        } catch (Throwable $error) {
            if ($pdo->inTransaction()) $pdo->rollBack();
            throw $error;
        }
    """
    local_query = """SELECT coalesce(json_agg(x),'[]') FROM (
        SELECT id,medic_user_id,medic_name,package_name,price,qty_bandage,qty_ifaks,
               qty_painkiller,to_char(created_at,'YYYY-MM-DD HH24:MI:SS') AS created_at,tx_hash
        FROM (
          SELECT source_id::bigint AS id,source_medic_id AS medic_user_id,medic_name,package_name,price,
            coalesce(qty_bandage,0) AS qty_bandage,coalesce(qty_ifaks,0) AS qty_ifaks,
            coalesce(qty_painkiller,0) AS qty_painkiller,created_at,tx_hash
          FROM ems2_pharmacy_audit_sales WHERE synced_to_sheet=0
          UNION ALL
          SELECT i.api_id,s.medic_user_id,s.medic_name::text,s.package_name::text,s.price,
            s.qty_bandage,s.qty_ifaks,s.qty_painkiller,s.created_at,s.tx_hash::text
          FROM sales s JOIN pharmacy_sync_ids i ON i.sale_id=s.id
          WHERE s.audit_origin='rust' AND s.synced_to_sheet=0
            AND NOT EXISTS (SELECT 1 FROM ems2_pharmacy_audit_sales a WHERE a.tx_hash=s.tx_hash::text)
        ) pending ORDER BY id ASC LIMIT 100
    ) x"""
    source = json.loads(subprocess.check_output(["php", "-r", source_query], text=True))
    local = json.loads(subprocess.check_output([
        "docker", "exec", "ems2-rust-postgres", "sh", "-c",
        'psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Atq -c "$1"',
        "sh", local_query,
    ], text=True))

    def normalize(row):
        return {key: str(value).rstrip() if value is not None else None for key, value in row.items()}

    source = {row["tx_hash"]: normalize(row) for row in source}
    local = {row["tx_hash"]: normalize(row) for row in local}
    shared = source.keys() & local.keys()
    equal = sum(source[key] == local[key] for key in shared)
    print(json.dumps({
        "source_batch": len(source), "local_batch": len(local),
        "shared_hashes": len(shared), "identical_rows": equal,
        "source_only": len(source.keys() - local.keys()),
        "local_only": len(local.keys() - source.keys()),
        "different_fields": len(shared) - equal,
    }))


if __name__ == "__main__":
    main()

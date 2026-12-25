use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"ALTER TABLE ems2_pharmacy_audit_sales
        ADD COLUMN source_unit_code text,
        ADD COLUMN qty_bandage integer,
        ADD COLUMN qty_ifaks integer,
        ADD COLUMN qty_painkiller integer"#).statement().await?;
    tx.query(r#"CREATE VIEW dashboard_pharmacy_sales AS
        SELECT source_unit_code AS unit_code, medic_name, consumer_name, package_name, price,
          qty_bandage, qty_ifaks, qty_painkiller, created_at,
          CASE WHEN local_medic_id IS NOT NULL THEN 'local:' || local_medic_id::text
               WHEN source_medic_id IS NOT NULL THEN 'source:' || source_medic_id::text END AS medic_key
        FROM ems2_pharmacy_audit_sales
        UNION ALL
        SELECT s.unit_code, s.medic_name, s.consumer_name, s.package_name, s.price,
          s.qty_bandage, s.qty_ifaks, s.qty_painkiller, s.created_at,
          CASE WHEN s.medic_user_id IS NOT NULL THEN 'local:' || s.medic_user_id::text END
        FROM sales s WHERE s.audit_origin='rust'
          AND NOT EXISTS (SELECT 1 FROM ems2_pharmacy_audit_sales e WHERE e.tx_hash=s.tx_hash)"#)
        .statement().await?;
    Ok(())
}

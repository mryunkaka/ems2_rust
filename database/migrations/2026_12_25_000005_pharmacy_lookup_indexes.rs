use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("CREATE INDEX IF NOT EXISTS sales_medic_time ON sales (medic_user_id, created_at);").statement().await?;
    tx.query("CREATE INDEX IF NOT EXISTS audit_sales_medic_time ON ems2_pharmacy_audit_sales (local_medic_id, created_at);").statement().await?;
    tx.query("CREATE INDEX IF NOT EXISTS sales_time ON sales (created_at);").statement().await?;
    tx.query("CREATE INDEX IF NOT EXISTS audit_sales_time ON ems2_pharmacy_audit_sales (created_at);").statement().await?;
    tx.query(r#"CREATE OR REPLACE VIEW pharmacy_summary_sales WITH (security_invoker=true) AS
      SELECT s.id, s.identity_id, s.package_id, s.medic_user_id, s.created_at,
        s.consumer_name::text AS consumer_name, s.package_name::text AS package_name,
        s.medic_name::text AS medic_name, s.medic_jabatan::text AS medic_jabatan,
        s.price, s.original_price, s.cooperation_claimed_free, s.qty_bandage,
        s.qty_ifaks, s.qty_painkiller, s.keterangan, s.unit_code::text AS unit_code,
        true AS locally_editable
      FROM sales s
      LEFT JOIN ems2_pharmacy_audit_sales matched ON matched.tx_hash=s.tx_hash
      LEFT JOIN ems2_pharmacy_sale_links l ON l.local_sale_id=s.id
      LEFT JOIN ems2_pharmacy_audit_sales linked ON linked.source_id=l.source_id AND linked.tx_hash=l.tx_hash
      WHERE linked.source_id IS NOT NULL OR ((s.audit_origin='rust' OR s.created_at > COALESCE(
        (SELECT max(created_at) FROM ems2_pharmacy_audit_sales), '-infinity'::timestamp
      )) AND matched.source_id IS NULL)
      UNION ALL
      SELECT -a.source_id, NULL::integer, 0, a.local_medic_id, a.created_at,
        a.consumer_name, a.package_name, a.medic_name, coalesce(a.medic_jabatan,'—'),
        a.price, a.price, 0::smallint, coalesce(a.qty_bandage,0),
        coalesce(a.qty_ifaks,0), coalesce(a.qty_painkiller,0), NULL::text,
        a.source_unit_code, false
      FROM ems2_pharmacy_audit_sales a
      WHERE NOT EXISTS (
        SELECT 1 FROM ems2_pharmacy_sale_links l WHERE l.source_id=a.source_id AND l.tx_hash=a.tx_hash
      )"#).statement().await?;
    Ok(())
}

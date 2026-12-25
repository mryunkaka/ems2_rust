use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE VIEW consumer_pharmacy_sales AS
      SELECT s.id, s.identity_id, s.created_at, s.consumer_name::text AS consumer_name,
        s.medic_user_id, s.medic_name::text AS medic_name, s.medic_jabatan::text AS medic_jabatan,
        s.qty_bandage, s.qty_ifaks, s.qty_painkiller, s.price, s.unit_code::text AS unit_code
      FROM sales s
      WHERE EXISTS (
        SELECT 1 FROM ems2_pharmacy_sale_links l
        JOIN ems2_pharmacy_audit_sales a ON a.source_id=l.source_id AND a.tx_hash=l.tx_hash
        WHERE l.local_sale_id=s.id
      ) OR (s.audit_origin='rust' AND NOT EXISTS (
        SELECT 1 FROM ems2_pharmacy_audit_sales a WHERE a.tx_hash=s.tx_hash
      ))
      UNION ALL
      SELECT -a.source_id, NULL::integer, a.created_at, a.consumer_name,
        a.local_medic_id, a.medic_name, coalesce(a.medic_jabatan,'—'),
        coalesce(a.qty_bandage,0), coalesce(a.qty_ifaks,0), coalesce(a.qty_painkiller,0),
        a.price, a.source_unit_code
      FROM ems2_pharmacy_audit_sales a
      WHERE NOT EXISTS (
        SELECT 1 FROM ems2_pharmacy_sale_links l WHERE l.source_id=a.source_id AND l.tx_hash=a.tx_hash
      )"#).statement().await?;
    Ok(())
}

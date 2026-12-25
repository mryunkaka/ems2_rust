use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE OR REPLACE VIEW dashboard_pharmacy_sales WITH (security_invoker=true) AS
      SELECT a.source_unit_code AS unit_code,
        CASE WHEN s.id IS NULL THEN a.medic_name ELSE s.medic_name::text END AS medic_name,
        CASE WHEN s.id IS NULL THEN a.consumer_name ELSE s.consumer_name::text END AS consumer_name,
        CASE WHEN s.id IS NULL THEN a.package_name ELSE s.package_name::text END AS package_name,
        CASE WHEN s.id IS NULL THEN a.price ELSE s.price END AS price,
        CASE WHEN s.id IS NULL THEN a.qty_bandage ELSE s.qty_bandage END AS qty_bandage,
        CASE WHEN s.id IS NULL THEN a.qty_ifaks ELSE s.qty_ifaks END AS qty_ifaks,
        CASE WHEN s.id IS NULL THEN a.qty_painkiller ELSE s.qty_painkiller END AS qty_painkiller,
        CASE WHEN s.id IS NULL THEN a.created_at ELSE s.created_at END AS created_at,
        CASE WHEN a.local_medic_id IS NOT NULL THEN 'local:' || a.local_medic_id::text
             WHEN a.source_medic_id IS NOT NULL THEN 'source:' || a.source_medic_id::text END AS medic_key,
        CASE WHEN s.id IS NULL THEN a.medic_jabatan ELSE s.medic_jabatan::text END AS medic_jabatan
      FROM ems2_pharmacy_audit_sales a
      LEFT JOIN ems2_pharmacy_sale_links l ON l.source_id=a.source_id AND l.tx_hash=a.tx_hash
      LEFT JOIN sales s ON s.id=l.local_sale_id
      WHERE l.source_id IS NULL OR s.id IS NOT NULL
      UNION ALL
      SELECT s.unit_code::text,s.medic_name::text,s.consumer_name::text,s.package_name::text,s.price,
        s.qty_bandage,s.qty_ifaks,s.qty_painkiller,s.created_at,
        CASE WHEN s.medic_user_id IS NOT NULL THEN 'local:' || s.medic_user_id::text END,
        s.medic_jabatan::text
      FROM sales s WHERE (s.audit_origin='rust' OR s.created_at > COALESCE(
            (SELECT max(created_at) FROM ems2_pharmacy_audit_sales), '-infinity'::timestamp))
        AND NOT EXISTS (SELECT 1 FROM ems2_pharmacy_audit_sales a WHERE a.tx_hash=s.tx_hash)"#)
        .statement().await?;
    // A local identity can supplement the display, but cannot certify a purchase as MDT-verified.
    tx.query(r#"CREATE OR REPLACE VIEW consumer_display_profiles WITH (security_invoker=true) AS
        SELECT coalesce(p.citizen_id,i.citizen_id) AS citizen_id,
               coalesce(nullif(btrim(p.name),''),nullif(btrim(concat_ws(' ',i.first_name,i.last_name)),'')) AS name,
               coalesce(p.date_of_birth,i.dob) AS date_of_birth,
               coalesce(nullif(p.gender,''),CASE i.sex WHEN 'M' THEN 'Male' WHEN 'F' THEN 'Female' END) AS gender,
               p.phone_number,p.fingerprint,p.job
        FROM consumer_profiles p FULL JOIN identity_master i ON i.citizen_id=p.citizen_id"#)
        .statement().await?;
    Ok(())
}

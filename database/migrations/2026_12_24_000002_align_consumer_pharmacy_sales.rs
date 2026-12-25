use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // Use the same sale IDs and import deduplication as Rekap Farmasi.
    tx.query(r#"CREATE OR REPLACE VIEW consumer_pharmacy_sales WITH (security_invoker=true) AS
        SELECT id, identity_id, created_at, consumer_name, medic_user_id, medic_name,
               medic_jabatan, qty_bandage, qty_ifaks, qty_painkiller, price, unit_code
        FROM pharmacy_summary_sales"#)
        .statement()
        .await?;
    Ok(())
}

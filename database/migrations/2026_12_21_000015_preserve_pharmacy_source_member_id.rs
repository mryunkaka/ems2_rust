use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE ems2_pharmacy_sale_links ADD COLUMN source_member_id integer")
        .statement()
        .await?;
    Ok(())
}

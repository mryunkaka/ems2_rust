use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"ALTER TABLE ems2_pharmacy_sale_links
        ADD COLUMN source_snapshot jsonb,
        ADD COLUMN conflict_fields text[] NOT NULL DEFAULT '{}'"#)
        .statement()
        .await?;
    Ok(())
}

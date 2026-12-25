use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"ALTER TABLE ems2_private_record_links
        ADD COLUMN source_hashes jsonb,
        ADD COLUMN conflict_fields text[] NOT NULL DEFAULT '{}'"#)
        .statement()
        .await?;
    Ok(())
}

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE medical_center_source_cache ADD COLUMN is_current boolean NOT NULL DEFAULT true")
        .statement().await?;
    Ok(())
}

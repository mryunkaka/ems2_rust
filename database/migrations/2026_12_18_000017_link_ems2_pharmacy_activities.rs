use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE farmasi_activities ADD COLUMN ems2_source_id bigint UNIQUE")
        .statement().await?;
    Ok(())
}

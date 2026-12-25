use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE medical_record_assistants ADD COLUMN ems2_verified boolean NOT NULL DEFAULT false")
        .statement().await?;
    Ok(())
}

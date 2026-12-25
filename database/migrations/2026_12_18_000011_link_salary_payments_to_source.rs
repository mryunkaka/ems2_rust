use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE salary_payment_audits ADD COLUMN ems2_source_id INTEGER UNIQUE")
        .statement().await?;
    Ok(())
}

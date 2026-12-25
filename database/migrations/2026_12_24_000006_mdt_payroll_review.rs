use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE sales ADD COLUMN IF NOT EXISTS mdt_review boolean NOT NULL DEFAULT false, ADD COLUMN IF NOT EXISTS mdt_reported_name varchar(150)").statement().await?;
    Ok(())
}

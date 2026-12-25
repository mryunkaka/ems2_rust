use laravel::db::AnyTransaction;
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE user_rh ADD COLUMN IF NOT EXISTS profile_photo text").statement().await?;
    Ok(())
}

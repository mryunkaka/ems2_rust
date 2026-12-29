use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE user_rh ADD COLUMN IF NOT EXISTS heli_certificate_disabled boolean NOT NULL DEFAULT false")
        .statement()
        .await?;
    Ok(())
}

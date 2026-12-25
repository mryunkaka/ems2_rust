use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"ALTER TABLE farmasi_online_settings
        ADD COLUMN auto_offline_minutes INTEGER NOT NULL DEFAULT 3"#)
        .statement()
        .await?;

    Ok(())
}

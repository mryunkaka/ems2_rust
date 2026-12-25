use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE login_devices ADD COLUMN device_slot text NOT NULL DEFAULT '', DROP CONSTRAINT login_devices_pkey, ADD PRIMARY KEY (user_id, device_slot), ADD CHECK (device_slot = '' OR (user_id = 5 AND device_slot = token_hash))")
        .statement().await?;
    Ok(())
}

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("CREATE UNIQUE INDEX heli_active_registration_unique ON sertifikat_heli_registrations (user_id, settings_id) WHERE status IN ('registered', 'approved')")
        .statement().await?;
    Ok(())
}

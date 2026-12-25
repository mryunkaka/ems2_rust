use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE farmasi_online_settings ADD COLUMN unit_code varchar(20) NOT NULL DEFAULT 'roxwood'")
        .statement().await?;
    tx.query("ALTER TABLE farmasi_activities ADD COLUMN unit_code varchar(20) NOT NULL DEFAULT 'roxwood'")
        .statement().await?;
    tx.query("UPDATE farmasi_activities a SET unit_code=lower(u.unit_code) FROM user_rh u WHERE u.id=a.medic_user_id AND lower(u.unit_code) IN ('roxwood','alta')")
        .statement().await?;
    tx.query("CREATE INDEX farmasi_activities_unit_created_idx ON farmasi_activities(unit_code,created_at DESC)")
        .statement().await?;
    tx.query("CREATE INDEX farmasi_settings_unit_updated_idx ON farmasi_online_settings(unit_code,updated_at DESC)")
        .statement().await?;
    Ok(())
}

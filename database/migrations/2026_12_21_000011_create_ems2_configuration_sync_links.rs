use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE ems2_configuration_sync_links (
        kind text NOT NULL CHECK (kind IN ('packages','position_promotion_requirements','medical_regulations',
            'restaurant_settings','sertifikat_heli_settings','recruitment_portal_settings','farmasi_online_settings')),
        source_id bigint NOT NULL,
        local_id bigint NOT NULL,
        source_payload jsonb NOT NULL,
        PRIMARY KEY (kind,source_id),
        UNIQUE (kind,local_id)
    )"#).statement().await?;
    Ok(())
}

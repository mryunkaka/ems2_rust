use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE farmasi_activities_archive (
        id bigint PRIMARY KEY,
        activity_type varchar(50) NOT NULL,
        medic_user_id bigint,
        medic_name varchar(255) NOT NULL,
        description text NOT NULL,
        created_at timestamptz,
        unit_code varchar(20) NOT NULL,
        ems2_source_id bigint UNIQUE,
        archived_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
    )"#).statement().await?;
    tx.query("CREATE INDEX farmasi_archive_unit_created_idx ON farmasi_activities_archive(unit_code,created_at DESC)")
        .statement().await?;
    tx.query(r#"CREATE VIEW farmasi_activity_history AS
        SELECT id,activity_type,medic_user_id,medic_name,description,created_at,unit_code,ems2_source_id
        FROM farmasi_activities
        UNION ALL
        SELECT id,activity_type,medic_user_id,medic_name,description,created_at,unit_code,ems2_source_id
        FROM farmasi_activities_archive"#).statement().await?;
    Ok(())
}

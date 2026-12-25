use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE ems2_medical_integration_source_snapshots (
        source_id bigint PRIMARY KEY,
        provider text NOT NULL,
        hospital_code text NOT NULL,
        remote_record_id text NOT NULL,
        source_data jsonb NOT NULL,
        captured_at timestamp with time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
        UNIQUE(provider,hospital_code,remote_record_id)
    )"#).statement().await?;
    Ok(())
}

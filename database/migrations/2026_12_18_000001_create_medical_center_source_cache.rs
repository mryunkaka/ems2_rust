use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE medical_center_source_cache (
        hospital_code text NOT NULL,
        remote_record_id text NOT NULL,
        record_code text NOT NULL,
        patient_name text NOT NULL,
        event_at timestamp,
        data jsonb NOT NULL,
        captured_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
        PRIMARY KEY (hospital_code, remote_record_id)
    )"#).statement().await?;
    tx.query("CREATE INDEX medical_center_source_cache_event ON medical_center_source_cache (hospital_code,event_at DESC)")
        .statement().await?;
    Ok(())
}

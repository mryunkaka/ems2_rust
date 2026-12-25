use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE ems2_clinical_sync_baselines (
        medical_record_id integer PRIMARY KEY REFERENCES medical_records(id) ON DELETE CASCADE,
        source_fields jsonb NOT NULL,
        divergent_fields jsonb NOT NULL DEFAULT '[]'::jsonb,
        checked_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
    )"#).statement().await?;
    tx.query(r#"CREATE TABLE ems2_clinical_sync_audits (
        id bigserial PRIMARY KEY,
        medical_record_id integer NOT NULL,
        changed_fields jsonb NOT NULL,
        divergent_fields jsonb NOT NULL,
        checked_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
    )"#).statement().await?;
    Ok(())
}

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE medical_record_source_snapshots (
        unit_code text NOT NULL,
        source_id integer NOT NULL,
        record_code text NOT NULL,
        source_created_at timestamp NOT NULL,
        data jsonb NOT NULL,
        captured_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
        PRIMARY KEY (unit_code, source_id)
    )"#).statement().await?;
    tx.query("CREATE INDEX medical_record_source_snapshots_date ON medical_record_source_snapshots (unit_code, source_created_at DESC)")
        .statement().await?;
    Ok(())
}

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE specialist_operation_snapshots (
        unit_code text PRIMARY KEY,
        summary_rows jsonb NOT NULL,
        detail_rows jsonb NOT NULL,
        captured_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
    )"#).statement().await?;
    Ok(())
}

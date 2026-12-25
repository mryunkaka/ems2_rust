use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE training_group_source_snapshots (
        unit_code text NOT NULL,
        batch integer NOT NULL CHECK (batch BETWEEN 1 AND 26),
        data jsonb NOT NULL,
        captured_at timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP,
        PRIMARY KEY (unit_code, batch)
    )"#).statement().await?;
    Ok(())
}

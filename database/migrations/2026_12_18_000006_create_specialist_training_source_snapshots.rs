use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE specialist_training_records ADD COLUMN origin text NOT NULL DEFAULT 'legacy' CHECK (origin IN ('legacy','rust'))")
        .statement().await?;
    tx.query("ALTER TABLE specialist_training_records ALTER COLUMN origin SET DEFAULT 'rust'")
        .statement().await?;
    tx.query(r#"CREATE TABLE specialist_training_source_snapshots (
        training_code text PRIMARY KEY,
        unit_code text NOT NULL,
        user_name text NOT NULL,
        position text,
        training_name text NOT NULL,
        provider_name text,
        category text NOT NULL,
        certificate_number text,
        start_date date NOT NULL,
        end_date date,
        status text NOT NULL,
        notes text,
        captured_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
    )"#).statement().await?;
    tx.query("CREATE INDEX specialist_training_source_unit_date ON specialist_training_source_snapshots (unit_code,start_date DESC)")
        .statement().await?;
    Ok(())
}

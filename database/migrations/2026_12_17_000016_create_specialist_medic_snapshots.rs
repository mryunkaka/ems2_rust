use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE specialist_medic_snapshots (
        unit_code text NOT NULL,
        source_row integer NOT NULL,
        full_name text NOT NULL,
        citizen_id text,
        phone text,
        gender text,
        position text NOT NULL,
        batch integer,
        status text NOT NULL,
        joined date,
        tenure integer,
        documents text NOT NULL DEFAULT '',
        captured_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
        PRIMARY KEY (unit_code, source_row)
    )"#).statement().await?;
    Ok(())
}

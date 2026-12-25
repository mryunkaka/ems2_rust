use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("CREATE TABLE ems2_forensic_medics_snapshots (
        source_id integer PRIMARY KEY,
        local_id integer NOT NULL UNIQUE REFERENCES user_rh(id) ON DELETE CASCADE,
        source_fields jsonb NOT NULL,
        local_fields jsonb NOT NULL,
        captured_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
    )").statement().await?;
    Ok(())
}

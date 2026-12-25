use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE ems2_roster_positions ALTER COLUMN baseline_dump_sha256 DROP NOT NULL")
        .statement().await?;
    tx.query("CREATE TABLE ems2_roster_employment (
        source_id integer PRIMARY KEY,
        local_id integer NOT NULL UNIQUE REFERENCES user_rh(id) ON DELETE CASCADE,
        source_payload jsonb NOT NULL,
        baseline_dump_sha256 text,
        captured_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
    )").statement().await?;
    Ok(())
}

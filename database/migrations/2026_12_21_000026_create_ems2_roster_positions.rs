use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("CREATE TABLE ems2_roster_positions (
        source_id integer PRIMARY KEY,
        local_id integer NOT NULL UNIQUE REFERENCES user_rh(id) ON DELETE CASCADE,
        source_position text,
        source_updated_at timestamp,
        baseline_dump_sha256 text NOT NULL,
        captured_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
    )").statement().await?;
    Ok(())
}

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("CREATE TABLE ems2_roster_leave_states (
        source_id integer PRIMARY KEY,
        local_id integer NOT NULL UNIQUE REFERENCES user_rh(id) ON DELETE CASCADE,
        source_payload jsonb NOT NULL,
        baseline_dump_sha256 text,
        captured_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
    )").statement().await?;
    Ok(())
}

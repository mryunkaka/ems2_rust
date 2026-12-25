use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE ems2_leave_sync_links (
        kind text NOT NULL CHECK (kind IN ('cuti_requests','resign_requests')),
        source_id integer NOT NULL,
        local_id integer NOT NULL,
        source_payload jsonb NOT NULL,
        local_payload jsonb NOT NULL,
        checked_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
        PRIMARY KEY (kind, source_id),
        UNIQUE (kind, local_id)
    )"#).statement().await?;
    Ok(())
}

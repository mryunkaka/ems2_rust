use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE ems2_inbox_quarantine (
        source_id bigint PRIMARY KEY,
        source_user_id bigint NOT NULL,
        identity_digest text NOT NULL,
        reason text NOT NULL,
        title text,
        message text,
        type text,
        is_read smallint,
        created_at timestamp,
        resolved_at timestamptz,
        captured_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
    )"#).statement().await?;
    Ok(())
}

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE ems2_roxy_conversation_imports (
        source_id integer PRIMARY KEY,
        conversation_id integer UNIQUE REFERENCES bot_conversations(id) ON DELETE SET NULL,
        imported_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
    )"#).statement().await?;
    Ok(())
}

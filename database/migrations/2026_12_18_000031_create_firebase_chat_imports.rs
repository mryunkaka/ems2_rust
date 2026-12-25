use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(
        r#"CREATE TABLE firebase_chat_imports (
            source_key text PRIMARY KEY,
            message_id bigint UNIQUE REFERENCES live_chat_messages(id) ON DELETE SET NULL,
            imported_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
    )
    .statement()
    .await?;
    Ok(())
}

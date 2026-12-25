use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(
        r#"CREATE TABLE live_chat_presence (
        user_id bigint PRIMARY KEY REFERENCES user_rh(id) ON DELETE CASCADE,
        page_path text NOT NULL,
        last_seen_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
    )"#,
    )
    .statement()
    .await?;
    Ok(())
}

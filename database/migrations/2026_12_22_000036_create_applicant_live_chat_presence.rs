use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(
        r#"CREATE TABLE applicant_live_chat_presence (
            session_hash varchar(64) PRIMARY KEY,
            name text NOT NULL,
            last_seen_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
        )"#,
    )
    .statement()
    .await?;
    Ok(())
}

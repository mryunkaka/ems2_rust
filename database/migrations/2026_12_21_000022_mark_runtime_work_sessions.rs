use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE user_farmasi_sessions ADD COLUMN runtime_created BOOLEAN NOT NULL DEFAULT FALSE")
        .statement()
        .await?;
    tx.query("CREATE INDEX user_farmasi_sessions_runtime_user_start ON user_farmasi_sessions (user_id, session_start) WHERE runtime_created")
        .statement()
        .await?;
    Ok(())
}

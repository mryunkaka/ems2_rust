use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE login_attempt_limits (
            key_hash text PRIMARY KEY,
            attempts bigint[] NOT NULL,
            blocked_until bigint NOT NULL DEFAULT 0,
            expires_at bigint NOT NULL
        )",
    )
    .statement()
    .await?;
    tx.query("CREATE INDEX login_attempt_limits_expiry ON login_attempt_limits(expires_at)")
        .statement()
        .await?;
    Ok(())
}

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("CREATE TABLE ems2_inbox_imports (source_id bigint PRIMARY KEY, inbox_id integer UNIQUE REFERENCES user_inbox(id) ON DELETE SET NULL, imported_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP)")
        .statement().await?;
    Ok(())
}

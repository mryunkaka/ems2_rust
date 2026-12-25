use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE ems2_announcement_sync_links (
        source_id integer PRIMARY KEY,
        local_id integer NOT NULL UNIQUE,
        source_payload jsonb NOT NULL,
        local_payload jsonb NOT NULL,
        source_present boolean NOT NULL DEFAULT true
    )"#).statement().await?;
    Ok(())
}

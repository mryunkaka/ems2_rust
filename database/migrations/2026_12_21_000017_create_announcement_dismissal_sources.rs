use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE ems2_announcement_dismissal_sources (
        source_id integer PRIMARY KEY,
        source_announcement_id integer NOT NULL,
        source_user_id integer NOT NULL,
        local_user_id integer,
        dismissed_at timestamp without time zone NOT NULL
    )"#).statement().await?;
    Ok(())
}

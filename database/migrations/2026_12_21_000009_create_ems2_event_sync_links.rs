use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE ems2_event_sync_links (
        kind text NOT NULL CHECK (kind IN ('events','event_participants','event_groups','event_group_members','event_registration_history')),
        source_id integer NOT NULL,
        local_id integer NOT NULL,
        source_payload jsonb NOT NULL,
        local_payload jsonb NOT NULL,
        PRIMARY KEY (kind, source_id),
        UNIQUE (kind, local_id)
    )"#).statement().await?;
    Ok(())
}

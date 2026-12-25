use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE ems2_cooperation_input_source_links (
        source_id bigint PRIMARY KEY,
        input_id bigint UNIQUE REFERENCES general_affair_cooperation_inputs(id) ON DELETE SET NULL,
        source_snapshot jsonb,
        conflict_fields text[] NOT NULL DEFAULT '{}',
        source_deleted boolean NOT NULL DEFAULT false,
        synced_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
    )"#).statement().await?;
    tx.query(r#"INSERT INTO ems2_cooperation_input_source_links (source_id,input_id)
        SELECT source_id,id FROM general_affair_cooperation_inputs WHERE source_id IS NOT NULL"#)
        .statement().await?;
    Ok(())
}

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE ems2_private_record_links (
        source_id integer PRIMARY KEY,
        local_record_id integer UNIQUE REFERENCES medical_records(id) ON DELETE SET NULL,
        created_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
    )"#)
    .statement()
    .await?;
    Ok(())
}

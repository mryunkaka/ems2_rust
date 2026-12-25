use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE ems2_pharmacy_sale_links (
        source_id integer PRIMARY KEY,
        tx_hash text NOT NULL UNIQUE,
        local_sale_id integer UNIQUE REFERENCES sales(id) ON DELETE SET NULL,
        linked_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
    )"#).statement().await?;
    Ok(())
}

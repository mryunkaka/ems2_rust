use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE ems2_medical_service_links (
        source_id integer PRIMARY KEY,
        local_sale_id integer UNIQUE REFERENCES ems_sales(id) ON DELETE SET NULL,
        source_snapshot jsonb NOT NULL,
        source_deleted boolean NOT NULL DEFAULT false,
        conflict_fields text[] NOT NULL DEFAULT '{}'
    )"#).statement().await?;
    tx.query(r#"CREATE VIEW visible_ems_sales AS
        SELECT s.* FROM ems_sales s WHERE NOT EXISTS (
            SELECT 1 FROM ems2_medical_service_links l WHERE l.local_sale_id=s.id AND l.source_deleted
        )"#).statement().await?;
    Ok(())
}

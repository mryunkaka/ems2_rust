use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE sales ADD COLUMN audit_origin text NOT NULL DEFAULT 'legacy' CHECK (audit_origin IN ('legacy','rust'))")
        .statement().await?;
    tx.query("ALTER TABLE sales ALTER COLUMN audit_origin SET DEFAULT 'rust'")
        .statement().await?;
    tx.query(r#"CREATE TABLE ems2_pharmacy_audit_sales (
        source_id integer PRIMARY KEY,
        tx_hash text NOT NULL UNIQUE,
        unit_code text NOT NULL,
        source_medic_id integer,
        local_medic_id integer REFERENCES user_rh(id) ON DELETE SET NULL,
        medic_name text NOT NULL,
        consumer_name text NOT NULL,
        package_name text NOT NULL,
        price integer NOT NULL,
        created_at timestamp NOT NULL,
        captured_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
    )"#).statement().await?;
    tx.query("CREATE INDEX ems2_pharmacy_audit_sales_unit_date ON ems2_pharmacy_audit_sales (unit_code,created_at,source_medic_id)")
        .statement().await?;
    Ok(())
}

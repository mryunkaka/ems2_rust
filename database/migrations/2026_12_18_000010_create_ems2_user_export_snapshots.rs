use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE ems2_user_export_snapshots (
      source_id integer PRIMARY KEY, unit_code text NOT NULL, payload jsonb NOT NULL,
      captured_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
    )"#).statement().await?;
    tx.query("CREATE INDEX ems2_user_export_snapshots_unit ON ems2_user_export_snapshots(unit_code)")
        .statement().await?;
    Ok(())
}

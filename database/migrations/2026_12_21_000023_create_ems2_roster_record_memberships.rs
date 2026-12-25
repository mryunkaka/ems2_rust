use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("CREATE TABLE ems2_roster_record_memberships (
        source_id integer PRIMARY KEY,
        record_code text NOT NULL UNIQUE,
        captured_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
    )")
    .statement()
    .await?;
    Ok(())
}

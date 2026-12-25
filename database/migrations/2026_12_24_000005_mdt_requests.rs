use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE IF NOT EXISTS pharmacy_mdt_requests (
        citizen_id varchar(20) PRIMARY KEY,
        requested_by bigint NOT NULL,
        requested_at timestamptz NOT NULL DEFAULT NOW(),
        claimed_at timestamptz
    )"#).statement().await?;
    Ok(())
}

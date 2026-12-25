use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("CREATE TABLE ems2_roster_archives (
        kind text NOT NULL CHECK (kind IN ('leave','discipline')),
        local_id bigint NOT NULL,
        source_code text NOT NULL,
        local_fingerprint text NOT NULL,
        dump_sha256 text NOT NULL,
        captured_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
        PRIMARY KEY (kind,local_id)
    )").statement().await?;
    Ok(())
}

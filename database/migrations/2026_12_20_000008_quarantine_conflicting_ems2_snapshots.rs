use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE medical_record_source_snapshots ADD COLUMN identity_conflict boolean NOT NULL DEFAULT false")
        .statement().await?;
    tx.query(r#"CREATE TABLE ems2_snapshot_visibility_audits (
        id bigserial PRIMARY KEY,
        unit_code text NOT NULL,
        source_id bigint NOT NULL,
        quarantined boolean NOT NULL,
        reason text NOT NULL,
        changed_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
    )"#).statement().await?;
    Ok(())
}

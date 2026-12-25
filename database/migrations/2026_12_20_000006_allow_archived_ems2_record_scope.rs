use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE medical_records DROP CONSTRAINT medical_records_visibility_scope_check")
        .statement().await?;
    tx.query(r#"ALTER TABLE medical_records ADD CONSTRAINT medical_records_visibility_scope_check
        CHECK (visibility_scope IN ('standard','forensic_private','source_archived')
          AND (visibility_scope <> 'source_archived' OR source_provider IS NOT DISTINCT FROM 'ems2'))"#)
        .statement().await?;
    tx.query(r#"CREATE TABLE ems2_record_visibility_audits (
        id bigserial PRIMARY KEY, medical_record_id bigint NOT NULL, source_id text NOT NULL,
        unit_code text NOT NULL, previous_scope text NOT NULL, new_scope text NOT NULL,
        reason text NOT NULL, changed_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP
    )"#).statement().await?;
    Ok(())
}

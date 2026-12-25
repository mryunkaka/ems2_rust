use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE ems2_record_baseline_links (
        medical_record_id bigint PRIMARY KEY REFERENCES medical_records(id) ON DELETE CASCADE,
        unit_code text NOT NULL,
        source_id bigint NOT NULL,
        linked_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
        UNIQUE (unit_code, source_id),
        FOREIGN KEY (unit_code, source_id) REFERENCES ems2_standard_record_imports(unit_code, source_id)
    )"#).statement().await?;
    tx.query("ALTER TABLE medical_records DROP CONSTRAINT medical_records_visibility_scope_check")
        .statement().await?;
    tx.query(r#"ALTER TABLE medical_records ADD CONSTRAINT medical_records_visibility_scope_check
        CHECK (visibility_scope IN ('standard','forensic_private','source_archived')
          AND (visibility_scope <> 'source_archived' OR source_provider IS NULL OR source_provider = 'ems2'))"#)
        .statement().await?;
    Ok(())
}

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE ems2_standard_record_imports (
        unit_code text NOT NULL,
        source_id integer NOT NULL,
        record_code text NOT NULL,
        disposition text NOT NULL CHECK (disposition IN ('baseline','existing','imported')),
        recorded_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
        PRIMARY KEY (unit_code,source_id)
    )"#).statement().await?;
    tx.query(r#"INSERT INTO ems2_standard_record_imports (unit_code,source_id,record_code,disposition)
        SELECT unit_code,source_id,record_code,'baseline' FROM medical_record_source_snapshots"#)
        .statement().await?;
    Ok(())
}

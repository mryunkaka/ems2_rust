use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE ems2_dump_assistant_archive (
        source_link_id integer PRIMARY KEY,
        source_record_id integer NOT NULL,
        source_user_id integer NOT NULL,
        medical_record_id integer REFERENCES medical_records(id) ON DELETE SET NULL,
        full_name text NOT NULL,
        citizen_id text,
        unit_code text,
        sort_order integer NOT NULL,
        source_created_at timestamp,
        imported_at timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP
    )"#).statement().await?;
    tx.query("CREATE INDEX ems2_dump_assistant_archive_record ON ems2_dump_assistant_archive (medical_record_id, sort_order)")
        .statement().await?;
    Ok(())
}

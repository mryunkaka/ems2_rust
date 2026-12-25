use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE ems2_medical_center_mirror_links (
        hospital_code text NOT NULL,
        remote_record_id text NOT NULL,
        source_medical_record_id integer NOT NULL,
        medical_record_id integer NOT NULL UNIQUE REFERENCES medical_records(id) ON DELETE CASCADE,
        source_record_code text NOT NULL,
        verified_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
        PRIMARY KEY (hospital_code, remote_record_id),
        UNIQUE (hospital_code, source_medical_record_id)
    )"#).statement().await?;
    Ok(())
}

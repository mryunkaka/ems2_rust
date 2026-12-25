use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE ems2_dump_assistant_archive ADD COLUMN record_identity_hash text")
        .statement().await?;
    tx.query(r#"UPDATE ems2_dump_assistant_archive a SET record_identity_hash =
        encode(sha256(convert_to(jsonb_build_array(r.record_code,r.patient_name,r.patient_citizen_id)::text,'UTF8')),'hex')
        FROM medical_records r WHERE r.id=a.medical_record_id"#).statement().await?;
    Ok(())
}

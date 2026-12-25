use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE ems2_dump_assistant_archive ADD COLUMN record_scope text NOT NULL DEFAULT 'standard' CHECK (record_scope IN ('standard','forensic_private'))")
        .statement().await?;
    tx.query("UPDATE ems2_dump_assistant_archive a SET record_scope=r.visibility_scope FROM medical_records r WHERE r.id=a.medical_record_id AND r.visibility_scope='forensic_private'")
        .statement().await?;
    Ok(())
}

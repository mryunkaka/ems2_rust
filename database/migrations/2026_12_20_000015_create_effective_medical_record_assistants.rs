use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE VIEW effective_medical_record_assistants AS
      SELECT a.medical_record_id,a.assistant_user_id,a.sort_order
      FROM medical_record_assistants a
      UNION ALL
      SELECT r.id,r.assistant_id,1
      FROM medical_records r
      JOIN user_rh u ON u.id=r.assistant_id
      WHERE r.assistant_id IS NOT NULL
        AND NOT EXISTS (SELECT 1 FROM medical_record_assistants a WHERE a.medical_record_id=r.id)
        AND NOT EXISTS (SELECT 1 FROM medical_record_unlinked_assistants a WHERE a.medical_record_id=r.id)"#)
        .statement().await?;
    Ok(())
}

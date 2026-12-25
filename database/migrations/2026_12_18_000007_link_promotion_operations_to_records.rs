use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE position_promotion_request_operations ADD COLUMN medical_record_id integer REFERENCES medical_records(id) ON DELETE SET NULL")
        .statement().await?;
    tx.query("CREATE INDEX promotion_operations_medical_record ON position_promotion_request_operations(medical_record_id)")
        .statement().await?;
    Ok(())
}

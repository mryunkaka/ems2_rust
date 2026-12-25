use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE medical_record_unlinked_assistants ADD COLUMN resolved_user_id integer REFERENCES user_rh(id) ON DELETE SET NULL")
        .statement().await?;
    Ok(())
}

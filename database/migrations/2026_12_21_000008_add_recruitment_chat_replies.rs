use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE recruitment_chat_messages ADD COLUMN reply_to_id bigint REFERENCES recruitment_chat_messages(id) ON DELETE SET NULL")
        .statement()
        .await?;
    Ok(())
}

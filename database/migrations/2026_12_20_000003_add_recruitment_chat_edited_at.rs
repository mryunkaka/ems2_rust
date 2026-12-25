use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE recruitment_chat_messages ADD COLUMN edited_at timestamptz")
        .statement()
        .await?;
    tx.query("ALTER TABLE recruitment_chat_messages ADD COLUMN is_staff boolean NOT NULL DEFAULT false")
        .statement()
        .await?;
    tx.query("UPDATE recruitment_chat_messages SET is_staff=true WHERE user_id IS NOT NULL")
        .statement()
        .await?;
    Ok(())
}

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE live_chat_messages ADD COLUMN applicant_session_hash varchar(64), ADD COLUMN public_room boolean NOT NULL DEFAULT false")
        .statement().await?;
    Ok(())
}

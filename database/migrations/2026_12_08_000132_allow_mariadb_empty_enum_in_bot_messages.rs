use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"ALTER TABLE "bot_messages" DROP CONSTRAINT "bot_messages_answer_source_check";"#)
        .statement()
        .await?;

    tx.query(r#"ALTER TABLE "bot_messages" ADD CONSTRAINT "bot_messages_answer_source_check" CHECK ("answer_source" IN ('', 'knowledge_base', 'learned_correction', 'free_model', 'gemini_personal', 'global_provider'));"#)
        .statement()
        .await?;

    Ok(())
}

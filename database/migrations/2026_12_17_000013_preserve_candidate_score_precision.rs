use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE ai_test_results ALTER COLUMN score_total TYPE numeric(7,2) USING score_total::numeric(7,2)")
        .statement()
        .await?;
    Ok(())
}

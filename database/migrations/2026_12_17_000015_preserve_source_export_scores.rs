use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE candidate_source_exports ADD COLUMN interview_score numeric, ADD COLUMN confidence_label text, ADD COLUMN combined_score numeric")
        .statement().await?;
    Ok(())
}

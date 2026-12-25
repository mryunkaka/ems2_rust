use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE specialist_operation_snapshots ADD COLUMN summary_ids jsonb NOT NULL DEFAULT '[]', ADD COLUMN detail_user_ids jsonb NOT NULL DEFAULT '[]', ADD COLUMN local_record_ids jsonb NOT NULL DEFAULT '[]'")
        .statement().await?;
    Ok(())
}

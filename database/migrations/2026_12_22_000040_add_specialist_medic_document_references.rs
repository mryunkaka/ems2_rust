use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE specialist_medic_snapshots ADD COLUMN document_references jsonb NOT NULL DEFAULT '[]'::jsonb")
        .statement()
        .await?;
    Ok(())
}

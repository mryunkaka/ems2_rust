use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE "ems_deploy_migrations" (
    "migration_id" varchar(255) NOT NULL,
    "sha256" char(64) NOT NULL,
    "status" varchar(16) NOT NULL DEFAULT 'applied',
    "applied_at" TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT CURRENT_TIMESTAMP
);"#)
        .statement()
        .await?;

    tx.query(r#"ALTER TABLE "ems_deploy_migrations" ADD PRIMARY KEY ("migration_id");"#)
        .statement()
        .await?;

    Ok(())
}

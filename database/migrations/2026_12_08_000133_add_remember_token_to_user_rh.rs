use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"ALTER TABLE "user_rh" ADD COLUMN "remember_token" varchar(100) DEFAULT NULL;"#)
        .statement()
        .await?;

    Ok(())
}

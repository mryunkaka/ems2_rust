use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE "ocr_api_key_bootstrap" (
    "id" SMALLINT NOT NULL CHECK ("id" BETWEEN 0 AND 255),
    "legacy_imported" SMALLINT NOT NULL DEFAULT 0 CHECK ("legacy_imported" BETWEEN -128 AND 127)
);"#)
        .statement()
        .await?;

    tx.query(r#"ALTER TABLE "ocr_api_key_bootstrap" ADD PRIMARY KEY ("id");"#)
        .statement()
        .await?;

    Ok(())
}

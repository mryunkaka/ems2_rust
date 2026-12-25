use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE "ocr_api_key_rotation" (
    "id" SMALLINT NOT NULL CHECK ("id" BETWEEN 0 AND 255),
    "next_key_id" BIGINT DEFAULT NULL CHECK ("next_key_id" >= 0)
);"#)
        .statement()
        .await?;

    tx.query(r#"ALTER TABLE "ocr_api_key_rotation" ADD PRIMARY KEY ("id");"#)
        .statement()
        .await?;

    Ok(())
}

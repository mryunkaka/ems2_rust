use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE "ai_surgery_generation_provider_slots" (
    "slot_id" SMALLINT NOT NULL CHECK ("slot_id" BETWEEN 0 AND 255),
    "job_id" BIGINT DEFAULT NULL CHECK ("job_id" >= 0),
    "lock_token" char(36) DEFAULT NULL,
    "expires_at" TIMESTAMP WITHOUT TIME ZONE DEFAULT NULL
);"#)
        .statement()
        .await?;

    tx.query(r#"ALTER TABLE "ai_surgery_generation_provider_slots" ADD PRIMARY KEY ("slot_id");"#)
        .statement()
        .await?;

    tx.query(r#"CREATE INDEX "emsidx_90543d5ec174214d667ee066" ON "ai_surgery_generation_provider_slots" ("expires_at");"#)
        .statement()
        .await?;

    Ok(())
}

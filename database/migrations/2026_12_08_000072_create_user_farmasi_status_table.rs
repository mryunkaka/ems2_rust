use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE "user_farmasi_status" (
    "user_id" INTEGER NOT NULL,
    "status" TEXT CHECK ("status" IN ('online','offline')) NOT NULL DEFAULT 'offline',
    "last_activity_at" TIMESTAMP WITHOUT TIME ZONE NOT NULL,
    "last_confirm_at" TIMESTAMP WITHOUT TIME ZONE DEFAULT NULL,
    "auto_offline_at" TIMESTAMP WITHOUT TIME ZONE DEFAULT NULL,
    "created_at" TIMESTAMP WITHOUT TIME ZONE DEFAULT CURRENT_TIMESTAMP,
    "updated_at" TIMESTAMP WITHOUT TIME ZONE DEFAULT CURRENT_TIMESTAMP,
    "current_session_number" INTEGER DEFAULT 0
);"#)
        .statement()
        .await?;

    tx.query(r#"ALTER TABLE "user_farmasi_status" ADD PRIMARY KEY ("user_id");"#)
        .statement()
        .await?;

    tx.query(r#"CREATE INDEX "emsidx_e0a64fc271b6b34049efb249" ON "user_farmasi_status" ("status");"#)
        .statement()
        .await?;

    tx.query(r#"CREATE INDEX "emsidx_39491d0b51f6de718d45021d" ON "user_farmasi_status" ("last_activity_at");"#)
        .statement()
        .await?;

    tx.query(r#"COMMENT ON COLUMN "user_farmasi_status"."current_session_number" IS 'Nomor sesi aktif saat ini';"#)
        .statement()
        .await?;

    tx.query(r#"CREATE FUNCTION "ems_touch_user_farmasi_status"() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN NEW."updated_at" := CURRENT_TIMESTAMP; RETURN NEW; END; $$;"#)
        .statement()
        .await?;

    tx.query(r#"CREATE TRIGGER "ems_touch_user_farmasi_status_trigger" BEFORE UPDATE ON "user_farmasi_status" FOR EACH ROW EXECUTE FUNCTION "ems_touch_user_farmasi_status"();"#)
        .statement()
        .await?;

    Ok(())
}

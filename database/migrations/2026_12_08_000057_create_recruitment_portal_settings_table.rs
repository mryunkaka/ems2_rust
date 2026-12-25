use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE "recruitment_portal_settings" (
    "id" SMALLINT NOT NULL CHECK ("id" BETWEEN 0 AND 255),
    "track" varchar(30) NOT NULL DEFAULT 'medical_candidate',
    "is_open" SMALLINT NOT NULL DEFAULT 1 CHECK ("is_open" BETWEEN -128 AND 127),
    "closed_message" text DEFAULT NULL,
    "current_batch" INTEGER NOT NULL DEFAULT 1,
    "updated_by_user_id" INTEGER DEFAULT NULL,
    "created_at" TIMESTAMP WITHOUT TIME ZONE NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "updated_at" TIMESTAMP WITHOUT TIME ZONE NOT NULL DEFAULT CURRENT_TIMESTAMP
);"#)
        .statement()
        .await?;

    tx.query(r#"ALTER TABLE "recruitment_portal_settings" ADD PRIMARY KEY ("id");"#)
        .statement()
        .await?;

    tx.query(r#"CREATE UNIQUE INDEX "emsidx_d5cc8779a87ae4dadfd6b853" ON "recruitment_portal_settings" ("track");"#)
        .statement()
        .await?;

    tx.query(r#"CREATE FUNCTION "ems_touch_recruitment_portal_settings"() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN NEW."updated_at" := CURRENT_TIMESTAMP; RETURN NEW; END; $$;"#)
        .statement()
        .await?;

    tx.query(r#"CREATE TRIGGER "ems_touch_recruitment_portal_settings_trigger" BEFORE UPDATE ON "recruitment_portal_settings" FOR EACH ROW EXECUTE FUNCTION "ems_touch_recruitment_portal_settings"();"#)
        .statement()
        .await?;

    Ok(())
}

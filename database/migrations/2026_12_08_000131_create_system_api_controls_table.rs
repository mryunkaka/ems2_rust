use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE "system_api_controls" (
    "control_key" varchar(64) NOT NULL,
    "is_enabled" SMALLINT NOT NULL DEFAULT 1 CHECK ("is_enabled" BETWEEN -128 AND 127),
    "updated_by" INTEGER DEFAULT NULL,
    "updated_at" TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT CURRENT_TIMESTAMP
);"#)
        .statement()
        .await?;

    tx.query(r#"ALTER TABLE "system_api_controls" ADD PRIMARY KEY ("control_key");"#)
        .statement()
        .await?;

    tx.query(r#"CREATE FUNCTION "ems_touch_system_api_controls"() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN NEW."updated_at" := CURRENT_TIMESTAMP; RETURN NEW; END; $$;"#)
        .statement()
        .await?;

    tx.query(r#"CREATE TRIGGER "ems_touch_system_api_controls_trigger" BEFORE UPDATE ON "system_api_controls" FOR EACH ROW EXECUTE FUNCTION "ems_touch_system_api_controls"();"#)
        .statement()
        .await?;

    Ok(())
}

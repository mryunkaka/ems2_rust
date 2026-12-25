use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE "training_user_availability" (
    "user_id" INTEGER NOT NULL,
    "status" TEXT CHECK ("status" IN ('online','offline')) NOT NULL DEFAULT 'offline',
    "last_activity_at" TIMESTAMP WITHOUT TIME ZONE DEFAULT NULL,
    "last_confirm_at" TIMESTAMP WITHOUT TIME ZONE DEFAULT NULL,
    "current_session_number" INTEGER NOT NULL DEFAULT 0,
    "created_at" TIMESTAMP WITHOUT TIME ZONE NOT NULL DEFAULT CURRENT_TIMESTAMP,
    "updated_at" TIMESTAMP WITHOUT TIME ZONE NOT NULL DEFAULT CURRENT_TIMESTAMP
);"#)
        .statement()
        .await?;

    tx.query(r#"ALTER TABLE "training_user_availability" ADD PRIMARY KEY ("user_id");"#)
        .statement()
        .await?;

    tx.query(r#"ALTER TABLE "training_user_availability" ADD CONSTRAINT "fk_training_user_availability_user" FOREIGN KEY ("user_id") REFERENCES "user_rh" ("id") ON DELETE CASCADE;"#)
        .statement()
        .await?;

    tx.query(r#"CREATE FUNCTION "ems_touch_training_user_availability"() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN NEW."updated_at" := CURRENT_TIMESTAMP; RETURN NEW; END; $$;"#)
        .statement()
        .await?;

    tx.query(r#"CREATE TRIGGER "ems_touch_training_user_availability_trigger" BEFORE UPDATE ON "training_user_availability" FOR EACH ROW EXECUTE FUNCTION "ems_touch_training_user_availability"();"#)
        .statement()
        .await?;

    Ok(())
}

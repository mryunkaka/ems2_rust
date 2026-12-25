use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE OR REPLACE FUNCTION ems_touch_medical_records() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            NEW.updated_at := CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta';
            RETURN NEW;
        END; $$"#)
        .statement()
        .await?;
    Ok(())
}

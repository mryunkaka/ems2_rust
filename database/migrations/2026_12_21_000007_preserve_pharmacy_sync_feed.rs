use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE ems2_pharmacy_audit_sales ADD COLUMN synced_to_sheet smallint NOT NULL DEFAULT 0")
        .statement().await?;
    tx.query(r#"CREATE TABLE pharmacy_sync_ids (
        api_id bigint GENERATED ALWAYS AS IDENTITY (START WITH 2147483648) PRIMARY KEY,
        sale_id integer NOT NULL UNIQUE REFERENCES sales(id) ON DELETE CASCADE
    )"#).statement().await?;
    tx.query(r#"INSERT INTO pharmacy_sync_ids (sale_id)
        SELECT id FROM sales WHERE audit_origin='rust' ORDER BY id"#).statement().await?;
    tx.query(r#"CREATE FUNCTION assign_pharmacy_sync_id() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            IF NEW.audit_origin='rust' THEN
                INSERT INTO pharmacy_sync_ids (sale_id) VALUES (NEW.id) ON CONFLICT (sale_id) DO NOTHING;
            END IF;
            RETURN NEW;
        END $$"#).statement().await?;
    tx.query(r#"CREATE TRIGGER assign_pharmacy_sync_id AFTER INSERT ON sales
        FOR EACH ROW EXECUTE FUNCTION assign_pharmacy_sync_id()"#).statement().await?;
    Ok(())
}

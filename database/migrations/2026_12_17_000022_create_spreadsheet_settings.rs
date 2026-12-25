use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE spreadsheet_settings (
        id SMALLINT PRIMARY KEY CHECK (id=1),
        spreadsheet_id VARCHAR(200) NOT NULL,
        sheet_gid VARCHAR(30) NOT NULL,
        updated_by INTEGER REFERENCES user_rh(id) ON DELETE SET NULL,
        updated_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
    )"#).statement().await?;
    Ok(())
}

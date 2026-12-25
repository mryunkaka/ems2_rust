use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE disciplinary_reduction_settings (
        reduction_type VARCHAR(100) PRIMARY KEY,
        points INTEGER NOT NULL CHECK (points BETWEEN 0 AND 100),
        updated_by INTEGER REFERENCES user_rh(id) ON DELETE SET NULL,
        updated_at TIMESTAMP WITHOUT TIME ZONE NOT NULL DEFAULT CURRENT_TIMESTAMP
    )"#).statement().await?;
    tx.query(r#"INSERT INTO disciplinary_reduction_settings (reduction_type, points) VALUES
        ('social_service',2),('assistant_minor',2),('assistant_major',4),('dpjp_minor',6),('dpjp_major',8)"#)
        .statement().await?;
    Ok(())
}

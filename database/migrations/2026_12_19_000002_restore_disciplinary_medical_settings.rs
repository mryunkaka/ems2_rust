use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE TABLE IF NOT EXISTS disciplinary_medical_reduction_settings (
        reduction_type VARCHAR(40) PRIMARY KEY,
        reduction_points INTEGER NOT NULL DEFAULT 0 CHECK (reduction_points BETWEEN 0 AND 100),
        updated_by INTEGER REFERENCES user_rh(id) ON DELETE SET NULL,
        updated_at TIMESTAMP WITHOUT TIME ZONE NOT NULL DEFAULT CURRENT_TIMESTAMP
    )"#).statement().await?;
    tx.query(r#"CREATE TABLE IF NOT EXISTS disciplinary_medical_reduction_settings_audit (
        id BIGSERIAL PRIMARY KEY,
        reduction_type VARCHAR(40) NOT NULL,
        old_points INTEGER NOT NULL,
        new_points INTEGER NOT NULL,
        changed_by INTEGER REFERENCES user_rh(id) ON DELETE SET NULL,
        changed_at TIMESTAMP WITHOUT TIME ZONE NOT NULL DEFAULT CURRENT_TIMESTAMP
    )"#).statement().await?;
    tx.query(r#"CREATE INDEX IF NOT EXISTS dmrs_audit_type_date
        ON disciplinary_medical_reduction_settings_audit (reduction_type, changed_at)"#).statement().await?;
    tx.query(r#"INSERT INTO disciplinary_medical_reduction_settings
        (reduction_type, reduction_points, updated_by, updated_at)
        SELECT reduction_type, points, updated_by, updated_at FROM disciplinary_reduction_settings
        ON CONFLICT (reduction_type) DO NOTHING"#).statement().await?;
    Ok(())
}

use laravel::db::AnyTransaction;
use laravel::db::sqlx::AssertSqlSafe;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE IF NOT EXISTS forensic_private_access_grants (
            id INT NOT NULL AUTO_INCREMENT,
            medic_user_id INT NOT NULL,
            medic_name_snapshot VARCHAR(150) NULL DEFAULT NULL,
            can_view_all TINYINT(1) NOT NULL DEFAULT 0,
            can_view_own TINYINT(1) NOT NULL DEFAULT 0,
            can_create TINYINT(1) NOT NULL DEFAULT 0,
            can_edit TINYINT(1) NOT NULL DEFAULT 0,
            can_delete TINYINT(1) NOT NULL DEFAULT 0,
            can_view_forensic_medics TINYINT(1) NOT NULL DEFAULT 0,
            can_view_private_patients TINYINT(1) NOT NULL DEFAULT 0,
            can_view_visum_results TINYINT(1) NOT NULL DEFAULT 0,
            can_view_archive TINYINT(1) NOT NULL DEFAULT 0,
            patients_view_all TINYINT(1) NOT NULL DEFAULT 0,
            patients_view_own TINYINT(1) NOT NULL DEFAULT 0,
            patients_create TINYINT(1) NOT NULL DEFAULT 0,
            patients_edit TINYINT(1) NOT NULL DEFAULT 0,
            patients_delete TINYINT(1) NOT NULL DEFAULT 0,
            visum_view_all TINYINT(1) NOT NULL DEFAULT 0,
            visum_view_own TINYINT(1) NOT NULL DEFAULT 0,
            visum_create TINYINT(1) NOT NULL DEFAULT 0,
            visum_edit TINYINT(1) NOT NULL DEFAULT 0,
            visum_delete TINYINT(1) NOT NULL DEFAULT 0,
            archive_view_all TINYINT(1) NOT NULL DEFAULT 0,
            archive_view_own TINYINT(1) NOT NULL DEFAULT 0,
            archive_create TINYINT(1) NOT NULL DEFAULT 0,
            archive_edit TINYINT(1) NOT NULL DEFAULT 0,
            archive_delete TINYINT(1) NOT NULL DEFAULT 0,
            granted_by INT NULL DEFAULT NULL,
            granted_by_name_snapshot VARCHAR(150) NULL DEFAULT NULL,
            created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
            PRIMARY KEY (id),
            UNIQUE KEY uniq_forensic_private_access_medic (medic_user_id)
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci",
    )
    .statement()
    .await?;

    let grant_columns = [
        ("medic_name_snapshot", "VARCHAR(150) NULL DEFAULT NULL"),
        ("can_view_forensic_medics", "TINYINT(1) NOT NULL DEFAULT 0"),
        ("can_view_private_patients", "TINYINT(1) NOT NULL DEFAULT 0"),
        ("can_view_visum_results", "TINYINT(1) NOT NULL DEFAULT 0"),
        ("can_view_archive", "TINYINT(1) NOT NULL DEFAULT 0"),
        ("patients_view_all", "TINYINT(1) NOT NULL DEFAULT 0"),
        ("patients_view_own", "TINYINT(1) NOT NULL DEFAULT 0"),
        ("patients_create", "TINYINT(1) NOT NULL DEFAULT 0"),
        ("patients_edit", "TINYINT(1) NOT NULL DEFAULT 0"),
        ("patients_delete", "TINYINT(1) NOT NULL DEFAULT 0"),
        ("visum_view_all", "TINYINT(1) NOT NULL DEFAULT 0"),
        ("visum_view_own", "TINYINT(1) NOT NULL DEFAULT 0"),
        ("visum_create", "TINYINT(1) NOT NULL DEFAULT 0"),
        ("visum_edit", "TINYINT(1) NOT NULL DEFAULT 0"),
        ("visum_delete", "TINYINT(1) NOT NULL DEFAULT 0"),
        ("archive_view_all", "TINYINT(1) NOT NULL DEFAULT 0"),
        ("archive_view_own", "TINYINT(1) NOT NULL DEFAULT 0"),
        ("archive_create", "TINYINT(1) NOT NULL DEFAULT 0"),
        ("archive_edit", "TINYINT(1) NOT NULL DEFAULT 0"),
        ("archive_delete", "TINYINT(1) NOT NULL DEFAULT 0"),
    ];
    for (column, definition) in grant_columns {
        if !column_exists(tx, "forensic_private_access_grants", column).await? {
            // Column names and definitions only come from the static list above.
            tx.query(AssertSqlSafe(format!(
                "ALTER TABLE forensic_private_access_grants ADD COLUMN `{column}` {definition}"
            )))
                .statement()
                .await?;
        }
    }

    tx.query(
        "CREATE TABLE IF NOT EXISTS forensic_private_record_logs (
            id INT NOT NULL AUTO_INCREMENT,
            medical_record_id INT NOT NULL,
            resource_type VARCHAR(30) NOT NULL DEFAULT 'rekam_medis_private',
            action ENUM('created','viewed','edited','deleted') NOT NULL,
            actor_user_id INT NULL DEFAULT NULL,
            actor_name_snapshot VARCHAR(150) NULL DEFAULT NULL,
            notes VARCHAR(255) NULL DEFAULT NULL,
            created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
            PRIMARY KEY (id),
            KEY idx_forensic_private_logs_record (medical_record_id),
            KEY idx_forensic_private_logs_record_created (medical_record_id, created_at),
            KEY idx_forensic_private_logs_resource (resource_type, medical_record_id)
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci",
    )
    .statement()
    .await?;

    if table_exists(tx, "forensic_private_record_logs").await?
        && !column_exists(tx, "forensic_private_record_logs", "resource_type").await?
    {
        tx.query("ALTER TABLE forensic_private_record_logs ADD COLUMN resource_type VARCHAR(30) NOT NULL DEFAULT 'rekam_medis_private' AFTER medical_record_id")
            .statement()
            .await?;
    }
    if !index_exists(tx, "forensic_private_record_logs", "idx_forensic_private_logs_resource").await? {
        tx.query("ALTER TABLE forensic_private_record_logs ADD KEY idx_forensic_private_logs_resource (resource_type, medical_record_id)")
            .statement()
            .await?;
    }
    if table_exists(tx, "medical_records").await?
        && !column_exists(tx, "medical_records", "visum_letter_file_path").await?
    {
        tx.query("ALTER TABLE medical_records ADD COLUMN visum_letter_file_path VARCHAR(255) NULL DEFAULT NULL AFTER mri_file_path")
            .statement()
            .await?;
    }
    Ok(())
}

async fn table_exists(tx: &mut AnyTransaction<'_>, table: &str) -> laravel::Result<bool> {
    let count: i64 = laravel::db::query!(
        tx,
        "SELECT COUNT(*) FROM information_schema.TABLES WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = {table}"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    Ok(count > 0)
}

async fn column_exists(tx: &mut AnyTransaction<'_>, table: &str, column: &str) -> laravel::Result<bool> {
    let count: i64 = laravel::db::query!(
        tx,
        "SELECT COUNT(*) FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = {table} AND COLUMN_NAME = {column}"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    Ok(count > 0)
}

async fn index_exists(tx: &mut AnyTransaction<'_>, table: &str, index: &str) -> laravel::Result<bool> {
    let count: i64 = laravel::db::query!(
        tx,
        "SELECT COUNT(*) FROM information_schema.STATISTICS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = {table} AND INDEX_NAME = {index}"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    Ok(count > 0)
}

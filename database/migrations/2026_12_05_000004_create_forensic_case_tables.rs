use laravel::db::AnyTransaction;
use laravel::db::sqlx::AssertSqlSafe;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE IF NOT EXISTS forensic_private_patients (
            id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
            case_code VARCHAR(100) NOT NULL,
            patient_name VARCHAR(160) NOT NULL,
            medical_record_no VARCHAR(100) NULL DEFAULT NULL,
            medical_record_id INT NULL DEFAULT NULL,
            identity_number VARCHAR(100) NULL DEFAULT NULL,
            birth_date DATE NULL DEFAULT NULL,
            gender ENUM('male','female','unknown') NOT NULL DEFAULT 'unknown',
            case_type VARCHAR(120) NOT NULL,
            incident_date DATE NOT NULL,
            incident_location VARCHAR(180) NOT NULL,
            confidentiality_level ENUM('restricted','confidential','sealed') NOT NULL DEFAULT 'confidential',
            status ENUM('draft','active','closed','archived') NOT NULL DEFAULT 'draft',
            notes TEXT NULL,
            created_by INT NOT NULL,
            updated_by INT NULL DEFAULT NULL,
            created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
            PRIMARY KEY (id),
            UNIQUE KEY uniq_forensic_private_patients_code (case_code),
            KEY idx_forensic_private_patients_incident_date (incident_date),
            KEY idx_forensic_private_patients_status (status),
            KEY idx_forensic_private_patients_confidentiality (confidentiality_level),
            KEY idx_forensic_private_patients_medical_record (medical_record_id)
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE TABLE IF NOT EXISTS forensic_visum_results (
            id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
            visum_code VARCHAR(100) NOT NULL,
            private_patient_id BIGINT UNSIGNED NOT NULL,
            examination_date DATE NOT NULL,
            doctor_user_id INT NOT NULL,
            requesting_party VARCHAR(180) NOT NULL,
            finding_summary TEXT NOT NULL,
            conclusion_text TEXT NULL,
            recommendation_text TEXT NULL,
            status ENUM('draft','issued','revised','archived') NOT NULL DEFAULT 'draft',
            created_by INT NOT NULL,
            updated_by INT NULL DEFAULT NULL,
            created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
            PRIMARY KEY (id),
            UNIQUE KEY uniq_forensic_visum_results_code (visum_code),
            KEY idx_forensic_visum_results_case (private_patient_id),
            KEY idx_forensic_visum_results_exam_date (examination_date),
            KEY idx_forensic_visum_results_status (status)
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE TABLE IF NOT EXISTS forensic_archives (
            id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,
            archive_code VARCHAR(100) NOT NULL,
            private_patient_id BIGINT UNSIGNED NULL DEFAULT NULL,
            visum_result_id BIGINT UNSIGNED NULL DEFAULT NULL,
            archive_title VARCHAR(180) NOT NULL,
            document_type VARCHAR(100) NOT NULL,
            retention_until DATE NULL DEFAULT NULL,
            status ENUM('stored','sealed','released') NOT NULL DEFAULT 'stored',
            notes TEXT NULL,
            created_by INT NOT NULL,
            updated_by INT NULL DEFAULT NULL,
            created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
            PRIMARY KEY (id),
            UNIQUE KEY uniq_forensic_archives_code (archive_code),
            KEY idx_forensic_archives_case (private_patient_id),
            KEY idx_forensic_archives_visum (visum_result_id),
            KEY idx_forensic_archives_status (status)
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci",
    )
    .statement()
    .await?;

    if table_exists(tx, "user_rh").await? {
        add_foreign_key(tx, "forensic_private_patients", "fk_forensic_private_patients_created_by", "created_by", "user_rh", "id", "RESTRICT").await?;
        add_foreign_key(tx, "forensic_private_patients", "fk_forensic_private_patients_updated_by", "updated_by", "user_rh", "id", "SET NULL").await?;
        add_foreign_key(tx, "forensic_visum_results", "fk_forensic_visum_results_case", "private_patient_id", "forensic_private_patients", "id", "CASCADE").await?;
        add_foreign_key(tx, "forensic_visum_results", "fk_forensic_visum_results_doctor", "doctor_user_id", "user_rh", "id", "RESTRICT").await?;
        add_foreign_key(tx, "forensic_visum_results", "fk_forensic_visum_results_created_by", "created_by", "user_rh", "id", "RESTRICT").await?;
        add_foreign_key(tx, "forensic_visum_results", "fk_forensic_visum_results_updated_by", "updated_by", "user_rh", "id", "SET NULL").await?;
        add_foreign_key(tx, "forensic_archives", "fk_forensic_archives_case", "private_patient_id", "forensic_private_patients", "id", "SET NULL").await?;
        add_foreign_key(tx, "forensic_archives", "fk_forensic_archives_visum", "visum_result_id", "forensic_visum_results", "id", "SET NULL").await?;
        add_foreign_key(tx, "forensic_archives", "fk_forensic_archives_created_by", "created_by", "user_rh", "id", "RESTRICT").await?;
        add_foreign_key(tx, "forensic_archives", "fk_forensic_archives_updated_by", "updated_by", "user_rh", "id", "SET NULL").await?;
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

async fn add_foreign_key(
    tx: &mut AnyTransaction<'_>,
    table: &str,
    constraint: &str,
    column: &str,
    referenced_table: &str,
    referenced_column: &str,
    on_delete: &str,
) -> laravel::Result<()> {
    let exists: i64 = laravel::db::query!(
        tx,
        "SELECT COUNT(*) FROM information_schema.REFERENTIAL_CONSTRAINTS WHERE CONSTRAINT_SCHEMA = DATABASE() AND TABLE_NAME = {table} AND CONSTRAINT_NAME = {constraint}"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    if exists == 0 {
        tx.query(AssertSqlSafe(format!(
            "ALTER TABLE `{table}` ADD CONSTRAINT `{constraint}` FOREIGN KEY (`{column}`) REFERENCES `{referenced_table}` (`{referenced_column}`) ON DELETE {on_delete}"
        )))
        .statement()
        .await?;
    }
    Ok(())
}

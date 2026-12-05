use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE IF NOT EXISTS document_folders (
            id INT NOT NULL AUTO_INCREMENT,
            unit_code VARCHAR(20) NOT NULL DEFAULT 'roxwood',
            division VARCHAR(60) NOT NULL,
            parent_id INT NULL DEFAULT NULL,
            name VARCHAR(150) NOT NULL,
            description VARCHAR(255) NULL DEFAULT NULL,
            sort_order INT NOT NULL DEFAULT 0,
            created_by INT NULL DEFAULT NULL,
            created_by_name_snapshot VARCHAR(150) NULL DEFAULT NULL,
            created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
            PRIMARY KEY (id),
            KEY idx_document_folders_parent (parent_id),
            KEY idx_document_folders_unit_division (unit_code, division)
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE TABLE IF NOT EXISTS document_files (
            id INT NOT NULL AUTO_INCREMENT,
            unit_code VARCHAR(20) NOT NULL DEFAULT 'roxwood',
            folder_id INT NOT NULL,
            division VARCHAR(60) NOT NULL,
            title VARCHAR(255) NOT NULL,
            original_filename VARCHAR(255) NOT NULL,
            file_path VARCHAR(255) NOT NULL,
            file_ext VARCHAR(10) NULL DEFAULT NULL,
            mime_type VARCHAR(100) NULL DEFAULT NULL,
            file_size_bytes INT NOT NULL DEFAULT 0,
            source_file_sha256 CHAR(64) NULL DEFAULT NULL,
            tags VARCHAR(255) NULL DEFAULT NULL,
            extracted_text LONGTEXT NULL DEFAULT NULL,
            extraction_status ENUM('pending','done','unsupported','failed','manual') NOT NULL DEFAULT 'pending',
            uploaded_by INT NULL DEFAULT NULL,
            uploaded_by_name_snapshot VARCHAR(150) NULL DEFAULT NULL,
            created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
            PRIMARY KEY (id),
            KEY idx_document_files_folder (folder_id),
            KEY idx_document_files_unit_division (unit_code, division),
            FULLTEXT KEY ftx_document_files_search (title, tags, extracted_text)
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE TABLE IF NOT EXISTS document_activity_logs (
            id INT NOT NULL AUTO_INCREMENT,
            unit_code VARCHAR(20) NOT NULL DEFAULT 'roxwood',
            document_id INT NULL DEFAULT NULL,
            folder_id INT NULL DEFAULT NULL,
            division VARCHAR(60) NULL DEFAULT NULL,
            action ENUM('uploaded','edited','replaced','moved','deleted','folder_created','folder_renamed','folder_moved','folder_deleted') NOT NULL,
            note VARCHAR(255) NULL DEFAULT NULL,
            actor_user_id INT NULL DEFAULT NULL,
            actor_name_snapshot VARCHAR(150) NULL DEFAULT NULL,
            created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
            PRIMARY KEY (id),
            KEY idx_document_activity_logs_document (document_id),
            KEY idx_document_activity_logs_folder (folder_id),
            KEY idx_document_activity_logs_division (unit_code, division)
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci",
    )
    .statement()
    .await?;

    if !column_exists(tx, "document_files", "source_file_sha256").await? {
        tx.query("ALTER TABLE document_files ADD COLUMN source_file_sha256 CHAR(64) NULL DEFAULT NULL AFTER file_size_bytes")
            .statement()
            .await?;
    }
    if !column_exists(tx, "document_activity_logs", "division").await? {
        tx.query("ALTER TABLE document_activity_logs ADD COLUMN division VARCHAR(60) NULL DEFAULT NULL AFTER folder_id")
            .statement()
            .await?;
    }
    if !index_exists(tx, "document_activity_logs", "idx_document_activity_logs_division").await? {
        tx.query("ALTER TABLE document_activity_logs ADD KEY idx_document_activity_logs_division (unit_code, division)")
            .statement()
            .await?;
    }

    let extraction_type: Option<String> = laravel::db::query!(
        tx,
        "SELECT COLUMN_TYPE FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'document_files' AND COLUMN_NAME = 'extraction_status'"
    )
    .scalar()
    .await?;
    if extraction_type.is_some_and(|column_type| !column_type.contains("'manual'")) {
        tx.query("ALTER TABLE document_files MODIFY COLUMN extraction_status ENUM('pending','done','unsupported','failed','manual') NOT NULL DEFAULT 'pending'")
            .statement()
            .await?;
    }

    Ok(())
}

async fn column_exists(
    tx: &mut AnyTransaction<'_>,
    table: &str,
    column: &str,
) -> laravel::Result<bool> {
    let count: i64 = laravel::db::query!(
        tx,
        "SELECT COUNT(*) FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = {table} AND COLUMN_NAME = {column}"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    Ok(count > 0)
}

async fn index_exists(
    tx: &mut AnyTransaction<'_>,
    table: &str,
    index: &str,
) -> laravel::Result<bool> {
    let count: i64 = laravel::db::query!(
        tx,
        "SELECT COUNT(*) FROM information_schema.STATISTICS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = {table} AND INDEX_NAME = {index}"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    Ok(count > 0)
}

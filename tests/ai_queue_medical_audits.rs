use laravel::testing::prelude::*;

#[derive(laravel::db::FromRow)]
struct QueueRow {
    requester_id: i64,
    references_json: String,
}

fn test_app() -> Application {
    let database_url = std::env::var("EMS2_AI_QUEUE_AUTO_TEST_DATABASE_URL")
        .expect("EMS2_AI_QUEUE_AUTO_TEST_DATABASE_URL must target a loopback synthetic database");
    assert!(
        database_url.starts_with("mysql://")
            && (database_url.contains("@127.0.0.1:") || database_url.contains("@localhost:"))
            && database_url.ends_with("/ems2_ai_queue_auto_test"),
        "AI queue fixtures may only use loopback ems2_ai_queue_auto_test"
    );
    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing".to_owned()),
            ("CACHE_STORE", "memory".to_owned()),
            ("DB_CONNECTION", "mysql".to_owned()),
            ("DATABASE_URL", database_url),
        ])
        .create()
}

#[test]
fn auto_queue_only_recent_standard_records_without_ai_findings_and_respects_retry_limit() -> laravel::Result<()> {
    laravel::testing::__run(async {
        let application = test_app();
        application.scope(async || run_auto_queue_test().await).await
    })
}

async fn run_auto_queue_test() -> laravel::Result<()> {
    laravel::db::query!("DROP TABLE IF EXISTS medical_record_validation_findings, medical_records, system_ai_request_queue, system_ai_settings, user_rh")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE user_rh (id INT NOT NULL PRIMARY KEY, division VARCHAR(100) NOT NULL, is_active TINYINT(1) NOT NULL)")
        .update()
        .await?;
    laravel::db::query!(
        "INSERT INTO user_rh (id, division, is_active) VALUES (10, 'Medical Affair', 1), (11, 'Medical Affair', 0)"
    )
    .insert()
    .await?;
    laravel::db::query!("CREATE TABLE system_ai_settings (id INT NOT NULL PRIMARY KEY, is_enabled TINYINT(1) NOT NULL, provider VARCHAR(40) NOT NULL, gemini_api_key VARCHAR(255) NOT NULL, custom_api_key VARCHAR(255) NULL, custom_base_url VARCHAR(255) NULL, custom_default_model VARCHAR(100) NULL, ai_max_queue_size INT NOT NULL)")
        .update()
        .await?;
    laravel::db::query!("INSERT INTO system_ai_settings (id, is_enabled, provider, gemini_api_key, ai_max_queue_size) VALUES (1, 1, 'gemini', 'synthetic-key', 50)")
        .insert()
        .await?;
    laravel::db::query!("CREATE TABLE system_ai_request_queue (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, job_type VARCHAR(80) NOT NULL, requester_id INT NOT NULL, feature_label VARCHAR(150) NOT NULL, references_json MEDIUMTEXT NOT NULL, result_json LONGTEXT NULL, status ENUM('queued','running','completed','failed') NOT NULL DEFAULT 'queued', dedupe_key CHAR(64) NOT NULL, active_dedupe_key CHAR(64) NULL, error_message TEXT NULL, worker_slot TINYINT UNSIGNED NULL, queued_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, started_at DATETIME NULL, completed_at DATETIME NULL, lease_expires_at DATETIME NULL, UNIQUE KEY active_dedupe_unique (active_dedupe_key))")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE medical_records (id BIGINT UNSIGNED NOT NULL PRIMARY KEY, created_at DATETIME NOT NULL, visibility_scope VARCHAR(30) NULL)")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE medical_record_validation_findings (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, medical_record_id BIGINT UNSIGNED NOT NULL, source VARCHAR(30) NOT NULL, rule_key VARCHAR(100) NOT NULL, severity VARCHAR(20) NULL)")
        .update()
        .await?;
    laravel::db::query!("INSERT INTO medical_records (id, created_at, visibility_scope) VALUES (1, NOW(), 'standard'), (2, NOW(), 'private'), (3, DATE_SUB(NOW(), INTERVAL 8 DAY), 'standard'), (4, NOW(), 'standard'), (5, NOW(), 'standard'), (6, NOW(), 'standard')")
        .insert()
        .await?;
    laravel::db::query!("INSERT INTO medical_record_validation_findings (medical_record_id, source, rule_key) VALUES (4, 'ai', 'ai_v2_existing')")
        .insert()
        .await?;
    let retry_key = hex_sha256("medical-record-validation-v2:5");
    let failed_key = hex_sha256("medical-record-validation-v2:6");
    let record_five = r#"{"record_id":5}"#;
    let record_six = r#"{"record_id":6}"#;
    laravel::db::query!("INSERT INTO system_ai_request_queue (job_type, requester_id, feature_label, references_json, status, dedupe_key, active_dedupe_key) VALUES ('medical_record_validation', 10, 'old attempts', {record_five}, 'failed', {retry_key}, NULL), ('medical_record_validation', 10, 'old attempts', {record_five}, 'failed', {retry_key}, NULL), ('medical_record_validation', 10, 'retryable', {record_six}, 'failed', {failed_key}, NULL)")
        .insert()
        .await?;

    let output = run_command();
    assert!(
        output.status.success(),
        "command failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("2 medical audit jobs enqueued"));

    let rows: Vec<QueueRow> = laravel::db::query!(
        "SELECT requester_id, references_json FROM system_ai_request_queue WHERE status = 'queued' ORDER BY id"
    )
    .select_as::<QueueRow>()
    .await?;
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|row| row.requester_id == 10));
    assert!(rows.iter().any(|row| row.references_json.contains("\"record_id\":1")));
    assert!(rows.iter().any(|row| row.references_json.contains("\"record_id\":6")));
    assert!(
        rows.iter()
            .all(|row| row.references_json.contains("\"requester_id\":10"))
    );
    assert!(!String::from_utf8_lossy(&output.stdout).contains("synthetic-key"));

    let rerun = run_command();
    assert!(
        rerun.status.success(),
        "rerun failed: {}",
        String::from_utf8_lossy(&rerun.stderr)
    );
    let queued_count: i64 =
        laravel::db::query!("SELECT COUNT(*) AS total FROM system_ai_request_queue WHERE status = 'queued'")
            .scalar()
            .await?
            .unwrap_or_default();
    assert_eq!(queued_count, 2, "active dedupe prevents duplicate queueing");
    Ok(())
}

fn run_command() -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_ems2_rust"))
        .arg("ai-queue:enqueue-medical-audits")
        .env("APP_ENV", "testing")
        .env("CACHE_STORE", "memory")
        .env("DB_CONNECTION", "mysql")
        .env(
            "DATABASE_URL",
            std::env::var("EMS2_AI_QUEUE_AUTO_TEST_DATABASE_URL").unwrap(),
        )
        .output()
        .expect("AI queue command should run")
}

fn hex_sha256(value: &str) -> String {
    use sha2::{Digest, Sha256};

    Sha256::digest(value.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

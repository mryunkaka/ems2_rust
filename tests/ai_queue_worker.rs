use app::models::User;
use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;
use serde_json::json;

fn ai_queue_worker_test_app() -> Application {
    let database_url = std::env::var("EMS2_AI_QUEUE_WORKER_TEST_DATABASE_URL")
        .expect("EMS2_AI_QUEUE_WORKER_TEST_DATABASE_URL must target a synthetic loopback database");
    assert!(
        database_url.starts_with("mysql://")
            && (database_url.contains("@127.0.0.1:") || database_url.contains("@localhost:"))
            && database_url.ends_with("/ems2_ai_queue_worker_test"),
        "AI queue worker fixtures may only use loopback ems2_ai_queue_worker_test"
    );
    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing".to_owned()),
            ("CACHE_STORE", "memory".to_owned()),
            ("SESSION_DRIVER", "memory".to_owned()),
            ("DB_CONNECTION", "mysql".to_owned()),
            ("DATABASE_URL", database_url),
        ])
        .create()
}

#[laravel::test(app = ai_queue_worker_test_app)]
async fn provider_worker_processes_only_its_type_and_audits_unsafe_endpoint_failure(
    app: Application,
) -> laravel::Result<()> {
    laravel::db::query!(
        "DROP TABLE IF EXISTS system_ai_request_queue, system_ai_request_logs, system_ai_settings, user_inbox, user_rh"
    )
    .update()
    .await?;
    laravel::db::query!("CREATE TABLE system_ai_settings (id INT PRIMARY KEY, is_enabled TINYINT(1) NOT NULL, provider VARCHAR(50) NOT NULL, gemini_api_key TEXT NULL, gemini_base_url VARCHAR(255) NOT NULL, default_model VARCHAR(100) NOT NULL, custom_provider VARCHAR(100) NOT NULL, custom_api_key TEXT NULL, custom_base_url VARCHAR(255) NULL, custom_default_model VARCHAR(100) NULL, temperature DECIMAL(4,2) NOT NULL, top_p DECIMAL(4,2) NOT NULL, max_output_tokens INT NOT NULL, timeout_seconds INT NOT NULL, daily_request_limit INT NOT NULL, ai_max_concurrent_requests TINYINT UNSIGNED NOT NULL)")
        .update()
        .await?;
    laravel::db::query!("INSERT INTO system_ai_settings (id, is_enabled, provider, gemini_api_key, gemini_base_url, default_model, custom_provider, temperature, top_p, max_output_tokens, timeout_seconds, daily_request_limit, ai_max_concurrent_requests) VALUES (1, 1, 'gemini', 'synthetic-secret', 'https://127.0.0.1/v1beta', 'synthetic-model', 'OpenAI-Compatible', 0.40, 0.95, 1024, 5, 200, 1)")
        .insert()
        .await?;
    laravel::db::query!("CREATE TABLE system_ai_request_logs (id BIGINT AUTO_INCREMENT PRIMARY KEY, feature_key VARCHAR(100) NOT NULL, provider VARCHAR(50) NOT NULL, model_name VARCHAR(100) NOT NULL, request_hash CHAR(64) NOT NULL, request_payload MEDIUMTEXT NULL, response_payload MEDIUMTEXT NULL, prompt_tokens INT NULL, response_tokens INT NULL, total_tokens INT NULL, http_status INT NULL, latency_ms INT NULL, success_flag TINYINT(1) NOT NULL, error_message TEXT NULL, created_by INT NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, usage_estimated TINYINT(1) NOT NULL DEFAULT 0)")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE system_ai_request_queue (id BIGINT PRIMARY KEY, job_type VARCHAR(80) NOT NULL, requester_id INT NOT NULL, feature_label VARCHAR(150) NOT NULL, references_json MEDIUMTEXT NOT NULL, result_json LONGTEXT NULL, status ENUM('queued','running','completed','failed') NOT NULL, dedupe_key CHAR(64) NOT NULL, active_dedupe_key CHAR(64) NULL, error_message TEXT NULL, worker_slot TINYINT UNSIGNED NULL, queued_at DATETIME NOT NULL, started_at DATETIME NULL, completed_at DATETIME NULL, lease_expires_at DATETIME NULL, UNIQUE KEY active_dedupe_unique (active_dedupe_key))")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE user_rh (id INT PRIMARY KEY, full_name VARCHAR(190) NOT NULL, tanggal_lahir_ic DATE NULL, is_active TINYINT(1) NOT NULL)")
        .update()
        .await?;
    laravel::db::query!("INSERT INTO user_rh (id, full_name, tanggal_lahir_ic, is_active) VALUES (42, 'Synthetic Birthday Staff', CONCAT(YEAR(CURDATE()) - 30, DATE_FORMAT(CURDATE(), '-%m-%d')), 1)")
        .insert()
        .await?;
    laravel::db::query!("CREATE TABLE user_inbox (id BIGINT AUTO_INCREMENT PRIMARY KEY, user_id INT NOT NULL, title VARCHAR(190) NOT NULL, message TEXT NOT NULL, type VARCHAR(80) NOT NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP)")
        .update()
        .await?;
    let unsupported_references = "{}";
    let provider_references = r#"{"scope":"global","provider":"gemini"}"#;
    let date_key: String = laravel::db::query!("SELECT DATE_FORMAT(CURDATE(), '%Y-%m-%d')")
        .scalar()
        .await?
        .expect("synthetic date key exists");
    laravel::db::query!("INSERT INTO system_ai_request_queue (id, job_type, requester_id, feature_label, references_json, status, dedupe_key, active_dedupe_key, queued_at) VALUES (1, 'medical_record_validation', 42, 'Unsupported synthetic job', {unsupported_references}, 'queued', REPEAT('a', 64), REPEAT('a', 64), DATE_SUB(NOW(), INTERVAL 300 SECOND)), (2, 'provider_connection_test', 42, 'Synthetic provider test', {provider_references}, 'queued', REPEAT('b', 64), REPEAT('b', 64), DATE_SUB(NOW(), INTERVAL 200 SECOND))")
        .insert()
        .await?;

    let response = app
        .post("/ajax/ai_queue_work.php")
        .acting_as(&synthetic_user())
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(json!({}))
        .await;
    response.assert_ok();
    let body = response.json();
    assert_eq!(body, json!({"ok": true, "status": "processed"}));
    let unsupported_status: String = laravel::db::query!("SELECT status FROM system_ai_request_queue WHERE id = 1")
        .scalar()
        .await?
        .expect("unsupported queue status exists");
    assert_eq!(unsupported_status, "queued");
    let provider_state = laravel::db::query!(
        "SELECT status, error_message, active_dedupe_key FROM system_ai_request_queue WHERE id = 2"
    )
    .select_one_as::<ProviderJobState>()
    .await?
    .expect("provider job state exists");
    assert_eq!(provider_state.status, "failed");
    assert!(provider_state.error_message.unwrap().contains("kendala"));
    assert!(provider_state.active_dedupe_key.is_none());
    let provider_audit = laravel::db::query!(
        "SELECT success_flag, error_message, request_payload, response_payload FROM system_ai_request_logs WHERE created_by = 42"
    )
    .select_one_as::<ProviderAudit>()
    .await?
    .expect("provider failure audit exists");
    assert_eq!(provider_audit.success_flag, 0);
    assert_eq!(
        provider_audit.error_message.as_deref(),
        Some("Provider AI tidak dapat memproses permintaan.")
    );
    assert!(!provider_audit.request_payload.unwrap().contains("synthetic-secret"));
    assert_eq!(provider_audit.response_payload.as_deref(), Some("{}"));
    laravel::db::query!("UPDATE system_ai_settings SET is_enabled = 0 WHERE id = 1")
        .update()
        .await?;
    let birthday_references = serde_json::json!({"user_id": 42, "date_key": date_key}).to_string();
    laravel::db::query!("INSERT INTO system_ai_request_queue (id, job_type, requester_id, feature_label, references_json, status, dedupe_key, active_dedupe_key, queued_at) VALUES (3, 'birthday_message', 42, 'Synthetic birthday message', {birthday_references}, 'queued', REPEAT('c', 64), REPEAT('c', 64), DATE_SUB(NOW(), INTERVAL 100 SECOND))")
        .insert()
        .await?;
    let birthday_response = app
        .post("/ajax/ai_queue_work.php")
        .acting_as(&synthetic_user())
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(json!({}))
        .await;
    birthday_response.assert_ok();
    assert_eq!(birthday_response.json(), json!({"ok": true, "status": "processed"}));
    let birthday_status: String = laravel::db::query!("SELECT status FROM system_ai_request_queue WHERE id = 3")
        .scalar()
        .await?
        .expect("birthday job status exists");
    assert_eq!(birthday_status, "completed");
    let audit_count: i64 = laravel::db::query!("SELECT COUNT(*) FROM system_ai_request_logs WHERE created_by = 42")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(
        audit_count, 1,
        "birthday text is generated locally without a provider call"
    );
    let inbox_count: i64 = laravel::db::query!(
        "SELECT COUNT(*) FROM user_inbox WHERE user_id = 42 AND type = 'birthday_evening' AND DATE(created_at) = CURDATE()"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    assert_eq!(inbox_count, 1);
    Ok(())
}

fn synthetic_user() -> User {
    User {
        id: 42,
        full_name: "Synthetic AI Worker User".to_owned(),
        pin: PasswordHash::from("synthetic-hash"),
        role: "Staff".to_owned(),
        division: Some("Human Resource".to_owned()),
        unit_code: Some("roxwood".to_owned()),
        can_view_all_units: Some(false),
        position: Some("Medic".to_owned()),
        is_verified: true,
        is_active: true,
        remember_token: None,
    }
}

#[derive(laravel::db::FromRow)]
struct ProviderJobState {
    status: String,
    error_message: Option<String>,
    active_dedupe_key: Option<String>,
}

#[derive(laravel::db::FromRow)]
struct ProviderAudit {
    success_flag: i64,
    error_message: Option<String>,
    request_payload: Option<String>,
    response_payload: Option<String>,
}

use app::models::User;
use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;
use serde_json::json;

fn ai_queue_test_app() -> Application {
    let database_url = std::env::var("EMS2_AI_QUEUE_TEST_DATABASE_URL")
        .expect("EMS2_AI_QUEUE_TEST_DATABASE_URL must point to an isolated synthetic fixture");
    assert!(
        database_url.starts_with("mysql://")
            && (database_url.contains("@127.0.0.1:") || database_url.contains("@localhost:"))
            && database_url.ends_with("/ems2_ai_queue_status_test"),
        "AI queue fixtures may only use loopback ems2_ai_queue_status_test"
    );
    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing".to_owned()),
            ("APP_DEBUG", "true".to_owned()),
            ("CACHE_STORE", "memory".to_owned()),
            ("SESSION_DRIVER", "memory".to_owned()),
            ("DB_CONNECTION", "mysql".to_owned()),
            ("DATABASE_URL", database_url),
        ])
        .create()
}

fn user(id: i64) -> User {
    User {
        id,
        full_name: format!("Synthetic AI Queue User {id}"),
        pin: PasswordHash::from("synthetic-hash"),
        role: "Staff".to_owned(),
        division: Some("Medis".to_owned()),
        unit_code: Some("roxwood".to_owned()),
        can_view_all_units: Some(false),
        position: Some("Medic".to_owned()),
        is_verified: true,
        is_active: true,
        remember_token: None,
    }
}

async fn create_tables() -> laravel::Result<()> {
    laravel::db::query!("DROP TABLE IF EXISTS system_ai_request_queue")
        .update()
        .await?;
    laravel::db::query!("DROP TABLE IF EXISTS system_ai_settings")
        .update()
        .await?;
    laravel::db::query!("DROP TABLE IF EXISTS user_rh").update().await?;
    laravel::db::query!("CREATE TABLE user_rh (id INT NOT NULL PRIMARY KEY, full_name VARCHAR(150) NULL)")
        .update()
        .await?;
    laravel::db::query!(
        "INSERT INTO user_rh (id, full_name) VALUES (42, 'Synthetic Queue Owner'), (43, 'Synthetic Other User')"
    )
    .insert()
    .await?;
    laravel::db::query!("CREATE TABLE system_ai_settings (id INT NOT NULL PRIMARY KEY, ai_max_concurrent_requests INT NOT NULL DEFAULT 1)")
        .update()
        .await?;
    laravel::db::query!("INSERT INTO system_ai_settings (id, ai_max_concurrent_requests) VALUES (1, 2)")
        .insert()
        .await?;
    laravel::db::query!("CREATE TABLE system_ai_request_queue (id BIGINT NOT NULL PRIMARY KEY, job_type VARCHAR(80) NOT NULL, requester_id INT NOT NULL, feature_label VARCHAR(150) NOT NULL, references_json MEDIUMTEXT NOT NULL, result_json LONGTEXT NULL, status ENUM('queued','running','completed','failed') NOT NULL DEFAULT 'queued', dedupe_key CHAR(64) NOT NULL, active_dedupe_key CHAR(64) NULL, error_message TEXT NULL, worker_slot TINYINT UNSIGNED NULL, queued_at DATETIME NOT NULL, started_at DATETIME NULL, completed_at DATETIME NULL, lease_expires_at DATETIME NULL)")
        .update()
        .await?;
    laravel::db::query!("INSERT INTO system_ai_request_queue (id, job_type, requester_id, feature_label, references_json, result_json, status, dedupe_key, queued_at, started_at, completed_at, error_message) VALUES (100, 'synthetic', 42, 'Job owner', 'secret_reference must not leave the database', NULL, 'queued', REPEAT('a',64), DATE_SUB(NOW(), INTERVAL 90 SECOND), NULL, NULL, NULL), (101, 'synthetic', 43, 'Other queued job', 'synthetic reference', NULL, 'queued', REPEAT('b',64), DATE_SUB(NOW(), INTERVAL 100 SECOND), NULL, NULL, NULL), (102, 'synthetic', 42, 'Completed owner job', 'synthetic reference', '{{\"message\":\"synthetic result\"}}', 'completed', REPEAT('c',64), DATE_SUB(NOW(), INTERVAL 20 SECOND), DATE_SUB(NOW(), INTERVAL 18 SECOND), DATE_SUB(NOW(), INTERVAL 16 SECOND), NULL), (103, 'synthetic', 43, 'Active job', 'synthetic reference', NULL, 'running', REPEAT('d',64), DATE_SUB(NOW(), INTERVAL 20 SECOND), DATE_SUB(NOW(), INTERVAL 10 SECOND), NULL, NULL)")
        .insert()
        .await?;
    Ok(())
}

#[laravel::test(app = ai_queue_test_app)]
async fn ai_queue_status_is_authenticated_owner_scoped_and_redacts_job_references(
    app: Application,
) -> laravel::Result<()> {
    create_tables().await?;

    let queued_response = app
        .get("/ajax/ai_queue_status.php?job_id=100")
        .acting_as(&user(42))
        .await;
    queued_response.assert_ok();
    assert_eq!(
        queued_response.header("cache-control"),
        Some("no-store, no-cache, must-revalidate, max-age=0")
    );
    let queued = queued_response.json();
    assert_eq!(queued["ok"], true);
    assert_eq!(queued["job_id"], 100);
    assert_eq!(queued["position"], 2);
    assert!(queued["waited_seconds"].as_i64().unwrap_or_default() >= 75);
    assert_eq!(queued["worker_delayed"], false);
    assert_eq!(queued["queue_ahead"][0]["feature_label"], "Other queued job");
    assert_eq!(queued["active"][0]["requester_name"], "Synthetic Other User");
    assert!(!queued.to_string().contains("secret_reference"));

    let monitor_denied = app.get("/ajax/ai_usage_queue_status.php").acting_as(&user(42)).await;
    monitor_denied.assert_status(403);
    app.get("/ajax/ai_usage_queue_status.php").await.assert_status(401);
    let mut programmer = user(42);
    programmer.full_name = "Dr. Programmer Roxwood".to_owned();
    let monitor = app.get("/ajax/ai_usage_queue_status.php").acting_as(&programmer).await;
    monitor.assert_ok();
    let monitor_json = monitor.json();
    assert_eq!(monitor_json["available"], true);
    assert_eq!(monitor_json["counts"]["queued"], 2);
    assert_eq!(monitor_json["counts"]["running"], 1);
    assert_eq!(monitor_json["max_concurrent"], 2);
    assert_eq!(monitor_json["active"].as_array().unwrap().len(), 1);
    assert_eq!(monitor_json["active"][0]["started_at"].as_str().unwrap().len(), 19);
    assert_eq!(monitor_json["queued"].as_array().unwrap().len(), 2);
    assert_eq!(monitor_json["queued"][0]["queued_at"].as_str().unwrap().len(), 19);
    assert!(!monitor_json.to_string().contains("secret_reference"));

    let completed = app
        .get("/ajax/ai_queue_status.php?job_id=102")
        .acting_as(&user(42))
        .await
        .assert_ok()
        .json();
    assert_eq!(completed["result"], json!({ "message": "synthetic result" }));

    let other_user = app
        .get("/ajax/ai_queue_status.php?job_id=101")
        .acting_as(&user(42))
        .await
        .assert_status(404)
        .json();
    assert_eq!(other_user["error"], "Pekerjaan tidak ditemukan.");

    app.get("/ajax/ai_queue_status.php?job_id=0")
        .acting_as(&user(42))
        .await
        .assert_status(400);
    app.get("/ajax/ai_queue_status.php?job_id=100").await.assert_status(401);

    let wait_page = app
        .get("/dashboard/ai_queue_wait.php?job_id=100")
        .acting_as(&user(42))
        .await;
    wait_page.assert_ok();
    assert_eq!(
        wait_page.header("cache-control"),
        Some("private, no-store, max-age=0, must-revalidate")
    );
    assert!(wait_page.text().contains("id=\"ems2-ai-queue-job\" content=\"100\""));
    app.get("/dashboard/ai_queue_wait.php?job_id=101")
        .acting_as(&user(42))
        .await
        .assert_status(404);
    app.get("/dashboard/ai_queue_wait.php?job_id=100")
        .await
        .assert_redirect_contains("/login");
    Ok(())
}

use app::actions::ai_queue;
use laravel::testing::prelude::*;
use serde_json::json;

#[derive(laravel::db::FromRow)]
struct QueueState {
    status: String,
    active_dedupe_key: Option<String>,
    error_message: Option<String>,
    worker_slot: Option<i64>,
    lease_expires_at: Option<String>,
}

fn test_app() -> Application {
    let database_url = std::env::var("EMS2_AI_QUEUE_LIFECYCLE_TEST_DATABASE_URL")
        .expect("EMS2_AI_QUEUE_LIFECYCLE_TEST_DATABASE_URL must target a synthetic loopback database");
    assert!(
        database_url.starts_with("mysql://")
            && (database_url.contains("@127.0.0.1:") || database_url.contains("@localhost:"))
            && database_url.ends_with("/ems2_ai_queue_lifecycle_test"),
        "AI queue lifecycle fixtures may only use loopback ems2_ai_queue_lifecycle_test"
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
fn queue_lifecycle_claims_fifo_enforces_capacity_and_recovers_or_prunes_only_eligible_jobs() -> laravel::Result<()> {
    laravel::testing::__run(async {
        let application = test_app();
        application.scope(async || run_queue_lifecycle_test().await).await
    })
}

async fn run_queue_lifecycle_test() -> laravel::Result<()> {
    laravel::db::query!("DROP TABLE IF EXISTS system_ai_request_queue, system_ai_settings")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE system_ai_settings (id INT NOT NULL PRIMARY KEY, is_enabled TINYINT(1) NOT NULL, ai_max_concurrent_requests INT NULL, timeout_seconds INT NULL)")
        .update()
        .await?;
    laravel::db::query!("INSERT INTO system_ai_settings (id, is_enabled, ai_max_concurrent_requests, timeout_seconds) VALUES (1, 1, 1, 20)")
        .insert()
        .await?;
    laravel::db::query!("CREATE TABLE system_ai_request_queue (id BIGINT UNSIGNED NOT NULL PRIMARY KEY, job_type VARCHAR(80) NOT NULL, requester_id INT NOT NULL, feature_label VARCHAR(150) NOT NULL, references_json MEDIUMTEXT NOT NULL, result_json LONGTEXT NULL, status ENUM('queued','running','completed','failed') NOT NULL, dedupe_key CHAR(64) NOT NULL, active_dedupe_key CHAR(64) NULL, error_message TEXT NULL, worker_slot TINYINT UNSIGNED NULL, queued_at DATETIME NOT NULL, started_at DATETIME NULL, completed_at DATETIME NULL, lease_expires_at DATETIME NULL, UNIQUE KEY active_dedupe_unique (active_dedupe_key))")
        .update()
        .await?;
    insert_job(1, "queued", "a", 240).await?;
    insert_job(2, "queued", "b", 120).await?;
    insert_job(3, "running", "c", 60).await?;
    laravel::db::query!("UPDATE system_ai_request_queue SET started_at = DATE_SUB(NOW(), INTERVAL 1 MINUTE), lease_expires_at = DATE_ADD(NOW(), INTERVAL 5 MINUTE), worker_slot = 2 WHERE id = 3")
        .update()
        .await?;

    assert!(
        ai_queue::claim_next().await?.is_none(),
        "one running job fills concurrency one"
    );
    laravel::db::query!("UPDATE system_ai_settings SET ai_max_concurrent_requests = 2 WHERE id = 1")
        .update()
        .await?;
    let first = ai_queue::claim_next().await?.expect("oldest queued job is claimed");
    assert_eq!(first.id, 1);
    assert_eq!(first.job_type, "synthetic");
    assert_eq!(first.requester_id, 42);
    assert_eq!(first.references_json, r#"{"record_id":9001}"#);
    assert!(
        ai_queue::claim_next().await?.is_none(),
        "concurrency two includes the existing running job"
    );
    let first_state = state(1).await?;
    assert_eq!(first_state.status, "running");
    let first_dedupe_key = "a".repeat(64);
    assert_eq!(
        first_state.active_dedupe_key.as_deref(),
        Some(first_dedupe_key.as_str())
    );
    assert!(first_state.lease_expires_at.is_some());

    assert_eq!(ai_queue::finish(first.id, &json!({"ok": true})).await?, 1);
    let completed = state(first.id).await?;
    assert_eq!(completed.status, "completed");
    assert!(completed.active_dedupe_key.is_none());

    let second = ai_queue::claim_next().await?.expect("next FIFO job is claimed");
    assert_eq!(second.id, 2);
    assert_eq!(ai_queue::fail(second.id).await?, 1);
    let failed = state(second.id).await?;
    assert_eq!(failed.status, "failed");
    assert!(failed.error_message.unwrap().contains("kendala"));
    assert!(failed.active_dedupe_key.is_none());

    assert_eq!(ai_queue::recover_expired().await?, 0);
    laravel::db::query!("UPDATE system_ai_request_queue SET lease_expires_at = DATE_SUB(NOW(), INTERVAL 1 SECOND), active_dedupe_key = REPEAT('e', 64), worker_slot = 1 WHERE id = 3")
        .update()
        .await?;
    assert_eq!(ai_queue::recover_expired().await?, 1);
    let expired = state(3).await?;
    assert_eq!(expired.status, "failed");
    assert!(expired.active_dedupe_key.is_none());
    assert!(expired.worker_slot.is_none());

    insert_job(4, "queued", "d", 0).await?;
    laravel::db::query!("UPDATE system_ai_settings SET is_enabled = 0 WHERE id = 1")
        .update()
        .await?;
    assert!(ai_queue::claim_next().await?.is_none());
    assert_eq!(
        state(4).await?.status,
        "failed",
        "disabled AI fails queued jobs as legacy does"
    );

    insert_job(5, "completed", "f", 777_600).await?;
    laravel::db::query!(
        "UPDATE system_ai_request_queue SET completed_at = DATE_SUB(NOW(), INTERVAL 9 DAY) WHERE id = 5"
    )
    .update()
    .await?;
    insert_job(6, "failed", "g", 691_200).await?;
    laravel::db::query!(
        "UPDATE system_ai_request_queue SET completed_at = DATE_SUB(NOW(), INTERVAL 8 DAY) WHERE id = 6"
    )
    .update()
    .await?;
    laravel::db::query!("UPDATE system_ai_settings SET is_enabled = 1 WHERE id = 1")
        .update()
        .await?;
    insert_job_type(9, "unsupported_synthetic", "j", 300).await?;
    insert_job_type(10, "supported_synthetic", "k", 200).await?;
    let supported = ai_queue::claim_next_matching("supported_synthetic")
        .await?
        .expect("worker claims the oldest supported job past an unsupported queue head");
    assert_eq!(supported.id, 10);
    assert_eq!(state(9).await?.status, "queued");
    assert_eq!(ai_queue::finish(supported.id, &json!({"ok": true})).await?, 1);

    insert_job_type(11, "birthday_message", "l", 100).await?;
    insert_job_type(12, "provider_connection_test", "m", 50).await?;
    let supported = ai_queue::claim_next_supported()
        .await?
        .expect("worker claims its oldest supported domain job");
    assert_eq!(supported.id, 11);
    assert_eq!(state(12).await?.status, "queued");
    assert_eq!(ai_queue::finish(supported.id, &json!({"sent": true})).await?, 1);

    insert_job_type(13, "birthday_message", "n", 40).await?;
    insert_job_type(14, "provider_connection_test", "o", 30).await?;
    laravel::db::query!("UPDATE system_ai_settings SET is_enabled = 0 WHERE id = 1")
        .update()
        .await?;
    let supported = ai_queue::claim_next_supported()
        .await?
        .expect("local birthday fallback remains runnable with global AI disabled");
    assert_eq!(supported.id, 13);
    assert_eq!(state(14).await?.status, "failed");
    assert_eq!(ai_queue::finish(supported.id, &json!({"sent": true})).await?, 1);
    laravel::db::query!("UPDATE system_ai_settings SET is_enabled = 1 WHERE id = 1")
        .update()
        .await?;

    insert_job(7, "failed", "h", 0).await?;
    laravel::db::query!(
        "UPDATE system_ai_request_queue SET completed_at = DATE_SUB(NOW(), INTERVAL 1 DAY) WHERE id = 7"
    )
    .update()
    .await?;
    insert_job(8, "queued", "i", 1_728_000).await?;
    assert_eq!(ai_queue::cleanup_retention().await?, 2);
    assert_eq!(count(5).await?, 0);
    assert_eq!(count(6).await?, 0);
    assert_eq!(count(7).await?, 1, "recent terminal rows are kept");
    assert_eq!(count(8).await?, 1, "queued jobs are never pruned by terminal retention");
    Ok(())
}

async fn insert_job(id: i64, status: &str, key: &str, age_seconds: i64) -> laravel::Result<()> {
    insert_job_type(id, "synthetic", key, age_seconds).await?;
    if status != "queued" {
        laravel::db::query!("UPDATE system_ai_request_queue SET status = {status} WHERE id = {id}")
            .update()
            .await?;
    }
    Ok(())
}

async fn insert_job_type(id: i64, job_type: &str, key: &str, age_seconds: i64) -> laravel::Result<()> {
    let requester_id = 42;
    let feature_label = "Synthetic queue job";
    let references = r#"{"record_id":9001}"#;
    let dedupe_key = format!("{}{}", key, key.repeat(63));
    laravel::db::query!("INSERT INTO system_ai_request_queue (id, job_type, requester_id, feature_label, references_json, status, dedupe_key, active_dedupe_key, queued_at) VALUES ({id}, {job_type}, {requester_id}, {feature_label}, {references}, 'queued', {dedupe_key}, {dedupe_key}, DATE_SUB(NOW(), INTERVAL {age_seconds} SECOND))")
        .insert()
        .await?;
    Ok(())
}

async fn state(id: i64) -> laravel::Result<QueueState> {
    laravel::db::query!("SELECT status, active_dedupe_key, error_message, worker_slot, CAST(lease_expires_at AS CHAR) AS lease_expires_at FROM system_ai_request_queue WHERE id = {id}")
        .select_one_as::<QueueState>()
        .await?
        .ok_or_else(|| laravel::Error::new(500, std::io::Error::other("Synthetic queue job missing")))
}

async fn count(id: i64) -> laravel::Result<i64> {
    Ok(
        laravel::db::query!("SELECT COUNT(*) AS total FROM system_ai_request_queue WHERE id = {id}")
            .scalar()
            .await?
            .unwrap_or_default(),
    )
}

use laravel::testing::prelude::*;

#[derive(laravel::db::FromRow)]
struct BirthdayQueueRow {
    requester_id: i64,
    references_json: String,
    status: String,
}

fn test_app() -> Application {
    let database_url = std::env::var("EMS2_BIRTHDAY_QUEUE_TEST_DATABASE_URL")
        .expect("EMS2_BIRTHDAY_QUEUE_TEST_DATABASE_URL must target a loopback synthetic database");
    assert!(
        database_url.starts_with("mysql://")
            && (database_url.contains("@127.0.0.1:") || database_url.contains("@localhost:"))
            && database_url.ends_with("/ems2_birthday_queue_test"),
        "birthday queue fixtures may only use loopback ems2_birthday_queue_test"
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
fn evening_birthday_cron_uses_local_fallback_or_a_redacted_ai_queue() -> laravel::Result<()> {
    laravel::testing::__run(async {
        let application = test_app();
        application.scope(run_test).await
    })
}

async fn run_test() -> laravel::Result<()> {
    create_fixtures().await?;

    let output = run_command();
    assert!(
        output.status.success(),
        "birthday enqueue command failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("Birthday notices scheduled: 2."));
    assert!(!String::from_utf8_lossy(&output.stdout).contains("Synthetic"));

    let local_count: i64 = laravel::db::query!(
        "SELECT COUNT(*) FROM user_inbox WHERE user_id IN (10, 11) AND type = 'birthday_evening' AND DATE(created_at) = CURDATE()"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    assert_eq!(local_count, 2, "missing AI schema uses local birthday messages");
    let local_rerun = run_command();
    assert!(local_rerun.status.success());
    assert!(String::from_utf8_lossy(&local_rerun.stdout).contains("Birthday notices scheduled: 0."));

    laravel::db::query!("DELETE FROM user_inbox WHERE user_id IN (10, 11) AND type = 'birthday_evening'")
        .update()
        .await?;
    create_queue_fixtures().await?;

    let queued_output = run_command();
    assert!(
        queued_output.status.success(),
        "birthday queue command failed: {}",
        String::from_utf8_lossy(&queued_output.stderr)
    );
    assert!(String::from_utf8_lossy(&queued_output.stdout).contains("Birthday notices scheduled: 2."));

    let rows: Vec<BirthdayQueueRow> = laravel::db::query!(
        "SELECT requester_id, references_json, status FROM system_ai_request_queue ORDER BY requester_id"
    )
    .select_as()
    .await?;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].requester_id, 10);
    assert_eq!(rows[1].requester_id, 11);
    assert!(rows.iter().all(|row| row.status == "queued"));
    let date_key: String = laravel::db::query!("SELECT DATE_FORMAT(CURDATE(), '%Y-%m-%d')")
        .scalar()
        .await?
        .expect("synthetic database returns a date key");
    for row in &rows {
        let references: serde_json::Value =
            serde_json::from_str(&row.references_json).expect("birthday queue references are valid JSON");
        assert_eq!(references["user_id"], row.requester_id);
        assert_eq!(references["date_key"], date_key);
        assert_eq!(references.as_object().map(serde_json::Map::len), Some(2));
        assert!(!row.references_json.contains("Synthetic"));
    }

    let rerun = run_command();
    assert!(
        rerun.status.success(),
        "birthday enqueue rerun failed: {}",
        String::from_utf8_lossy(&rerun.stderr)
    );
    assert!(String::from_utf8_lossy(&rerun.stdout).contains("Birthday notices scheduled: 0."));
    let count: i64 = laravel::db::query!("SELECT COUNT(*) FROM system_ai_request_queue")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(count, 2);
    Ok(())
}

async fn create_fixtures() -> laravel::Result<()> {
    laravel::db::query!("DROP TABLE IF EXISTS system_ai_request_queue, system_ai_settings, user_inbox, user_rh")
        .update()
        .await?;
    laravel::db::query!(
        "CREATE TABLE user_rh (id INT NOT NULL PRIMARY KEY, full_name VARCHAR(190) NOT NULL, tanggal_lahir_ic DATE NULL, is_active TINYINT(1) NOT NULL)"
    )
    .update()
    .await?;
    laravel::db::query!(
        "INSERT INTO user_rh (id, full_name, tanggal_lahir_ic, is_active) VALUES \
         (10, 'Synthetic Birthday A', DATE_SUB(CURDATE(), INTERVAL 30 YEAR), 1), \
         (11, 'Synthetic Birthday B', DATE_SUB(CURDATE(), INTERVAL 25 YEAR), 1), \
         (12, 'Synthetic Inactive Birthday', DATE_SUB(CURDATE(), INTERVAL 20 YEAR), 0), \
         (13, 'Synthetic Existing Birthday', DATE_SUB(CURDATE(), INTERVAL 22 YEAR), 1)"
    )
    .insert()
    .await?;
    laravel::db::query!(
        "CREATE TABLE user_inbox (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, user_id INT NOT NULL, title VARCHAR(190) NOT NULL, message TEXT NOT NULL, type VARCHAR(80) NOT NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP)"
    )
    .update()
    .await?;
    laravel::db::query!(
        "INSERT INTO user_inbox (user_id, title, message, type) VALUES (13, 'Existing', 'Synthetic existing notice', 'birthday_evening')"
    )
    .insert()
    .await?;
    Ok(())
}

async fn create_queue_fixtures() -> laravel::Result<()> {
    laravel::db::query!("CREATE TABLE system_ai_settings (id INT NOT NULL PRIMARY KEY, is_enabled TINYINT(1) NOT NULL, provider VARCHAR(40) NOT NULL, gemini_api_key VARCHAR(255) NULL, ai_max_queue_size INT NULL)")
        .update()
        .await?;
    laravel::db::query!("INSERT INTO system_ai_settings (id, is_enabled, provider, gemini_api_key, ai_max_queue_size) VALUES (1, 1, 'gemini', 'synthetic-provider-key', 50)")
        .insert()
        .await?;
    laravel::db::query!(
        "CREATE TABLE system_ai_request_queue (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, job_type VARCHAR(80) NOT NULL, requester_id INT NOT NULL, feature_label VARCHAR(150) NOT NULL, references_json MEDIUMTEXT NOT NULL, status ENUM('queued','running','completed','failed') NOT NULL, dedupe_key CHAR(64) NOT NULL, active_dedupe_key CHAR(64) NULL, UNIQUE KEY active_dedupe_unique (active_dedupe_key))"
    )
    .update()
    .await?;
    Ok(())
}

fn run_command() -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_ems2_rust"))
        .arg("ai-queue:enqueue-birthday-notices")
        .env("APP_ENV", "testing")
        .env("CACHE_STORE", "memory")
        .env("DB_CONNECTION", "mysql")
        .env(
            "DATABASE_URL",
            std::env::var("EMS2_BIRTHDAY_QUEUE_TEST_DATABASE_URL").unwrap(),
        )
        .output()
        .expect("birthday enqueue command should run")
}

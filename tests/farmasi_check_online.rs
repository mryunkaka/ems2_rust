fn farmasi_test_url() -> String {
    let url = std::env::var("FARMASI_ONLINE_TEST_DATABASE_URL")
        .expect("FARMASI_ONLINE_TEST_DATABASE_URL must point to a dedicated synthetic database");
    assert!(
        url.starts_with("mysql://")
            && (url.contains("@127.0.0.1:") || url.contains("@localhost:"))
            && url.ends_with("/ems2_farmasi_online_test"),
        "online check fixtures may only use loopback ems2_farmasi_online_test"
    );
    url
}

#[test]
fn check_online_applies_due_transitions_and_is_idempotent() -> laravel::Result<()> {
    laravel::testing::__run(async {
        let database_url = farmasi_test_url();
        let application = app::configure()
            .for_testing(env!("CARGO_MANIFEST_DIR"))
            .with_envs([
                ("APP_ENV", "testing".to_owned()),
                ("CACHE_STORE", "memory".to_owned()),
                ("DB_CONNECTION", "mysql".to_owned()),
                ("DATABASE_URL", database_url.clone()),
            ])
            .create();
        application
            .scope(async || run_check_online_test(&database_url).await)
            .await
    })
}

async fn run_check_online_test(database_url: &str) -> laravel::Result<()> {
    create_fixtures().await?;
    let output = run_command(database_url);
    assert!(
        output.status.success(),
        "check-online failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("max_duty_offline=1"),
        "unexpected aggregate report: {stdout}"
    );
    assert!(
        stdout.contains("idle_warnings=1"),
        "unexpected aggregate report: {stdout}"
    );
    assert!(
        stdout.contains("deadline_offline=1"),
        "unexpected aggregate report: {stdout}"
    );
    assert!(
        stdout.contains("pushes_skipped=3"),
        "missing VAPID config should skip pending notifications"
    );

    let offline: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM user_farmasi_status WHERE status = 'offline' AND user_id IN (42, 44)"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    assert_eq!(offline, 2);
    let idle_deadline: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM user_farmasi_status WHERE user_id = 43 AND auto_offline_at BETWEEN DATE_ADD(NOW(), INTERVAL 1 MINUTE) AND DATE_ADD(NOW(), INTERVAL 3 MINUTE)")
        .scalar().await?.unwrap_or_default();
    assert_eq!(idle_deadline, 1);
    let closed_sessions: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM user_farmasi_sessions WHERE user_id IN (42, 44) AND session_end IS NOT NULL AND end_reason = 'auto_offline'")
        .scalar().await?.unwrap_or_default();
    assert_eq!(closed_sessions, 2);
    let inbox_entries: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM user_inbox WHERE user_id IN (42, 44)")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(inbox_entries, 2);

    let second = run_command(database_url);
    assert!(
        second.status.success(),
        "second run failed: {}",
        String::from_utf8_lossy(&second.stderr)
    );
    let second_stdout = String::from_utf8_lossy(&second.stdout);
    assert!(
        second_stdout.contains("max_duty_offline=0"),
        "transition repeated: {second_stdout}"
    );
    assert!(
        second_stdout.contains("idle_warnings=0"),
        "warning repeated: {second_stdout}"
    );
    assert!(
        second_stdout.contains("deadline_offline=0"),
        "deadline transition repeated: {second_stdout}"
    );
    Ok(())
}

fn run_command(database_url: &str) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_ems2_rust"))
        .arg("farmasi:check-online")
        .env("APP_ENV", "testing")
        .env("CACHE_STORE", "memory")
        .env("DB_CONNECTION", "mysql")
        .env("DATABASE_URL", database_url)
        .env("WEB_PUSH_SUBJECT", "")
        .env("WEB_PUSH_PUBLIC_KEY", "")
        .env("WEB_PUSH_PRIVATE_KEY", "")
        .output()
        .expect("Rust command should run")
}

async fn create_fixtures() -> laravel::Result<()> {
    laravel::db::query!("DROP TABLE IF EXISTS user_push_subscriptions, user_farmasi_notifications, user_inbox, farmasi_activities, user_farmasi_sessions, user_farmasi_status, farmasi_online_settings, user_rh")
        .update().await?;
    laravel::db::query!("CREATE TABLE user_rh (id INT NOT NULL PRIMARY KEY, full_name VARCHAR(100) NOT NULL)")
        .update()
        .await?;
    laravel::db::query!("INSERT INTO user_rh (id, full_name) VALUES (42, 'Synthetic Duty Tester'), (43, 'Synthetic Idle Tester'), (44, 'Synthetic Deadline Tester'), (45, 'Synthetic Active Tester')")
        .insert().await?;
    laravel::db::query!("CREATE TABLE farmasi_online_settings (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, max_duty_minutes INT NOT NULL)")
        .update().await?;
    laravel::db::query!("INSERT INTO farmasi_online_settings (max_duty_minutes) VALUES (60)")
        .insert()
        .await?;
    laravel::db::query!("CREATE TABLE user_farmasi_status (user_id INT NOT NULL PRIMARY KEY, status VARCHAR(20) NOT NULL, last_activity_at DATETIME NULL, auto_offline_at DATETIME NULL, current_session_number INT NULL, updated_at DATETIME NULL)")
        .update().await?;
    laravel::db::query!("INSERT INTO user_farmasi_status (user_id, status, last_activity_at, auto_offline_at) VALUES (42, 'online', NOW(), NULL), (43, 'online', DATE_SUB(NOW(), INTERVAL 31 MINUTE), NULL), (44, 'online', NOW(), DATE_SUB(NOW(), INTERVAL 1 SECOND)), (45, 'online', NOW(), DATE_ADD(NOW(), INTERVAL 12 MINUTE))")
        .insert().await?;
    laravel::db::query!("CREATE TABLE user_farmasi_sessions (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, user_id INT NOT NULL, session_start DATETIME NOT NULL, session_end DATETIME NULL, duration_seconds INT NULL, end_reason VARCHAR(30) NULL, ended_by_user_id INT NULL)")
        .update().await?;
    laravel::db::query!("INSERT INTO user_farmasi_sessions (user_id, session_start) VALUES (42, DATE_SUB(NOW(), INTERVAL 61 MINUTE)), (43, DATE_SUB(NOW(), INTERVAL 31 MINUTE)), (44, DATE_SUB(NOW(), INTERVAL 10 MINUTE)), (45, NOW())")
        .insert().await?;
    laravel::db::query!("CREATE TABLE farmasi_activities (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, activity_type VARCHAR(50) NOT NULL, medic_user_id INT NULL, medic_name VARCHAR(100) NOT NULL, description TEXT NOT NULL, created_at DATETIME NULL DEFAULT CURRENT_TIMESTAMP)")
        .update().await?;
    laravel::db::query!("CREATE TABLE user_inbox (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, user_id INT NOT NULL, title VARCHAR(150) NOT NULL, message TEXT NOT NULL, type VARCHAR(50) NULL, is_read TINYINT(1) NOT NULL DEFAULT 0, created_at DATETIME NULL)")
        .update().await?;
    laravel::db::query!("CREATE TABLE user_farmasi_notifications (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, user_id INT NOT NULL, type VARCHAR(50) NOT NULL, message VARCHAR(255) NOT NULL, is_read TINYINT(1) NOT NULL DEFAULT 0, created_at DATETIME NOT NULL)")
        .update().await?;
    laravel::db::query!("CREATE TABLE user_push_subscriptions (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, user_id INT NOT NULL, endpoint VARCHAR(512) NOT NULL, p256dh TEXT NOT NULL, auth TEXT NOT NULL)")
        .update().await?;
    Ok(())
}

fn test_database_url(database_name: &str) -> String {
    let configured_url = std::env::var("DATABASE_URL").expect("URL database tes disediakan");
    let (url_prefix, _) = configured_url
        .rsplit_once('/')
        .expect("URL MySQL memiliki nama database");
    format!("{url_prefix}/{database_name}")
}

fn run_cleanup(database_url: &str) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_ems2_rust"))
        .arg("farmasi:cleanup")
        .env("DB_CONNECTION", "mysql")
        .env("DATABASE_URL", database_url)
        .output()
        .expect("perintah Rust dapat dijalankan")
}

#[test]
fn command_skips_missing_tables_and_removes_only_legacy_cleanup_targets() -> laravel::Result<()> {
    laravel::testing::__run(async {
        let application = app::testing::create();
        application.scope(async || run_cleanup_test().await).await
    })
}

async fn run_cleanup_test() -> laravel::Result<()> {
    let database_name: String = laravel::db::query!("SELECT DATABASE() AS name")
        .scalar()
        .await?
        .expect("tes memakai database terisolasi");
    let database_url = test_database_url(&database_name);

    let empty_output = run_cleanup(&database_url);
    assert!(
        empty_output.status.success(),
        "perintah tanpa tabel opsional gagal: {}",
        String::from_utf8_lossy(&empty_output.stderr)
    );
    assert!(String::from_utf8_lossy(&empty_output.stdout).contains("activities_deleted=0, quiz_questions_deleted=0"));

    laravel::db::query!(
        "CREATE TABLE farmasi_activities (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, created_at DATETIME NULL)"
    )
    .update()
    .await?;
    laravel::db::query!(
        "CREATE TABLE farmasi_quiz_sessions (id BIGINT UNSIGNED NOT NULL PRIMARY KEY, completed_at DATETIME NULL, pass_status VARCHAR(20) NOT NULL)"
    )
    .update()
    .await?;
    laravel::db::query!(
        "CREATE TABLE farmasi_quiz_session_questions (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, session_id BIGINT UNSIGNED NOT NULL)"
    )
    .update()
    .await?;

    laravel::db::query!(
        "INSERT INTO farmasi_activities (created_at) VALUES (DATE_SUB(NOW(), INTERVAL 15 DAY)), (NOW())"
    )
    .insert()
    .await?;
    laravel::db::query!(
        "INSERT INTO farmasi_quiz_sessions (id, completed_at, pass_status) VALUES (1, NOW(), 'passed'), (2, NOW(), 'failed'), (3, NULL, 'passed'), (4, NOW(), 'pending')"
    )
    .insert()
    .await?;
    laravel::db::query!("INSERT INTO farmasi_quiz_session_questions (session_id) VALUES (1), (2), (3), (4)")
        .insert()
        .await?;

    let output = run_cleanup(&database_url);
    assert!(
        output.status.success(),
        "perintah cleanup gagal: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("activities_deleted=1, quiz_questions_deleted=2"));
    assert!(!stdout.contains("farmasi_activities"));

    let activities: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM farmasi_activities")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(activities, 1);
    let remaining_questions: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM farmasi_quiz_session_questions")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(remaining_questions, 2);
    let remaining_targets: i64 =
        laravel::db::query!("SELECT COUNT(*) AS total FROM farmasi_quiz_session_questions WHERE session_id IN (3, 4)")
            .scalar()
            .await?
            .unwrap_or_default();
    assert_eq!(remaining_targets, 2);

    Ok(())
}

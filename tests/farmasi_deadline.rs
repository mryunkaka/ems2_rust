use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;

fn user() -> app::models::User {
    app::models::User {
        id: 42,
        full_name: "Synthetic Pharmacy Staff".to_owned(),
        pin: PasswordHash::from("synthetic-hash"),
        role: "Staff".to_owned(),
        division: Some("Medis".to_owned()),
        unit_code: Some("roxwood".to_owned()),
        can_view_all_units: Some(false),
        position: Some("trainee".to_owned()),
        is_verified: true,
        is_active: true,
        remember_token: None,
    }
}

async fn create_status_table() -> laravel::Result<()> {
    laravel::db::query!(
        "CREATE TABLE user_farmasi_status (user_id INT NOT NULL PRIMARY KEY, status ENUM('online','offline') NOT NULL DEFAULT 'offline', last_activity_at DATETIME NOT NULL, last_confirm_at DATETIME NULL, auto_offline_at DATETIME NULL, created_at DATETIME NULL DEFAULT CURRENT_TIMESTAMP, updated_at DATETIME NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP, current_session_number INT NULL DEFAULT 0)"
    )
    .update()
    .await?;
    Ok(())
}

#[laravel::test]
async fn deadline_returns_only_a_positive_countdown_for_an_online_user(app: Application) -> laravel::Result<()> {
    create_status_table().await?;
    let user_id = 42;
    laravel::db::query!(
        "INSERT INTO user_farmasi_status (user_id, status, last_activity_at, auto_offline_at) VALUES ({user_id}, 'online', NOW(), DATE_ADD(NOW(), INTERVAL 180 SECOND))"
    )
    .insert()
    .await?;

    let response = app.get("/actions/get_farmasi_deadline.php").acting_as(&user()).await;
    response.assert_ok();
    assert_eq!(
        response.header("cache-control"),
        Some("no-store, no-cache, must-revalidate")
    );
    let active = response.json();
    assert_eq!(active["active"], true);
    assert!(
        active["remaining"]
            .as_i64()
            .is_some_and(|seconds| (1..=180).contains(&seconds))
    );
    assert!(active.get("auto_offline_at").is_none());

    laravel::db::query!("UPDATE user_farmasi_status SET status = 'offline' WHERE user_id = {user_id}")
        .update()
        .await?;
    let offline = app
        .get("/actions/get_farmasi_deadline.php")
        .acting_as(&user())
        .await
        .assert_ok()
        .json();
    assert_eq!(offline, serde_json::json!({ "active": false }));

    laravel::db::query!("UPDATE user_farmasi_status SET status = 'online', auto_offline_at = DATE_SUB(NOW(), INTERVAL 1 SECOND) WHERE user_id = {user_id}")
        .update()
        .await?;
    let expired = app
        .get("/actions/get_farmasi_deadline.php")
        .acting_as(&user())
        .await
        .assert_ok()
        .json();
    assert_eq!(expired, serde_json::json!({ "active": false }));

    for _ in 0..30 {
        app.get("/actions/get_farmasi_deadline.php")
            .acting_as(&user())
            .with_ip([127, 0, 0, 9])
            .await
            .assert_ok();
    }
    let blocked = app
        .get("/actions/get_farmasi_deadline.php")
        .acting_as(&user())
        .with_ip([127, 0, 0, 9])
        .await;
    assert_eq!(blocked.status(), 429);
    assert!(
        blocked
            .header("retry-after")
            .and_then(|value| value.parse::<u64>().ok())
            .is_some_and(|seconds| seconds > 0)
    );
    let payload = blocked.json();
    assert_eq!(payload["success"], false);
    assert_eq!(payload["message"], "Pengecekan deadline terlalu sering.");
    assert!(payload["retry_after"].as_u64().is_some_and(|seconds| seconds > 0));

    app.get("/actions/get_farmasi_deadline.php")
        .acting_as(&user())
        .with_ip([127, 0, 0, 10])
        .await
        .assert_ok();
    let mut other_user = user();
    other_user.id = 43;
    app.get("/actions/get_farmasi_deadline.php")
        .acting_as(&other_user)
        .with_ip([127, 0, 0, 9])
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn deadline_requires_an_authenticated_session(app: Application) {
    app.get("/actions/get_farmasi_deadline.php")
        .await
        .assert_redirect_contains("/login");
}

use app::models::User;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;
use serde_json::json;

fn push_test_app() -> Application {
    let database_url = std::env::var("EMS2_PUSH_TEST_DATABASE_URL")
        .expect("EMS2_PUSH_TEST_DATABASE_URL must point to isolated synthetic push fixtures");
    assert!(
        database_url.starts_with("mysql://")
            && (database_url.contains("@127.0.0.1:") || database_url.contains("@localhost:"))
            && database_url.ends_with("/ems2_push_sub_test"),
        "push subscription fixtures may only use loopback ems2_push_sub_test"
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
        full_name: format!("Synthetic Push User {id}"),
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

fn subscription(p256dh: &str, auth: &str, endpoint: &str) -> serde_json::Value {
    json!({ "endpoint": endpoint, "keys": { "p256dh": p256dh, "auth": auth } })
}

async fn create_table() -> laravel::Result<()> {
    laravel::db::query!("DROP TABLE IF EXISTS user_push_subscriptions")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE user_push_subscriptions (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, user_id INT NOT NULL, endpoint VARCHAR(512) NOT NULL, p256dh TEXT NOT NULL, auth TEXT NOT NULL, created_at DATETIME NULL DEFAULT CURRENT_TIMESTAMP, updated_at DATETIME NULL, UNIQUE KEY uniq_user_endpoint (user_id, endpoint))")
        .update().await?;
    Ok(())
}

#[laravel::test(app = push_test_app)]
async fn push_subscriptions_are_validated_user_scoped_and_upserted(app: Application) -> laravel::Result<()> {
    create_table().await?;
    let endpoint = "https://fcm.googleapis.com/fcm/send/synthetic-subscription";
    let p256dh = URL_SAFE_NO_PAD.encode([7_u8; 65]);
    let auth = URL_SAFE_NO_PAD.encode([9_u8; 16]);
    let response = app
        .post("/actions/save_push_subscription.php")
        .acting_as(&user(42))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(subscription(&p256dh, &auth, endpoint))
        .await;
    response.assert_ok();
    response.assert_see("OK");
    assert_eq!(response.header("content-type"), Some("text/plain; charset=UTF-8"));

    let updated_key = URL_SAFE_NO_PAD.encode([8_u8; 65]);
    app.post("/actions/save_push_subscription.php")
        .acting_as(&user(42))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(subscription(&updated_key, &auth, endpoint))
        .await
        .assert_ok();
    let count: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM user_push_subscriptions WHERE user_id = 42 AND endpoint = {endpoint}"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    let other_user_count: i64 =
        laravel::db::query!("SELECT COUNT(*) AS total FROM user_push_subscriptions WHERE user_id = 43")
            .scalar()
            .await?
            .unwrap_or_default();
    let stored_key: String =
        laravel::db::query!("SELECT p256dh FROM user_push_subscriptions WHERE user_id = 42 AND endpoint = {endpoint}")
            .scalar()
            .await?
            .expect("synthetic subscription exists");
    assert_eq!(count, 1);
    assert_eq!(other_user_count, 0);
    assert_eq!(stored_key, updated_key);

    app.post("/actions/save_push_subscription.php")
        .acting_as(&user(42))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(subscription(&p256dh, &auth, "https://127.0.0.1/internal"))
        .await
        .assert_status(400);
    app.post("/actions/save_push_subscription.php")
        .acting_as(&user(42))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(subscription("bad", "bad", endpoint))
        .await
        .assert_status(400);
    let long_endpoint = format!("https://fcm.googleapis.com/{}", "x".repeat(520));
    app.post("/actions/save_push_subscription.php")
        .acting_as(&user(42))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(subscription(&p256dh, &auth, &long_endpoint))
        .await
        .assert_status(422);
    app.post("/actions/save_push_subscription.php")
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(subscription(&p256dh, &auth, endpoint))
        .await
        .assert_status(401);
    app.post("/actions/save_push_subscription.php")
        .acting_as(&user(42))
        .header("sec-fetch-site", "cross-site")
        .header("x-csrf-token", "invalid-csrf-token")
        .json(subscription(&p256dh, &auth, endpoint))
        .await
        .assert_status(419);
    Ok(())
}

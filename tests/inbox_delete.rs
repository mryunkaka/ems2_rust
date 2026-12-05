use app::models::User;
use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;

fn inbox_test_app() -> Application {
    let database_url = std::env::var("EMS2_INBOX_TEST_DATABASE_URL")
        .expect("EMS2_INBOX_TEST_DATABASE_URL must point to isolated synthetic inbox fixtures");
    assert!(
        database_url.starts_with("mysql://")
            && (database_url.contains("@127.0.0.1:") || database_url.contains("@localhost:"))
            && database_url.ends_with("/ems2_inbox_test"),
        "inbox fixtures may only use loopback ems2_inbox_test"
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

fn user(id: i64, division: &str) -> User {
    User {
        id,
        full_name: format!("Synthetic Inbox User {id}"),
        pin: PasswordHash::from("synthetic-hash"),
        role: "Staff".to_owned(),
        division: Some(division.to_owned()),
        unit_code: Some("roxwood".to_owned()),
        can_view_all_units: Some(false),
        position: Some("Medic".to_owned()),
        is_verified: true,
        is_active: true,
        remember_token: None,
    }
}

async fn create_tables() -> laravel::Result<()> {
    laravel::db::query!("DROP TABLE IF EXISTS user_inbox_state, incoming_letters, meeting_minutes, user_inbox")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE user_inbox (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, user_id BIGINT UNSIGNED NOT NULL, title VARCHAR(150) NOT NULL, message TEXT NOT NULL, type VARCHAR(50) NULL, is_read TINYINT(1) NOT NULL DEFAULT 0, created_at DATETIME NULL)")
        .update().await?;
    laravel::db::query!("INSERT INTO user_inbox (id, user_id, title, message) VALUES (100, 42, 'Synthetic own', 'Fixture'), (101, 43, 'Synthetic other', 'Fixture')")
        .insert().await?;
    laravel::db::query!("CREATE TABLE incoming_letters (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, target_user_id BIGINT UNSIGNED NOT NULL, division_scope VARCHAR(100) NULL)")
        .update().await?;
    laravel::db::query!("INSERT INTO incoming_letters (id, target_user_id, division_scope) VALUES (201, 42, 'All Divisi'), (202, 43, 'Medis'), (203, 42, 'Executive')")
        .insert().await?;
    laravel::db::query!("CREATE TABLE meeting_minutes (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, division_scope VARCHAR(100) NULL)")
        .update().await?;
    laravel::db::query!("INSERT INTO meeting_minutes (id, division_scope) VALUES (301, 'All Divisi'), (302, 'Medis'), (303, 'Executive')")
        .insert().await?;
    laravel::db::query!("CREATE TABLE user_inbox_state (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, user_id BIGINT UNSIGNED NOT NULL, item_type VARCHAR(32) NOT NULL, item_id BIGINT UNSIGNED NOT NULL, is_read TINYINT(1) NOT NULL DEFAULT 0, is_deleted TINYINT(1) NOT NULL DEFAULT 0, read_at DATETIME NULL, deleted_at DATETIME NULL, UNIQUE KEY uniq_user_inbox_state (user_id, item_type, item_id))")
        .update().await?;
    Ok(())
}

#[laravel::test(app = inbox_test_app)]
async fn inbox_deletion_is_user_scoped_and_bulk_hides_only_visible_division_items(
    app: Application,
) -> laravel::Result<()> {
    create_tables().await?;
    laravel::db::query!("INSERT INTO user_inbox (id, user_id, title, message, type, is_read, created_at) VALUES (102, 42, 'Synthetic old system', 'Fixture', 'system', 0, DATE_SUB(NOW(), INTERVAL 29 DAY)), (103, 42, 'Synthetic protected notice', 'Fixture', 'disciplinary_case', 0, DATE_SUB(NOW(), INTERVAL 29 DAY))")
        .insert().await?;

    let listing = app
        .get("/actions/get_inbox.php")
        .acting_as(&user(42, "Medical"))
        .await
        .assert_ok()
        .json();
    assert_eq!(listing["unread"], 1);
    assert_eq!(listing["items"].as_array().unwrap().len(), 2);
    let listed_ids: Vec<i64> = listing["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["item_id"].as_i64().unwrap())
        .collect();
    assert!(listed_ids.contains(&100));
    assert!(listed_ids.contains(&103), "protected disciplinary notice is retained");
    let personal_item = listing["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["item_id"] == 100)
        .unwrap();
    assert_eq!(personal_item["source_type"], "user_inbox");
    assert_eq!(personal_item["badge"], "SYSTEM");
    let expired_count: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM user_inbox WHERE id = 102")
        .scalar()
        .await?
        .unwrap_or_default();
    let protected_read: i64 = laravel::db::query!("SELECT is_read FROM user_inbox WHERE id = 103")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(expired_count, 0, "ordinary notifications older than 28 days are purged");
    assert_eq!(protected_read, 1, "notifications older than 14 days become read");

    let read_personal = app
        .post("/actions/read_inbox.php")
        .acting_as(&user(42, "Medical"))
        .form([("_token", "synthetic-csrf-token"), ("item_id", "100")])
        .await
        .assert_ok()
        .json();
    assert_eq!(read_personal["success"], true);
    let personal_read: i64 = laravel::db::query!("SELECT is_read FROM user_inbox WHERE id = 100 AND user_id = 42")
        .scalar()
        .await?
        .unwrap_or_default();
    let other_personal_read: i64 =
        laravel::db::query!("SELECT is_read FROM user_inbox WHERE id = 101 AND user_id = 43")
            .scalar()
            .await?
            .unwrap_or_default();
    assert_eq!(personal_read, 1);
    assert_eq!(other_personal_read, 0);

    let read_letter = app
        .post("/actions/read_inbox.php")
        .acting_as(&user(42, "Medical"))
        .form([
            ("_token", "synthetic-csrf-token"),
            ("item_id", "201"),
            ("source_type", "incoming_letter"),
        ])
        .await
        .assert_ok()
        .json();
    assert_eq!(read_letter["success"], true);
    laravel::db::query!("INSERT INTO incoming_letters (id, target_user_id, division_scope) VALUES (204, 43, 'Medis'), (205, 43, 'Executive')")
        .insert()
        .await?;
    laravel::db::query!("INSERT INTO meeting_minutes (id, division_scope) VALUES (304, 'Medis'), (305, 'Executive')")
        .insert()
        .await?;
    let read_all = app
        .post("/actions/read_inbox.php")
        .acting_as(&user(42, "Medical"))
        .form([("_token", "synthetic-csrf-token"), ("bulk_action", "mark_all")])
        .await
        .assert_ok()
        .json();
    assert_eq!(read_all["success"], true);
    let visible_read: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM user_inbox_state WHERE user_id = 42 AND is_read = 1 AND ((item_type = 'incoming_letter' AND item_id IN (201, 202, 204)) OR (item_type = 'meeting_minutes' AND item_id IN (301, 302, 304)))")
        .scalar()
        .await?
        .unwrap_or_default();
    let hidden_state: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM user_inbox_state WHERE user_id = 42 AND item_id IN (203, 205, 303, 305)"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    assert_eq!(visible_read, 6);
    assert_eq!(hidden_state, 0);

    let bulk = app
        .post("/actions/delete_inbox.php")
        .acting_as(&user(42, "Medical"))
        .form([("_token", "synthetic-csrf-token"), ("bulk_action", "delete_all")])
        .await
        .assert_ok()
        .json();
    assert_eq!(bulk["success"], true);

    let remaining_inbox: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM user_inbox WHERE user_id = 42")
        .scalar()
        .await?
        .unwrap_or_default();
    let other_user_inbox: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM user_inbox WHERE user_id = 43")
        .scalar()
        .await?
        .unwrap_or_default();
    let visible_state: i64 =
        laravel::db::query!("SELECT COUNT(*) AS total FROM user_inbox_state WHERE user_id = 42 AND is_deleted = 1")
            .scalar()
            .await?
            .unwrap_or_default();
    let out_of_division_state: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM user_inbox_state WHERE user_id = 42 AND item_id IN (203, 303)"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    assert_eq!(remaining_inbox, 0);
    assert_eq!(other_user_inbox, 1);
    assert_eq!(visible_state, 6);
    assert_eq!(out_of_division_state, 0);

    let deleted = app
        .post("/actions/delete_inbox.php")
        .acting_as(&user(42, "Medical"))
        .form([("_token", "synthetic-csrf-token"), ("item_id", "101")])
        .await
        .assert_ok()
        .json();
    assert_eq!(deleted["success"], true);
    let other_user_inbox: i64 =
        laravel::db::query!("SELECT COUNT(*) AS total FROM user_inbox WHERE id = 101 AND user_id = 43")
            .scalar()
            .await?
            .unwrap_or_default();
    assert_eq!(other_user_inbox, 1);

    let invalid = app
        .post("/actions/delete_inbox.php")
        .acting_as(&user(42, "Medical"))
        .form([
            ("_token", "synthetic-csrf-token"),
            ("source_type", "unknown"),
            ("item_id", "999"),
        ])
        .await
        .assert_ok()
        .json();
    assert_eq!(invalid["success"], false);

    app.post("/actions/delete_inbox.php")
        .form([("_token", "synthetic-csrf-token"), ("item_id", "100")])
        .await
        .assert_redirect_contains("/login");
    app.post("/actions/delete_inbox.php")
        .acting_as(&user(42, "Medical"))
        .header("sec-fetch-site", "cross-site")
        .form([("_token", "invalid-csrf-token"), ("item_id", "100")])
        .await
        .assert_status(419);
    let invalid_read = app
        .post("/actions/read_inbox.php")
        .acting_as(&user(42, "Medical"))
        .form([
            ("_token", "synthetic-csrf-token"),
            ("item_id", "201"),
            ("source_type", "unknown"),
        ])
        .await
        .assert_ok()
        .json();
    assert_eq!(invalid_read["success"], false);
    app.post("/actions/read_inbox.php")
        .form([("_token", "synthetic-csrf-token"), ("item_id", "100")])
        .await
        .assert_redirect_contains("/login");
    app.post("/actions/read_inbox.php")
        .acting_as(&user(42, "Medical"))
        .header("sec-fetch-site", "cross-site")
        .form([("_token", "invalid-csrf-token"), ("item_id", "100")])
        .await
        .assert_status(419);
    Ok(())
}

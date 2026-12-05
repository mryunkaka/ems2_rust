use app::models::User;
use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;

fn birthday_notices_test_app() -> Application {
    let database_url = std::env::var("EMS2_BIRTHDAY_NOTICES_TEST_DATABASE_URL")
        .expect("EMS2_BIRTHDAY_NOTICES_TEST_DATABASE_URL must target a loopback synthetic database");
    assert!(
        database_url.starts_with("mysql://")
            && database_url.contains("@127.0.0.1:")
            && database_url.ends_with("/ems2_birthday_notices_test"),
        "birthday notice fixtures may only use loopback ems2_birthday_notices_test"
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
        full_name: format!("Synthetic Birthday User {id}"),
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

async fn create_fixture() -> laravel::Result<()> {
    laravel::db::query!("DROP TABLE IF EXISTS user_rh").update().await?;
    laravel::db::query!("CREATE TABLE user_rh (id INT NOT NULL PRIMARY KEY, full_name VARCHAR(150) NULL, position VARCHAR(80) NULL, division VARCHAR(100) NULL, is_active TINYINT(1) NOT NULL, tanggal_lahir_ic DATE NULL)")
        .update().await?;
    laravel::db::query!("INSERT INTO user_rh (id, full_name, position, division, is_active, tanggal_lahir_ic) VALUES (1, 'Synthetic Self Celebrant', 'Medic', 'Medis', 1, DATE_SUB(CURDATE(), INTERVAL 30 YEAR)), (2, 'Synthetic Viewer', 'Medic', 'Medis', 1, DATE_SUB(CURDATE(), INTERVAL 30 YEAR) + INTERVAL 1 DAY), (3, 'Synthetic Celebrant', 'general_practitioner', 'divisi medis', 1, DATE_SUB(CURDATE(), INTERVAL 25 YEAR)), (4, 'Synthetic Inactive', 'paramedic', 'Medis', 0, DATE_SUB(CURDATE(), INTERVAL 20 YEAR))")
        .insert().await?;
    Ok(())
}

#[laravel::test(app = birthday_notices_test_app)]
async fn birthday_notices_match_today_scope_and_self_celebrant_rule(app: Application) -> laravel::Result<()> {
    create_fixture().await?;

    let response = app.get("/actions/birthday_notices.php").acting_as(&user(2)).await;
    response.assert_ok();
    assert_eq!(
        response.header("cache-control"),
        Some("private, no-store, max-age=0, must-revalidate")
    );
    let payload = response.json();
    assert_eq!(payload["success"], true);
    assert!(payload["date_key"].as_str().is_some());
    let items = payload["items"].as_array().expect("items is a JSON array");
    assert_eq!(items.len(), 2);
    assert!(items.iter().all(|item| item["id"] != 4));
    let celebrant = items
        .iter()
        .find(|item| item["id"] == 3)
        .expect("active celebrant remains visible");
    assert_eq!(celebrant["name"], "Synthetic Celebrant");
    assert_eq!(celebrant["position"], "Dokter Umum");
    assert_eq!(celebrant["division"], "Medis");
    assert!(celebrant["birthday_label"].as_str().is_some());
    assert!(celebrant["zodiac"].as_str().is_some());

    let celebrating = app
        .get("/actions/birthday_notices.php")
        .acting_as(&user(1))
        .await
        .assert_ok()
        .json();
    assert_eq!(celebrating["items"], serde_json::json!([]));
    Ok(())
}

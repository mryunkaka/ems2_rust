use app::models::User;
use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;

fn search_medic_test_app() -> Application {
    let database_url = std::env::var("EMS2_MEDIC_SEARCH_TEST_DATABASE_URL")
        .expect("EMS2_MEDIC_SEARCH_TEST_DATABASE_URL must target a loopback synthetic fixture");
    assert!(
        database_url.starts_with("mysql://")
            && (database_url.contains("@127.0.0.1:") || database_url.contains("@localhost:"))
            && database_url.ends_with("/ems2_medic_search_test"),
        "medic search fixtures may only use loopback ems2_medic_search_test"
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

fn user() -> User {
    User {
        id: 9002,
        full_name: "Synthetic Medic Search User".to_owned(),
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
    laravel::db::query!("CREATE TABLE user_rh (id INT NOT NULL PRIMARY KEY, full_name VARCHAR(150) NULL, position VARCHAR(80) NULL, is_active TINYINT(1) NOT NULL)")
        .update()
        .await?;
    for id in 1..=12 {
        let name = format!("Synthetic Medic {id:02}");
        laravel::db::query!(
            "INSERT INTO user_rh (id, full_name, position, is_active) VALUES ({id}, {name}, 'specialist', 1)"
        )
        .insert()
        .await?;
    }
    laravel::db::query!("INSERT INTO user_rh (id, full_name, position, is_active) VALUES (13, 'Synthetic Inactive Medic', 'specialist', 0), (14, 'Synthetic Null Name', NULL, 1)")
        .insert()
        .await?;
    Ok(())
}

#[laravel::test(app = search_medic_test_app)]
async fn medic_search_matches_legacy_shape_filters_order_and_limit(app: Application) -> laravel::Result<()> {
    create_fixture().await?;

    let short = app
        .get("/actions/search_medic.php?q=x")
        .acting_as(&user())
        .await
        .assert_ok()
        .json();
    assert_eq!(short, serde_json::json!({"success": false, "medics": []}));

    let result = app
        .get("/actions/search_medic.php?q=synthetic")
        .acting_as(&user())
        .await
        .assert_ok()
        .json();
    assert_eq!(result["success"], true);
    let medics = result["medics"].as_array().unwrap();
    assert_eq!(medics.len(), 10);
    assert_eq!(medics[0]["full_name"], "Synthetic Medic 01");
    assert_eq!(medics[9]["full_name"], "Synthetic Medic 10");
    assert!(!result.to_string().contains("Synthetic Medic 11"));
    assert!(!result.to_string().contains("Synthetic Inactive Medic"));
    assert!(!result.to_string().contains("Synthetic Null Name"));

    let guest = app
        .get("/actions/search_medic.php?q=synthetic")
        .await
        .assert_status(401)
        .json();
    assert_eq!(guest, serde_json::json!({"success": false, "message": "Unauthorized"}));
    Ok(())
}

use app::models::User;
use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;

fn search_dpjp_test_app() -> Application {
    let database_url = std::env::var("EMS2_DPJP_SEARCH_TEST_DATABASE_URL")
        .expect("EMS2_DPJP_SEARCH_TEST_DATABASE_URL must target a loopback synthetic fixture");
    assert!(
        database_url.starts_with("mysql://")
            && (database_url.contains("@127.0.0.1:") || database_url.contains("@localhost:"))
            && database_url.ends_with("/ems2_dpjp_search_test"),
        "DPJP search fixtures may only use loopback ems2_dpjp_search_test"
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
        id: 9001,
        full_name: "Synthetic DPJP Search User".to_owned(),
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
    laravel::db::query!("CREATE TABLE user_rh (id INT NOT NULL PRIMARY KEY, full_name VARCHAR(150) NOT NULL, position VARCHAR(80) NULL, is_active TINYINT(1) NOT NULL)")
        .update()
        .await?;
    for id in 1..=12 {
        let name = format!("Synthetic Doctor {id:02}");
        laravel::db::query!(
            "INSERT INTO user_rh (id, full_name, position, is_active) VALUES ({id}, {name}, 'specialist', 1)"
        )
        .insert()
        .await?;
    }
    laravel::db::query!("INSERT INTO user_rh (id, full_name, position, is_active) VALUES (13, 'Synthetic Assistant', '(Co.Ast)', 1), (14, 'Synthetic Pharmacist', 'pharmacist', 1), (15, 'Inactive Synthetic Doctor', 'specialist', 0)")
        .insert()
        .await?;
    Ok(())
}

#[laravel::test(app = search_dpjp_test_app)]
async fn search_dpjp_matches_legacy_filters_order_limit_and_authentication(app: Application) -> laravel::Result<()> {
    create_fixture().await?;

    app.get("/ajax/search_dpjp.php?q=x")
        .acting_as(&user())
        .await
        .assert_ok()
        .assert_json(serde_json::json!([]));

    let rows = app
        .get("/ajax/search_dpjp.php?q=synthetic")
        .acting_as(&user())
        .await
        .assert_ok()
        .json();
    assert_eq!(rows.as_array().unwrap().len(), 10);
    assert_eq!(rows[0]["full_name"], "Synthetic Assistant");
    assert_eq!(rows[0]["position_label"], "Co. Asst");
    assert_eq!(rows[1]["full_name"], "Synthetic Doctor 01");
    assert!(rows.to_string().contains("Synthetic Doctor 09"));
    assert!(!rows.to_string().contains("Synthetic Doctor 10"));
    assert!(!rows.to_string().contains("Synthetic Pharmacist"));
    assert!(!rows.to_string().contains("Inactive Synthetic Doctor"));

    let guest = app
        .get("/ajax/search_dpjp.php?q=synthetic")
        .await
        .assert_status(401)
        .json();
    assert_eq!(guest, serde_json::json!({"success": false, "message": "Unauthorized"}));
    Ok(())
}

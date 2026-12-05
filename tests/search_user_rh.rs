use app::models::User;
use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;

fn search_user_rh_test_app() -> Application {
    let database_url = std::env::var("EMS2_SEARCH_USER_RH_TEST_DATABASE_URL")
        .expect("EMS2_SEARCH_USER_RH_TEST_DATABASE_URL must target a loopback synthetic database");
    assert!(
        database_url.starts_with("mysql://")
            && database_url.contains("@127.0.0.1:")
            && database_url.ends_with("/ems2_search_user_rh_test"),
        "user directory fixtures may only use loopback ems2_search_user_rh_test"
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
        full_name: format!("Synthetic Directory Requester {id}"),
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
    laravel::db::query!("CREATE TABLE user_rh (id INT NOT NULL PRIMARY KEY, full_name VARCHAR(150) NULL, batch INT NULL, position VARCHAR(80) NULL, jenis_kelamin VARCHAR(20) NULL, division VARCHAR(100) NULL, is_active TINYINT(1) NOT NULL)")
        .update().await?;
    laravel::db::query!("INSERT INTO user_rh (id, full_name, batch, position, jenis_kelamin, division, is_active) VALUES (1, 'Synthetic Alice', 2, 'general_practitioner', 'Perempuan', 'medical', 1), (2, 'Synthetic Bob', 3, 'paramedic', 'Laki-laki', 'Executive', 1), (3, 'Synthetic Charlie', 4, '(Co.Ast)', 'Laki-laki', 'Divisi Medis', 1), (4, 'Synthetic Inactive', 5, 'specialist', 'Perempuan', 'Medis', 0), (5, 'Synthetic Doctor Two', 6, 'Dokter Spesialis', 'Perempuan', 'Forensic', 1), (6, 'Synthetic Assistant Two', 7, 'co_asst', 'Laki-laki', 'Secretary', 1), (7, 'Synthetic Doctor Three', 8, 'specialist', 'Laki-laki', 'Medis', 1), (8, 'Synthetic Assistant Three', 9, 'paramedic', 'Perempuan', 'Medis', 1), (9, 'Synthetic Person 09', 1, 'trainee', 'Laki-laki', 'Medis', 1), (10, 'Synthetic Person 10', 1, 'trainee', 'Perempuan', 'Medis', 1), (11, 'Synthetic Person 11', 1, 'trainee', 'Laki-laki', 'Medis', 1), (12, 'Synthetic Person 12', 1, 'trainee', 'Perempuan', 'Medis', 1)")
        .insert().await?;
    Ok(())
}

#[laravel::test(app = search_user_rh_test_app)]
async fn user_directory_search_preserves_scope_shape_and_rate_limit(app: Application) -> laravel::Result<()> {
    create_fixture().await?;

    let short = app
        .get("/ajax/search_user_rh.php?q=x")
        .acting_as(&user(9900))
        .await
        .assert_ok()
        .json();
    assert_eq!(short, serde_json::json!([]));

    let doctor_results = app
        .get("/ajax/search_user_rh.php?q=synthetic&scope=doctor")
        .acting_as(&user(9900))
        .await
        .assert_ok()
        .json();
    let doctors = doctor_results
        .as_array()
        .expect("legacy directory response is an array");
    assert_eq!(doctors.len(), 5);
    assert_eq!(doctors[0]["position"], "Dokter Umum");
    assert_eq!(doctors[0]["division"], "Medis");
    assert_eq!(doctors[1]["position"], "Co. Asst");
    assert!(!doctor_results.to_string().contains("Synthetic Inactive"));

    let assistants = app
        .get("/ajax/search_user_rh.php?q=synthetic&scope=assistant")
        .acting_as(&user(9900))
        .await
        .assert_ok()
        .json();
    let assistants = assistants.as_array().expect("legacy directory response is an array");
    assert_eq!(assistants.len(), 5);
    assert!(assistants.iter().any(|row| row["position"] == "Paramedic"));
    assert!(assistants.iter().any(|row| row["position"] == "Dokter Spesialis"));

    let all = app
        .get("/ajax/search_user_rh.php?q=synthetic&scope=all")
        .acting_as(&user(9900))
        .await
        .assert_ok()
        .json();
    assert_eq!(all.as_array().map(Vec::len), Some(10));

    for _ in 0..16 {
        app.get("/ajax/search_user_rh.php?q=x")
            .acting_as(&user(9900))
            .await
            .assert_ok();
    }
    let blocked = app.get("/ajax/search_user_rh.php?q=x").acting_as(&user(9900)).await;
    assert_eq!(blocked.status(), 429);
    let retry_after = blocked.header("retry-after").expect("429 includes Retry-After");
    assert!(retry_after.parse::<u64>().unwrap_or_default() > 0);
    let payload = blocked.json();
    assert_eq!(payload["success"], false);
    assert_eq!(payload["message"], "Pencarian terlalu sering. Coba lagi nanti.");
    assert!(payload["retry_after"].as_u64().is_some_and(|seconds| seconds > 0));

    app.get("/ajax/search_user_rh.php?q=x")
        .acting_as(&user(9900))
        .with_ip([127, 0, 0, 2])
        .await
        .assert_ok();
    app.get("/ajax/search_user_rh.php?q=x")
        .acting_as(&user(9901))
        .await
        .assert_ok();
    app.get("/ajax/search_user_rh.php?q=synthetic").await.assert_status(401);
    Ok(())
}

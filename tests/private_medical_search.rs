use app::models::User;
use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;

fn private_search_test_app() -> Application {
    let database_url = std::env::var("EMS2_PRIVATE_SEARCH_TEST_DATABASE_URL")
        .expect("EMS2_PRIVATE_SEARCH_TEST_DATABASE_URL must point to an isolated synthetic fixture");
    assert!(
        database_url.starts_with("mysql://")
            && (database_url.contains("@127.0.0.1:") || database_url.contains("@localhost:"))
            && database_url.ends_with("/ems2_private_search_test"),
        "private-medical-search tests may only use loopback ems2_private_search_test"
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

fn user(id: i64, name: &str, role: &str, division: Option<&str>) -> User {
    User {
        id,
        full_name: name.to_owned(),
        pin: PasswordHash::from("synthetic-hash"),
        role: role.to_owned(),
        division: division.map(str::to_owned),
        unit_code: Some("roxwood".to_owned()),
        can_view_all_units: Some(false),
        position: Some("Medic".to_owned()),
        is_verified: true,
        is_active: true,
        remember_token: None,
    }
}

async fn create_fixture() -> laravel::Result<()> {
    laravel::db::query!("DROP TABLE IF EXISTS medical_records, forensic_private_access_grants")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE forensic_private_access_grants (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, medic_user_id INT NOT NULL UNIQUE, can_view_all TINYINT(1) NOT NULL DEFAULT 0, can_create TINYINT(1) NOT NULL DEFAULT 0)")
        .update().await?;
    laravel::db::query!("CREATE TABLE medical_records (id BIGINT NOT NULL PRIMARY KEY, record_code VARCHAR(80) NULL, patient_name VARCHAR(150) NULL, patient_citizen_id VARCHAR(80) NULL, patient_dob DATE NULL, visibility_scope VARCHAR(40) NOT NULL DEFAULT 'standard', created_by BIGINT NULL, created_at DATETIME NOT NULL)")
        .update().await?;
    laravel::db::query!("INSERT INTO medical_records (id, record_code, patient_name, patient_citizen_id, patient_dob, visibility_scope, created_by, created_at) VALUES (1, 'SYN-PRIVATE-001', 'Synthetic Private Alpha', 'SYN-CITIZEN-001', '2000-01-02', 'forensic_private', 42, '2026-12-05 10:00:00'), (2, 'SYN-PRIVATE-002', 'Synthetic Private Beta', 'SYN-CITIZEN-002', '2001-02-03', 'forensic_private', 43, '2026-12-05 11:00:00'), (3, 'SYN-STANDARD-003', 'Synthetic Standard Gamma', 'SYN-CITIZEN-003', '2002-03-04', 'standard', 42, '2026-12-05 12:00:00'), (4, 'SYN-PRIVATE-004', 'Synthetic Private Delta', 'SYN-CITIZEN-004', '2003-04-05', 'forensic_private', 44, '2026-12-05 13:00:00')")
        .insert().await?;
    laravel::db::query!("INSERT INTO forensic_private_access_grants (medic_user_id, can_view_all, can_create) VALUES (44, 0, 1), (45, 1, 0), (46, 1, 1)")
        .insert().await?;
    Ok(())
}

#[laravel::test(app = private_search_test_app)]
async fn private_medical_search_enforces_native_grants_and_owner_scope(app: Application) -> laravel::Result<()> {
    create_fixture().await?;

    let native = app
        .get("/ajax/search_private_medical_records.php?q=synthetic")
        .acting_as(&user(42, "Synthetic Forensic Medic", "Staff", Some("Forensic")))
        .await;
    native.assert_ok();
    assert_eq!(
        native.header("cache-control"),
        Some("private, no-store, max-age=0, must-revalidate")
    );
    let native_rows = native.json();
    assert_eq!(native_rows.as_array().unwrap().len(), 3);
    assert_eq!(native_rows[0]["id"], 4);
    assert_eq!(native_rows[2]["patient_citizen_id"], "SYN-CITIZEN-001");

    let programmer = app
        .get("/ajax/search_private_medical_records.php?q=synthetic")
        .acting_as(&user(48, "Programmer Roxwood", "Staff", None))
        .await;
    programmer.assert_ok();
    assert_eq!(programmer.json().as_array().unwrap().len(), 3);

    let own_only = app
        .get("/ajax/search_private_medical_records.php?q=synthetic")
        .acting_as(&user(44, "Synthetic Granted Medic", "Staff", Some("Medis")))
        .await;
    own_only.assert_ok();
    assert_eq!(own_only.json().as_array().unwrap().len(), 1);
    assert_eq!(own_only.json()[0]["id"], 4);

    let own_private = app
        .get("/ajax/search_private_medical_records.php?q=SYN-PRIVATE")
        .acting_as(&user(42, "Synthetic Forensic Medic", "Staff", Some("Forensic")))
        .await;
    assert_eq!(own_private.json().as_array().unwrap().len(), 3);

    let all_grant = app
        .get("/ajax/search_private_medical_records.php?q=synthetic")
        .acting_as(&user(46, "Synthetic Granted Viewer", "Staff", Some("Medis")))
        .await;
    assert_eq!(all_grant.json().as_array().unwrap().len(), 3);

    let view_without_create = app
        .get("/ajax/search_private_medical_records.php?q=synthetic")
        .acting_as(&user(45, "Synthetic Read Only", "Staff", Some("Medis")))
        .await;
    view_without_create.assert_status(403);
    assert_eq!(
        view_without_create.json()["error"],
        "Akses Rekam Medis Private ditolak."
    );

    let no_grant = app
        .get("/ajax/search_private_medical_records.php?q=synthetic")
        .acting_as(&user(47, "Synthetic Unassigned", "Staff", Some("Medis")))
        .await;
    no_grant.assert_status(403);

    let too_short = app
        .get("/ajax/search_private_medical_records.php?q=x")
        .acting_as(&user(42, "Synthetic Forensic Medic", "Staff", Some("Forensic")))
        .await;
    too_short.assert_ok();
    assert_eq!(too_short.json(), serde_json::json!([]));

    app.get("/ajax/search_private_medical_records.php?q=synthetic")
        .await
        .assert_redirect_contains("/login");
    Ok(())
}

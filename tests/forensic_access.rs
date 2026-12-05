use app::models::User;
use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

fn forensic_access_test_app() -> Application {
    let database_url = std::env::var("EMS2_FORENSIC_ACCESS_TEST_DATABASE_URL")
        .expect("EMS2_FORENSIC_ACCESS_TEST_DATABASE_URL must point to an isolated synthetic fixture");
    assert!(
        database_url.starts_with("mysql://")
            && (database_url.contains("@127.0.0.1:") || database_url.contains("@localhost:"))
            && database_url.ends_with("/ems2_forensic_access_test"),
        "forensic-access tests may only use loopback ems2_forensic_access_test"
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

fn user(id: i64, name: &str, role: &str, division: &str) -> User {
    User {
        id,
        full_name: name.to_owned(),
        pin: PasswordHash::from("synthetic-hash"),
        role: role.to_owned(),
        division: Some(division.to_owned()),
        unit_code: Some("roxwood".to_owned()),
        can_view_all_units: Some(false),
        position: Some("Medic".to_owned()),
        is_verified: true,
        is_active: true,
        remember_token: None,
    }
}

async fn create_fixture() -> laravel::Result<()> {
    laravel::db::query!("DROP TABLE IF EXISTS forensic_private_access_grants, user_rh")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE user_rh (id INT NOT NULL PRIMARY KEY, full_name VARCHAR(150) NOT NULL, position VARCHAR(80) NULL, division VARCHAR(80) NULL)")
        .update()
        .await?;
    laravel::db::query!("INSERT INTO user_rh (id, full_name, position, division) VALUES (901, 'Synthetic Forensic Grant Target', 'Medic', 'Medis')")
        .insert()
        .await?;
    laravel::db::query!("CREATE TABLE forensic_private_access_grants (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, medic_user_id INT NOT NULL UNIQUE, medic_name_snapshot VARCHAR(150) NULL, can_view_all TINYINT(1) NOT NULL DEFAULT 0, can_view_own TINYINT(1) NOT NULL DEFAULT 0, can_create TINYINT(1) NOT NULL DEFAULT 0, can_edit TINYINT(1) NOT NULL DEFAULT 0, can_delete TINYINT(1) NOT NULL DEFAULT 0, can_view_forensic_medics TINYINT(1) NOT NULL DEFAULT 0, can_view_private_patients TINYINT(1) NOT NULL DEFAULT 0, can_view_visum_results TINYINT(1) NOT NULL DEFAULT 0, can_view_archive TINYINT(1) NOT NULL DEFAULT 0, patients_view_all TINYINT(1) NOT NULL DEFAULT 0, patients_view_own TINYINT(1) NOT NULL DEFAULT 0, patients_create TINYINT(1) NOT NULL DEFAULT 0, patients_edit TINYINT(1) NOT NULL DEFAULT 0, patients_delete TINYINT(1) NOT NULL DEFAULT 0, visum_view_all TINYINT(1) NOT NULL DEFAULT 0, visum_view_own TINYINT(1) NOT NULL DEFAULT 0, visum_create TINYINT(1) NOT NULL DEFAULT 0, visum_edit TINYINT(1) NOT NULL DEFAULT 0, visum_delete TINYINT(1) NOT NULL DEFAULT 0, archive_view_all TINYINT(1) NOT NULL DEFAULT 0, archive_view_own TINYINT(1) NOT NULL DEFAULT 0, archive_create TINYINT(1) NOT NULL DEFAULT 0, archive_edit TINYINT(1) NOT NULL DEFAULT 0, archive_delete TINYINT(1) NOT NULL DEFAULT 0, granted_by INT NULL, granted_by_name_snapshot VARCHAR(150) NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP)")
        .update()
        .await?;
    Ok(())
}

fn payload(action: &str, values: Value) -> Value {
    let mut body = json!({
        "action": action,
        "medic_user_id": 901,
        "can_view_forensic_medics": false,
        "can_view_all": false,
        "can_view_own": false,
        "can_create": false,
        "can_edit": false,
        "can_delete": false,
        "patients_view_all": false,
        "patients_view_own": false,
        "patients_create": false,
        "patients_edit": false,
        "patients_delete": false,
        "visum_view_all": false,
        "visum_view_own": false,
        "visum_create": false,
        "visum_edit": false,
        "visum_delete": false,
        "archive_view_all": false,
        "archive_view_own": false,
        "archive_create": false,
        "archive_edit": false,
        "archive_delete": false,
    });
    for (key, value) in values.as_object().unwrap() {
        body[key] = value.clone();
    }
    body["action"] = json!(action);
    body
}

#[laravel::test(app = forensic_access_test_app)]
async fn forensic_access_grants_are_authorized_and_saved_as_complete_permission_sets(
    app: Application,
) -> laravel::Result<()> {
    create_fixture().await?;
    let manager = user(77, "Synthetic Executive Manager", "Staff", "Executive");

    app.get("/api/ui/forensic-private-access")
        .acting_as(&user(78, "Synthetic Unauthorized", "Staff", "Medis"))
        .await
        .assert_status(403);
    app.get("/api/ui/forensic-private-access")
        .acting_as(&user(79, "Synthetic Forensic Lead", "Head Manager", "Forensic"))
        .await
        .assert_ok();
    app.get("/api/ui/forensic-private-access")
        .acting_as(&user(80, "Synthetic Director", "Vice Director", "Medis"))
        .await
        .assert_ok();
    app.get("/api/ui/forensic-private-access")
        .acting_as(&user(81, "Programmer Roxwood", "Staff", ""))
        .await
        .assert_ok();
    app.get("/api/ui/forensic-private-access")
        .await
        .assert_redirect_contains("/login");

    app.post("/api/ui/forensic-private-access")
        .acting_as(&manager)
        .header("x-csrf-token", "incorrect-csrf-token")
        .header("sec-fetch-site", "cross-site")
        .json(payload("save", json!({"can_create": true})))
        .await
        .assert_status(419);

    app.post("/dashboard/forensic_private_access_action.php")
        .acting_as(&manager)
        .form([
            ("_token", "synthetic-csrf-token"),
            ("action", "save"),
            ("medic_user_id", "901"),
            ("can_create", "1"),
            ("patients_view_all", "1"),
            ("archive_delete", "1"),
        ])
        .await
        .assert_ok();
    let grants = app
        .get("/api/ui/forensic-private-access")
        .acting_as(&manager)
        .await
        .json();
    assert_eq!(grants["grants"][0]["medic_name"], "Synthetic Forensic Grant Target");
    assert_eq!(grants["grants"][0]["can_create"], true);
    assert_eq!(grants["grants"][0]["patients_view_all"], true);
    assert_eq!(grants["grants"][0]["archive_delete"], true);
    assert_eq!(
        grants["grants"][0]["granted_by_name_snapshot"],
        "Synthetic Executive Manager"
    );

    app.post("/api/ui/forensic-private-access")
        .acting_as(&manager)
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(payload("save", json!({"archive_view_own": true})))
        .await
        .assert_ok();
    let archive_view_own: i64 =
        laravel::db::query!("SELECT archive_view_own FROM forensic_private_access_grants WHERE medic_user_id = 901")
            .scalar()
            .await?
            .unwrap_or_default();
    let can_create: i64 =
        laravel::db::query!("SELECT can_create FROM forensic_private_access_grants WHERE medic_user_id = 901")
            .scalar()
            .await?
            .unwrap_or_default();
    assert_eq!(archive_view_own, 1);
    assert_eq!(can_create, 0);

    app.post("/api/ui/forensic-private-access")
        .acting_as(&manager)
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(payload("save", json!({})))
        .await
        .assert_status(422);
    app.post("/api/ui/forensic-private-access")
        .acting_as(&user(78, "Synthetic Unauthorized", "Staff", "Medis"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(payload("revoke", json!({})))
        .await
        .assert_status(403);

    app.post("/api/ui/forensic-private-access")
        .acting_as(&manager)
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(payload("revoke", json!({})))
        .await
        .assert_ok();
    app.assert_database_count("forensic_private_access_grants", 0).await;
    Ok(())
}

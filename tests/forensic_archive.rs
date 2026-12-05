use app::models::User;
use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;
use serde_json::json;

fn forensic_archive_test_app() -> Application {
    let database_url = std::env::var("EMS2_FORENSIC_ARCHIVE_TEST_DATABASE_URL")
        .expect("EMS2_FORENSIC_ARCHIVE_TEST_DATABASE_URL must use an isolated synthetic database");
    assert!(
        database_url.starts_with("mysql://")
            && (database_url.contains("@127.0.0.1:") || database_url.contains("@localhost:"))
            && database_url.ends_with("/ems2_forensic_archive_test"),
        "forensic archive tests may only use loopback ems2_forensic_archive_test"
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

fn user(id: i64, name: &str, division: &str) -> User {
    User {
        id,
        full_name: name.to_owned(),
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

async fn create_fixture() -> laravel::Result<()> {
    laravel::db::query!("DROP TABLE IF EXISTS forensic_private_record_logs, forensic_archives, forensic_visum_results, forensic_private_patients, forensic_private_access_grants, user_rh")
        .update().await?;
    laravel::db::query!("CREATE TABLE user_rh (id INT NOT NULL PRIMARY KEY, full_name VARCHAR(150) NOT NULL)")
        .update()
        .await?;
    laravel::db::query!("INSERT INTO user_rh (id, full_name) VALUES (42, 'Synthetic Forensic Manager'), (43, 'Synthetic Other Owner'), (44, 'Synthetic Archive Owner'), (45, 'Synthetic Cross Owner'), (46, 'Synthetic Archive Reader'), (47, 'Synthetic Archive Only')")
        .insert().await?;
    laravel::db::query!("CREATE TABLE forensic_private_access_grants (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, medic_user_id INT NOT NULL UNIQUE, patients_view_all TINYINT NOT NULL DEFAULT 0, patients_view_own TINYINT NOT NULL DEFAULT 0, patients_create TINYINT NOT NULL DEFAULT 0, patients_edit TINYINT NOT NULL DEFAULT 0, patients_delete TINYINT NOT NULL DEFAULT 0, visum_view_all TINYINT NOT NULL DEFAULT 0, visum_view_own TINYINT NOT NULL DEFAULT 0, visum_create TINYINT NOT NULL DEFAULT 0, visum_edit TINYINT NOT NULL DEFAULT 0, visum_delete TINYINT NOT NULL DEFAULT 0, archive_view_all TINYINT NOT NULL DEFAULT 0, archive_view_own TINYINT NOT NULL DEFAULT 0, archive_create TINYINT NOT NULL DEFAULT 0, archive_edit TINYINT NOT NULL DEFAULT 0, archive_delete TINYINT NOT NULL DEFAULT 0)")
        .update().await?;
    laravel::db::query!("INSERT INTO forensic_private_access_grants (medic_user_id, patients_view_own, visum_view_own, archive_create, archive_edit) VALUES (44, 1, 1, 1, 1)")
        .insert().await?;
    laravel::db::query!("INSERT INTO forensic_private_access_grants (medic_user_id, patients_view_all, visum_view_all, archive_view_own, archive_edit) VALUES (45, 1, 1, 1, 1)")
        .insert().await?;
    laravel::db::query!("INSERT INTO forensic_private_access_grants (medic_user_id, patients_view_all, visum_view_all, archive_view_all) VALUES (46, 1, 1, 1)")
        .insert().await?;
    laravel::db::query!("INSERT INTO forensic_private_access_grants (medic_user_id, patients_view_all, archive_create) VALUES (47, 1, 1)")
        .insert().await?;
    laravel::db::query!("CREATE TABLE forensic_private_patients (id BIGINT UNSIGNED NOT NULL PRIMARY KEY, case_code VARCHAR(100) NOT NULL, patient_name VARCHAR(160) NOT NULL, case_type VARCHAR(120) NOT NULL, incident_date DATE NOT NULL, created_by INT NOT NULL)")
        .update().await?;
    laravel::db::query!("INSERT INTO forensic_private_patients (id, case_code, patient_name, case_type, incident_date, created_by) VALUES (200, 'SYN-CASE-200', 'Synthetic Patient A', 'Synthetic Case', '2026-12-05', 44), (201, 'SYN-CASE-201', 'Synthetic Patient B', 'Synthetic Case', '2026-12-04', 43)")
        .insert().await?;
    laravel::db::query!("CREATE TABLE forensic_visum_results (id BIGINT UNSIGNED NOT NULL PRIMARY KEY, visum_code VARCHAR(100) NOT NULL, private_patient_id BIGINT UNSIGNED NOT NULL, examination_date DATE NOT NULL, created_by INT NOT NULL)")
        .update().await?;
    laravel::db::query!("INSERT INTO forensic_visum_results (id, visum_code, private_patient_id, examination_date, created_by) VALUES (300, 'SYN-VIS-300', 200, '2026-12-05', 44), (301, 'SYN-VIS-301', 201, '2026-12-04', 43)")
        .insert().await?;
    laravel::db::query!("CREATE TABLE forensic_archives (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, archive_code VARCHAR(100) NOT NULL UNIQUE, private_patient_id BIGINT UNSIGNED NULL, visum_result_id BIGINT UNSIGNED NULL, archive_title VARCHAR(180) NOT NULL, document_type VARCHAR(100) NOT NULL, retention_until DATE NULL, status ENUM('stored','sealed','released') NOT NULL DEFAULT 'stored', notes TEXT NULL, created_by INT NOT NULL, updated_by INT NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP)")
        .update().await?;
    laravel::db::query!("CREATE TABLE forensic_private_record_logs (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, medical_record_id BIGINT UNSIGNED NOT NULL, resource_type VARCHAR(50) NOT NULL, action VARCHAR(50) NOT NULL, actor_user_id INT NOT NULL, actor_name_snapshot VARCHAR(150) NOT NULL, notes TEXT NOT NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP)")
        .update().await?;
    Ok(())
}

#[laravel::test(app = forensic_archive_test_app)]
async fn archive_crud_enforces_resource_parent_and_relationship_scope_and_logs_mutations(
    app: Application,
) -> laravel::Result<()> {
    create_fixture().await?;

    app.get("/api/ui/forensic-archives")
        .acting_as(&user(43, "Synthetic Other Owner", "Medis"))
        .await
        .assert_status(403);

    let missing_parent = app
        .post("/api/ui/forensic-archives")
        .acting_as(&user(42, "Synthetic Forensic Manager", "Forensic"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(json!({"action":"save_archive", "archive_title":"Synthetic Archive", "document_type":"Report"}))
        .await;
    missing_parent.assert_status(422);

    let invalid_date = app.post("/api/ui/forensic-archives")
        .acting_as(&user(44, "Synthetic Archive Owner", "Medis"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(json!({"action":"save_archive", "private_patient_id":200, "archive_title":"Synthetic Archive", "document_type":"Report", "retention_until":"2026-02-30"}))
        .await;
    invalid_date.assert_status(422);

    let mismatched_parent = app.post("/api/ui/forensic-archives")
        .acting_as(&user(42, "Synthetic Forensic Manager", "Forensic"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(json!({"action":"save_archive", "private_patient_id":201, "visum_result_id":300, "archive_title":"Synthetic Archive", "document_type":"Report"}))
        .await;
    mismatched_parent.assert_status(422);

    let no_visum_grant = app.post("/api/ui/forensic-archives")
        .acting_as(&user(47, "Synthetic Archive Only", "Medis"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(json!({"action":"save_archive", "visum_result_id":300, "archive_title":"Synthetic Archive", "document_type":"Report"}))
        .await;
    no_visum_grant.assert_status(403);

    let created = app.post("/api/ui/forensic-archives")
        .acting_as(&user(44, "Synthetic Archive Owner", "Medis"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(json!({"action":"save_archive", "private_patient_id":200, "visum_result_id":300, "archive_title":"Synthetic Evidence", "document_type":"Examination report", "retention_until":"2030-12-31", "status":"sealed", "notes":"Synthetic note"}))
        .await;
    created.assert_ok();
    let archive_id = created.json()["id"].as_i64().unwrap();

    let own_list = app
        .get("/api/ui/forensic-archives")
        .acting_as(&user(44, "Synthetic Archive Owner", "Medis"))
        .await;
    own_list.assert_ok();
    assert_eq!(own_list.json()["rows"].as_array().unwrap().len(), 1);
    assert_eq!(own_list.json()["rows"][0]["can_edit"], true);
    assert_eq!(own_list.json()["rows"][0]["can_delete"], false);

    let cross_owner_list = app
        .get("/api/ui/forensic-archives")
        .acting_as(&user(45, "Synthetic Cross Owner", "Medis"))
        .await;
    cross_owner_list.assert_ok();
    assert_eq!(cross_owner_list.json()["rows"].as_array().unwrap().len(), 0);

    let granted_all_reader = app
        .get("/api/ui/forensic-archives")
        .acting_as(&user(46, "Synthetic Archive Reader", "Medis"))
        .await;
    granted_all_reader.assert_ok();
    assert_eq!(granted_all_reader.json()["rows"].as_array().unwrap().len(), 1);
    assert_eq!(granted_all_reader.json()["can_view_history"], false);
    assert_eq!(
        granted_all_reader.json()["rows"][0]["history"]
            .as_array()
            .unwrap()
            .len(),
        0
    );

    let cross_owner_update = app
        .post("/api/ui/forensic-archives")
        .acting_as(&user(45, "Synthetic Cross Owner", "Medis"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(json!({"action":"update_archive_status", "archive_id":archive_id, "status":"released"}))
        .await;
    cross_owner_update.assert_status(403);

    let updated = app
        .post("/api/ui/forensic-archives")
        .acting_as(&user(44, "Synthetic Archive Owner", "Medis"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(json!({"action":"update_archive_status", "archive_id":archive_id, "status":"released"}))
        .await;
    updated.assert_ok();
    let status: String = laravel::db::query!("SELECT status FROM forensic_archives WHERE id = {archive_id}")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(status, "released");

    let manager_list = app
        .get("/api/ui/forensic-archives")
        .acting_as(&user(42, "Synthetic Forensic Manager", "Forensic"))
        .await;
    manager_list.assert_ok();
    assert_eq!(manager_list.json()["can_view_history"], true);
    assert_eq!(manager_list.json()["rows"][0]["history"].as_array().unwrap().len(), 2);

    let deleted = app
        .post("/api/ui/forensic-archives")
        .acting_as(&user(42, "Synthetic Forensic Manager", "Forensic"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(json!({"action":"delete_archive", "archive_id":archive_id}))
        .await;
    deleted.assert_ok();
    let remaining: i64 = laravel::db::query!("SELECT COUNT(*) FROM forensic_archives WHERE id = {archive_id}")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(remaining, 0);
    let logs: i64 = laravel::db::query!("SELECT COUNT(*) FROM forensic_private_record_logs WHERE medical_record_id = {archive_id} AND resource_type = 'archive'")
        .scalar().await?.unwrap_or_default();
    assert_eq!(logs, 3);

    app.get("/api/ui/forensic-archives")
        .await
        .assert_redirect_contains("/login");
    Ok(())
}

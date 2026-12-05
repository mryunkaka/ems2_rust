use app::models::User;
use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;
use serde_json::json;

fn forensic_visum_test_app() -> Application {
    let database_url = std::env::var("EMS2_FORENSIC_VISUM_TEST_DATABASE_URL")
        .expect("EMS2_FORENSIC_VISUM_TEST_DATABASE_URL must use an isolated synthetic database");
    assert!(
        database_url.starts_with("mysql://")
            && (database_url.contains("@127.0.0.1:") || database_url.contains("@localhost:"))
            && database_url.ends_with("/ems2_forensic_visum_test"),
        "forensic visum tests may only use loopback ems2_forensic_visum_test"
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
    laravel::db::query!("DROP TABLE IF EXISTS forensic_private_record_logs, forensic_visum_results, forensic_private_patients, forensic_private_access_grants, user_rh")
        .update().await?;
    laravel::db::query!("CREATE TABLE user_rh (id INT NOT NULL PRIMARY KEY, full_name VARCHAR(150) NOT NULL, is_active TINYINT NOT NULL DEFAULT 1)")
        .update().await?;
    laravel::db::query!("INSERT INTO user_rh (id, full_name) VALUES (42, 'Synthetic Forensic Manager'), (43, 'Synthetic Other Owner'), (44, 'Synthetic Visum Owner'), (45, 'Synthetic Cross Owner'), (99, 'Synthetic Examining Doctor')")
        .insert().await?;
    laravel::db::query!("CREATE TABLE forensic_private_access_grants (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, medic_user_id INT NOT NULL UNIQUE, patients_view_all TINYINT NOT NULL DEFAULT 0, patients_view_own TINYINT NOT NULL DEFAULT 0, patients_create TINYINT NOT NULL DEFAULT 0, patients_edit TINYINT NOT NULL DEFAULT 0, patients_delete TINYINT NOT NULL DEFAULT 0, visum_view_all TINYINT NOT NULL DEFAULT 0, visum_view_own TINYINT NOT NULL DEFAULT 0, visum_create TINYINT NOT NULL DEFAULT 0, visum_edit TINYINT NOT NULL DEFAULT 0, visum_delete TINYINT NOT NULL DEFAULT 0)")
        .update().await?;
    laravel::db::query!(
        "INSERT INTO forensic_private_access_grants (medic_user_id, visum_create, visum_edit) VALUES (44, 1, 1)"
    )
    .insert()
    .await?;
    laravel::db::query!(
        "INSERT INTO forensic_private_access_grants (medic_user_id, patients_view_all, visum_edit) VALUES (45, 1, 1)"
    )
    .insert()
    .await?;
    laravel::db::query!("CREATE TABLE forensic_private_patients (id BIGINT UNSIGNED NOT NULL PRIMARY KEY, case_code VARCHAR(100) NOT NULL, patient_name VARCHAR(160) NOT NULL, case_type VARCHAR(120) NOT NULL, incident_date DATE NOT NULL, created_by INT NOT NULL)")
        .update().await?;
    laravel::db::query!("INSERT INTO forensic_private_patients (id, case_code, patient_name, case_type, incident_date, created_by) VALUES (200, 'SYN-CASE-200', 'Synthetic Patient A', 'Synthetic Case', '2026-12-05', 44), (201, 'SYN-CASE-201', 'Synthetic Patient B', 'Synthetic Case', '2026-12-04', 43)")
        .insert().await?;
    laravel::db::query!("CREATE TABLE forensic_visum_results (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, visum_code VARCHAR(100) NOT NULL UNIQUE, private_patient_id BIGINT UNSIGNED NOT NULL, examination_date DATE NOT NULL, doctor_user_id INT NOT NULL, requesting_party VARCHAR(180) NOT NULL, finding_summary TEXT NOT NULL, conclusion_text TEXT NULL, recommendation_text TEXT NULL, status ENUM('draft','issued','revised','archived') NOT NULL DEFAULT 'draft', created_by INT NOT NULL, updated_by INT NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP)")
        .update().await?;
    laravel::db::query!("CREATE TABLE forensic_private_record_logs (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, medical_record_id BIGINT UNSIGNED NOT NULL, resource_type VARCHAR(50) NOT NULL, action VARCHAR(50) NOT NULL, actor_user_id INT NOT NULL, actor_name_snapshot VARCHAR(150) NOT NULL, notes TEXT NOT NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP)")
        .update().await?;
    Ok(())
}

#[laravel::test(app = forensic_visum_test_app)]
async fn visum_crud_enforces_resource_and_parent_scope_and_logs_mutations(app: Application) -> laravel::Result<()> {
    create_fixture().await?;

    let invalid_date = app.post("/api/ui/forensic-visum")
        .acting_as(&user(44, "Synthetic Visum Owner", "Medis"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(json!({"action":"save_visum", "private_patient_id":200, "doctor_user_id":99, "examination_date":"2026-02-30", "requesting_party":"Synthetic Authority", "finding_summary":"Synthetic finding"}))
        .await;
    invalid_date.assert_status(422);

    let invalid_doctor = app
        .post("/api/ui/forensic-visum")
        .acting_as(&user(44, "Synthetic Visum Owner", "Medis"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(json!({"action":"save_visum", "private_patient_id":200, "doctor_user_id":404, "examination_date":"2026-12-05", "requesting_party":"Synthetic Authority", "finding_summary":"Synthetic finding"}))
        .await;
    invalid_doctor.assert_status(422);

    let unrelated_case = app.post("/api/ui/forensic-visum")
        .acting_as(&user(44, "Synthetic Visum Owner", "Medis"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(json!({"action":"save_visum", "private_patient_id":201, "doctor_user_id":99, "examination_date":"2026-12-05", "requesting_party":"Synthetic Authority", "finding_summary":"Synthetic finding"}))
        .await;
    unrelated_case.assert_status(403);

    let created = app.post("/api/ui/forensic-visum")
        .acting_as(&user(44, "Synthetic Visum Owner", "Medis"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(json!({"action":"save_visum", "private_patient_id":200, "doctor_user_id":99, "examination_date":"2026-12-05", "requesting_party":"Synthetic Authority", "finding_summary":"Synthetic finding", "conclusion_text":"Synthetic conclusion", "recommendation_text":"Synthetic recommendation", "status":"issued"}))
        .await;
    created.assert_ok();
    let visum_id = created.json()["id"].as_i64().unwrap();

    let own_list = app
        .get("/api/ui/forensic-visum")
        .acting_as(&user(44, "Synthetic Visum Owner", "Medis"))
        .await;
    own_list.assert_ok();
    assert_eq!(own_list.json()["rows"].as_array().unwrap().len(), 1);
    assert_eq!(own_list.json()["rows"][0]["can_edit"], true);
    assert_eq!(own_list.json()["rows"][0]["can_delete"], false);

    let native_list = app
        .get("/api/ui/forensic-visum")
        .acting_as(&user(42, "Synthetic Forensic Manager", "Forensic"))
        .await;
    native_list.assert_ok();
    assert_eq!(native_list.json()["rows"].as_array().unwrap().len(), 1);

    let other_owner_list = app
        .get("/api/ui/forensic-visum")
        .acting_as(&user(45, "Synthetic Cross Owner", "Medis"))
        .await;
    other_owner_list.assert_ok();
    assert_eq!(other_owner_list.json()["rows"].as_array().unwrap().len(), 0);

    let cross_owner = app
        .post("/api/ui/forensic-visum")
        .acting_as(&user(45, "Synthetic Cross Owner", "Medis"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(json!({"action":"update_visum_status", "visum_id":visum_id, "status":"archived"}))
        .await;
    cross_owner.assert_status(403);

    let updated = app
        .post("/api/ui/forensic-visum")
        .acting_as(&user(42, "Synthetic Forensic Manager", "Forensic"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(json!({"action":"update_visum_status", "visum_id":visum_id, "status":"revised"}))
        .await;
    updated.assert_ok();
    let status: String = laravel::db::query!("SELECT status FROM forensic_visum_results WHERE id = {visum_id}")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(status, "revised");

    let logs: i64 = laravel::db::query!("SELECT COUNT(*) FROM forensic_private_record_logs WHERE medical_record_id = {visum_id} AND resource_type = 'visum_results'")
        .scalar().await?.unwrap_or_default();
    assert_eq!(logs, 2);

    let deleted = app
        .post("/api/ui/forensic-visum")
        .acting_as(&user(42, "Synthetic Forensic Manager", "Forensic"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(json!({"action":"delete_visum", "visum_id":visum_id}))
        .await;
    deleted.assert_ok();
    let remaining: i64 = laravel::db::query!("SELECT COUNT(*) FROM forensic_visum_results WHERE id = {visum_id}")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(remaining, 0);
    let logs_after_delete: i64 = laravel::db::query!("SELECT COUNT(*) FROM forensic_private_record_logs WHERE medical_record_id = {visum_id} AND resource_type = 'visum_results'")
        .scalar().await?.unwrap_or_default();
    assert_eq!(logs_after_delete, 3);

    app.get("/api/ui/forensic-visum")
        .await
        .assert_redirect_contains("/login");
    Ok(())
}

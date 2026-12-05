use app::models::User;
use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;
use serde_json::json;

fn forensic_patients_test_app() -> Application {
    let database_url = std::env::var("EMS2_FORENSIC_PATIENTS_TEST_DATABASE_URL")
        .expect("EMS2_FORENSIC_PATIENTS_TEST_DATABASE_URL must point to an isolated synthetic fixture");
    assert!(
        database_url.starts_with("mysql://")
            && (database_url.contains("@127.0.0.1:") || database_url.contains("@localhost:"))
            && database_url.ends_with("/ems2_forensic_patients_test"),
        "forensic-patient tests may only use loopback ems2_forensic_patients_test"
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
    laravel::db::query!("DROP TABLE IF EXISTS forensic_private_record_logs, forensic_private_patients, forensic_private_access_grants, medical_records, user_rh")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE user_rh (id INT NOT NULL PRIMARY KEY, full_name VARCHAR(150) NOT NULL)")
        .update()
        .await?;
    laravel::db::query!("INSERT INTO user_rh (id, full_name) VALUES (42, 'Synthetic Forensic Reviewer'), (43, 'Synthetic Case Owner'), (44, 'Synthetic Own Grant'), (45, 'Synthetic No Access'), (46, 'Synthetic Delete Grant')")
        .insert()
        .await?;
    laravel::db::query!("CREATE TABLE medical_records (id INT NOT NULL PRIMARY KEY, record_code VARCHAR(100) NULL, patient_name VARCHAR(160) NULL, patient_citizen_id VARCHAR(100) NULL, patient_dob DATE NULL, patient_gender VARCHAR(40) NULL, visibility_scope VARCHAR(40) NOT NULL DEFAULT 'standard')")
        .update()
        .await?;
    laravel::db::query!("INSERT INTO medical_records (id, record_code, patient_name, patient_citizen_id, patient_dob, patient_gender, visibility_scope) VALUES (100, 'SYN-MR-100', 'Synthetic Patient One', 'SYN-CITIZEN-100', '2000-01-02', 'Perempuan', 'forensic_private'), (101, 'SYN-MR-101', 'Synthetic Patient Two', 'SYN-CITIZEN-101', '1999-05-06', 'Laki-laki', 'forensic_private'), (102, 'SYN-MR-102', 'Synthetic Standard Patient', 'SYN-CITIZEN-102', '1998-02-03', 'Laki-laki', 'standard')")
        .insert()
        .await?;
    laravel::db::query!("CREATE TABLE forensic_private_access_grants (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, medic_user_id INT NOT NULL UNIQUE, patients_view_all TINYINT(1) NOT NULL DEFAULT 0, patients_view_own TINYINT(1) NOT NULL DEFAULT 0, patients_create TINYINT(1) NOT NULL DEFAULT 0, patients_edit TINYINT(1) NOT NULL DEFAULT 0, patients_delete TINYINT(1) NOT NULL DEFAULT 0)")
        .update()
        .await?;
    laravel::db::query!("INSERT INTO forensic_private_access_grants (medic_user_id, patients_create) VALUES (44, 1)")
        .insert()
        .await?;
    laravel::db::query!("INSERT INTO forensic_private_access_grants (medic_user_id, patients_delete) VALUES (46, 1)")
        .insert()
        .await?;
    laravel::db::query!("CREATE TABLE forensic_private_patients (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, case_code VARCHAR(100) NOT NULL UNIQUE, patient_name VARCHAR(160) NOT NULL, medical_record_no VARCHAR(100) NULL, medical_record_id INT NULL, identity_number VARCHAR(100) NULL, birth_date DATE NULL, gender ENUM('male','female','unknown') NOT NULL DEFAULT 'unknown', case_type VARCHAR(120) NOT NULL, incident_date DATE NOT NULL, incident_location VARCHAR(180) NOT NULL, confidentiality_level ENUM('restricted','confidential','sealed') NOT NULL DEFAULT 'confidential', status ENUM('draft','active','closed','archived') NOT NULL DEFAULT 'draft', notes TEXT NULL, created_by INT NOT NULL, updated_by INT NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP)")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE forensic_private_record_logs (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, medical_record_id INT NOT NULL, resource_type VARCHAR(30) NOT NULL DEFAULT 'rekam_medis_private', action ENUM('created','viewed','edited','deleted') NOT NULL, actor_user_id INT NULL, actor_name_snapshot VARCHAR(150) NULL, notes VARCHAR(255) NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP)")
        .update()
        .await?;
    laravel::db::query!("INSERT INTO forensic_private_patients (id, case_code, patient_name, medical_record_no, medical_record_id, identity_number, birth_date, gender, case_type, incident_date, incident_location, confidentiality_level, status, notes, created_by) VALUES (200, 'SYN-FCP-200', 'Synthetic Case Patient One', 'SYN-MR-100', 100, 'SYN-CITIZEN-100', '2000-01-02', 'female', 'Synthetic case', '2026-12-01', 'Synthetic location A', 'sealed', 'active', 'Synthetic case note', 43), (201, 'SYN-FCP-201', 'Synthetic Case Patient Two', 'SYN-MR-101', 101, 'SYN-CITIZEN-101', '1999-05-06', 'male', 'Synthetic case', '2026-12-02', 'Synthetic location B', 'confidential', 'draft', NULL, 42), (202, 'SYN-FCP-202', 'Synthetic Case Patient Three', 'SYN-MR-101', 101, 'SYN-CITIZEN-101', '1999-05-06', 'male', 'Synthetic case', '2026-12-03', 'Synthetic location C', 'restricted', 'closed', NULL, 46)")
        .insert()
        .await?;
    laravel::db::query!("INSERT INTO forensic_private_record_logs (medical_record_id, resource_type, action, actor_user_id, actor_name_snapshot, notes) VALUES (200, 'private_patients', 'created', 43, 'Synthetic Case Owner', ''), (201, 'private_patients', 'created', 42, 'Synthetic Forensic Reviewer', '')")
        .insert()
        .await?;
    Ok(())
}

#[laravel::test(app = forensic_patients_test_app)]
async fn private_patient_cases_enforce_scope_crud_and_history_boundaries(app: Application) -> laravel::Result<()> {
    create_fixture().await?;

    let native = app
        .get("/api/ui/forensic-private-patients")
        .acting_as(&user(42, "Synthetic Forensic Reviewer", "Forensic"))
        .await;
    native.assert_ok();
    assert_eq!(
        native.header("cache-control"),
        Some("private, no-store, max-age=0, must-revalidate")
    );
    assert_eq!(native.json()["summary"]["total"], 3);
    assert_eq!(native.json()["cases"].as_array().unwrap().len(), 3);

    let own_only = app
        .get("/api/ui/forensic-private-patients")
        .acting_as(&user(44, "Synthetic Own Grant", "Medis"))
        .await;
    own_only.assert_ok();
    assert_eq!(own_only.json()["summary"]["total"], 0);
    assert_eq!(own_only.json()["can_create"], true);
    app.get("/api/ui/forensic-private-patients/200")
        .acting_as(&user(44, "Synthetic Own Grant", "Medis"))
        .await
        .assert_status(404);
    app.get("/api/ui/forensic-private-patients")
        .acting_as(&user(45, "Synthetic No Access", "Medis"))
        .await
        .assert_status(403);
    app.get("/api/ui/forensic-private-patients")
        .await
        .assert_redirect_contains("/login");

    let native_detail = app
        .get("/api/ui/forensic-private-patients/200")
        .acting_as(&user(42, "Synthetic Forensic Reviewer", "Forensic"))
        .await;
    native_detail.assert_ok();
    assert_eq!(native_detail.json()["can_view_history"], true);
    assert_eq!(native_detail.json()["history"].as_array().unwrap().len(), 1);

    let invalid_standard = app
        .post("/api/ui/forensic-private-patients")
        .acting_as(&user(44, "Synthetic Own Grant", "Medis"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(json!({"action":"save_private_patient", "medical_record_id":102, "case_type":"Synthetic", "incident_date":"2026-12-05", "incident_location":"Synthetic", "confidentiality_level":"sealed", "status":"draft"}))
        .await;
    invalid_standard.assert_status(422);
    assert_eq!(
        invalid_standard.json()["message"],
        "Rekam medis private tidak ditemukan."
    );

    let invalid_date = app
        .post("/api/ui/forensic-private-patients")
        .acting_as(&user(44, "Synthetic Own Grant", "Medis"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(json!({"action":"save_private_patient", "medical_record_id":100, "case_type":"Synthetic", "incident_date":"2026-02-30", "incident_location":"Synthetic", "confidentiality_level":"sealed", "status":"draft"}))
        .await;
    invalid_date.assert_status(422);

    let created = app
        .post("/api/ui/forensic-private-patients")
        .acting_as(&user(44, "Synthetic Own Grant", "Medis"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(json!({"action":"save_private_patient", "medical_record_id":100, "case_type":"Synthetic case type", "incident_date":"2026-12-05", "incident_location":"Synthetic location", "confidentiality_level":"sealed", "status":"draft", "notes":"Synthetic note"}))
        .await;
    created.assert_ok();
    let created_id = created.json()["case_id"].as_i64().unwrap();
    let own_after_create = app
        .get("/api/ui/forensic-private-patients")
        .acting_as(&user(44, "Synthetic Own Grant", "Medis"))
        .await;
    assert_eq!(own_after_create.json()["summary"]["total"], 1);
    assert_eq!(own_after_create.json()["cases"][0]["id"], created_id);
    let create_log: i64 = laravel::db::query!("SELECT COUNT(*) FROM forensic_private_record_logs WHERE medical_record_id = {created_id} AND resource_type = 'private_patients' AND action = 'created'")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(create_log, 1);

    app.post("/api/ui/forensic-private-patients")
        .acting_as(&user(44, "Synthetic Own Grant", "Medis"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(json!({"action":"update_case_status", "case_id":created_id, "status":"active"}))
        .await
        .assert_status(403);
    app.post("/api/ui/forensic-private-patients")
        .acting_as(&user(42, "Synthetic Forensic Reviewer", "Forensic"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(json!({"action":"update_case_status", "case_id":200, "status":"archived"}))
        .await
        .assert_ok();
    app.assert_database_has(
        "forensic_private_patients",
        json!({"id":200, "status":"archived", "updated_by":42}),
    )
    .await;
    let edit_log: i64 = laravel::db::query!("SELECT COUNT(*) FROM forensic_private_record_logs WHERE medical_record_id = 200 AND resource_type = 'private_patients' AND action = 'edited'")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(edit_log, 1);

    app.post("/api/ui/forensic-private-patients")
        .acting_as(&user(46, "Synthetic Delete Grant", "Medis"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(json!({"action":"delete_private_patient", "case_id":202}))
        .await
        .assert_ok();
    app.assert_database_missing("forensic_private_patients", json!({"id":202}))
        .await;
    let delete_log: i64 = laravel::db::query!("SELECT COUNT(*) FROM forensic_private_record_logs WHERE medical_record_id = 202 AND resource_type = 'private_patients' AND action = 'deleted'")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(delete_log, 1);

    Ok(())
}

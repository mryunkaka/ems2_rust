use app::integrations::medical_center::{import_records, normalize_record};
use laravel::db::sqlx::AssertSqlSafe;
use laravel::testing::prelude::*;
use laravel::{hash::PasswordHash, http::client};
use serde_json::json;
use std::sync::Mutex;

static TEST_DATABASE_LOCK: Mutex<()> = Mutex::new(());

const MIRROR_COLUMNS: &[&str] = &[
    "source_provider",
    "source_hospital",
    "remote_record_id",
    "remote_record_url",
    "remote_event_at",
    "remote_created_at",
    "remote_updated_at",
    "remote_sync_state",
    "remote_last_pulled_at",
    "remote_last_error",
    "remote_payload_json",
    "remote_medical_details_json",
    "remote_team_json",
    "remote_dpjp_json",
    "remote_assistants_json",
    "remote_photos_json",
    "record_code",
    "patient_name",
    "patient_citizen_id",
    "patient_occupation",
    "patient_dob",
    "patient_phone",
    "patient_gender",
    "patient_blood_type",
    "remote_record_number",
    "patient_address",
    "patient_status",
    "remote_location",
    "remote_diagnosis",
    "remote_anamnesis",
    "remote_past_medical_history",
    "remote_family_history",
    "remote_allergy_history",
    "remote_medication_history",
    "remote_general_condition",
    "remote_gcs",
    "remote_blood_pressure",
    "remote_pulse",
    "remote_respiratory_rate",
    "remote_temperature",
    "remote_oxygen_saturation",
    "remote_operation_name",
    "remote_operation_start_at",
    "remote_operation_end_at",
    "remote_operation_steps",
    "remote_operation_result",
    "remote_anesthesia_type",
    "remote_anesthesia_officer",
    "remote_preop_medications",
    "remote_postop_medications",
    "remote_laboratory_result",
    "remote_radiology_result",
    "remote_postop_advice",
    "remote_aldrete",
    "ktp_file_path",
    "mri_file_path",
    "visum_letter_file_path",
    "medical_result_html",
    "doctor_id",
    "assistant_id",
    "operasi_type",
    "jenis_operasi",
    "created_by",
    "created_at",
    "updated_at",
];

#[test]
fn imports_complete_snapshots_atomically_and_removes_missing_mirrors() -> laravel::Result<()> {
    let _lock = TEST_DATABASE_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    laravel::testing::__run(async {
        let app = app::testing::create();
        app.scope(async || run_import_test().await).await
    })
}

#[test]
fn authorized_manual_pull_runs_the_shared_synthetic_snapshot_pipeline() -> laravel::Result<()> {
    let _lock = TEST_DATABASE_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    laravel::testing::__run(async {
        let app = app::testing::configure()
            .with_envs([
                (
                    "MEDICAL_CENTER_API_URL",
                    "https://medicalcenterime.my.id/api/rekam-medis?hospital=roxwood",
                ),
                ("MEDICAL_CENTER_API_KEY", "synthetic-api-key"),
            ])
            .create();
        app.scope(async || run_manual_pull_test(&app).await).await
    })
}

async fn run_manual_pull_test(app: &laravel::Application) -> laravel::Result<()> {
    laravel::db::default_connection()?
        .transaction(async |_tx| Ok(()))
        .await?;
    assert_test_database().await?;
    create_test_tables().await?;
    insert_test_staff().await?;

    let http = client::fake()
        .with(
            "medicalcenterime.my.id/api/rekam-medis*",
            json!({
                "success": true,
                "meta": {"last_page": 1},
                "data": [{
                    "id": "manual-synthetic-1",
                    "hospital": "roxwood",
                    "tanggal_waktu": "2026-12-04 10:00:00",
                    "no_rekam_medis": "RM-MANUAL-SYNTH",
                    "dpjp": {"name": "Synthetic Import Doctor", "citizen_id": "DOC-IMPORT-1"},
                    "creator": {"name": "Synthetic Import Doctor", "citizen_id": "DOC-IMPORT-1"},
                    "members": [
                        {"role": "Dokter DPJP", "name": "Synthetic Import Doctor", "citizen_id": "DOC-IMPORT-1"},
                        {"role": "Asisten Operasi", "name": "Synthetic Import Assistant", "citizen_id": "AST-IMPORT-1"}
                    ],
                    "medical_details": {
                        "pasien": {"nama_pasien": "Synthetic Manual Patient"},
                        "tindakan": {"nama_tindakan": "Synthetic Manual Procedure", "operation_type": "minor"}
                    }
                }]
            }),
        )
        .prevent_stray_requests();

    let user = app::models::User {
        id: 900,
        full_name: "Dr. Programmer Roxwood".to_owned(),
        pin: PasswordHash::from("synthetic-hash"),
        role: "Staff".to_owned(),
        division: Some("General Affair".to_owned()),
        unit_code: Some("roxwood".to_owned()),
        can_view_all_units: Some(false),
        position: Some("Interviewer".to_owned()),
        is_verified: true,
        is_active: true,
        remember_token: None,
    };
    let response = app
        .post("/dashboard/medical_center_records_monitor.php")
        .acting_as(&user)
        .form(json!({"action":"manual_pull"}))
        .await;
    response.assert_redirect_to("/dashboard/medical_center_records_monitor.php");

    http.assert_sent_count(1);
    assert_eq!(table_count("medical_records").await?, 1);
    assert_eq!(table_count("medical_record_api_sync_runs").await?, 1);
    assert_eq!(table_count("disciplinary_point_reduction_requests").await?, 2);
    assert_eq!(table_count("system_ai_request_queue").await?, 1);
    Ok(())
}

async fn run_import_test() -> laravel::Result<()> {
    laravel::db::default_connection()?
        .transaction(async |_tx| Ok(()))
        .await?;
    assert_test_database().await?;
    create_test_tables().await?;
    insert_test_staff().await?;

    let first = record("remote-A", "Synthetic Patient A", "2026-11-30 10:00:00", "RM-SYNTH-A");
    let second = record("remote-B", "Synthetic Patient B", "2026-11-30 11:00:00", "RM-SYNTH-B");
    let initial = import_records(2, vec![first.clone(), second]).await?;
    assert_eq!(initial.status, "synced");
    assert_eq!(initial.records_stored, 2);
    assert_eq!(initial.records_deleted, 0);
    assert_eq!(table_count("medical_record_assistants").await?, 2);
    assert_eq!(table_count("disciplinary_point_reduction_requests").await?, 4);
    assert_eq!(table_count("system_ai_request_queue").await?, 2);

    let next = import_records(1, vec![first]).await?;
    assert_eq!(next.records_stored, 1);
    assert_eq!(next.records_deleted, 1);
    assert_eq!(table_count("medical_record_integrations").await?, 1);
    assert_eq!(table_count("medical_records").await?, 1);
    assert_eq!(table_count("medical_record_assistants").await?, 1);
    assert_eq!(table_count("disciplinary_point_reduction_requests").await?, 4);
    assert_eq!(table_count("system_ai_request_queue").await?, 2);

    let replacement = record(
        "remote-A-replacement",
        "Synthetic Patient A",
        "2026-11-30 10:00:00",
        "RM-SYNTH-A-ROTATED",
    );
    let replaced = import_records(1, vec![replacement.clone()]).await?;
    assert_eq!(replaced.records_deleted, 1);
    assert_eq!(replaced.records_stored, 1);
    assert_eq!(table_count("medical_record_integrations").await?, 1);
    assert_eq!(table_count("medical_records").await?, 1);
    assert_eq!(table_count("disciplinary_point_reduction_requests").await?, 6);
    assert_eq!(table_count("system_ai_request_queue").await?, 3);

    let conflicting = record(
        "remote-C",
        "Synthetic Patient C",
        "2026-12-01 10:00:00",
        "RM-SYNTH-A-ROTATED",
    );
    assert!(import_records(2, vec![replacement, conflicting]).await.is_err());
    assert_eq!(
        table_count("medical_record_integrations").await?,
        1,
        "failed mirror insert must roll back the integration upsert"
    );
    assert_eq!(
        table_count("medical_records").await?,
        1,
        "failed import must preserve the prior mirror snapshot"
    );
    assert_eq!(table_count("disciplinary_point_reduction_requests").await?, 6);
    assert_eq!(table_count("system_ai_request_queue").await?, 3);
    assert_eq!(table_count("medical_record_api_sync_runs").await?, 4);
    Ok(())
}

fn record(
    id: &str,
    name: &str,
    event_at: &str,
    record_code: &str,
) -> app::integrations::medical_center::NormalizedRecord {
    normalize_record(&json!({
        "id":id,
        "hospital":"roxwood",
        "tanggal_waktu":event_at,
        "no_rekam_medis":record_code,
        "dpjp":{"name":"Synthetic Import Doctor", "citizen_id":"DOC-IMPORT-1"},
        "creator":{"name":"Synthetic Import Doctor", "citizen_id":"DOC-IMPORT-1"},
        "members":[
            {"role":"Dokter DPJP", "name":"Synthetic Import Doctor", "citizen_id":"DOC-IMPORT-1"},
            {"role":"Asisten Operasi", "name":"Synthetic Import Assistant", "citizen_id":"AST-IMPORT-1"}
        ],
        "medical_details":{
            "pasien":{"nama_pasien":name, "jenis_kelamin":"Perempuan"},
            "tindakan":{"nama_tindakan":"Synthetic Procedure", "operation_type":"minor"}
        }
    }))
}

async fn create_test_tables() -> laravel::Result<()> {
    let connection = laravel::db::default_connection()?;
    for table in [
        "medical_record_assistants",
        "disciplinary_point_reduction_requests",
        "disciplinary_point_reductions",
        "disciplinary_cases",
        "system_ai_request_queue",
        "system_ai_settings",
        "medical_record_validation_findings",
        "medical_records",
        "medical_record_api_sync_runs",
        "medical_record_integrations",
        "user_rh",
    ] {
        let sql = format!("DROP TABLE IF EXISTS `{table}`");
        connection.query(AssertSqlSafe(sql)).update().await?;
    }
    connection.query(AssertSqlSafe(String::from(
        "CREATE TABLE user_rh (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, full_name VARCHAR(100) NOT NULL, citizen_id VARCHAR(50) NULL, unit_code VARCHAR(20) NULL, division VARCHAR(100) NULL, is_active TINYINT(1) NOT NULL DEFAULT 1)"
    ))).update().await?;
    connection.query(AssertSqlSafe(String::from(
        "CREATE TABLE medical_record_integrations (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, provider VARCHAR(50) NOT NULL, hospital_code VARCHAR(50) NOT NULL, remote_record_id VARCHAR(100) NOT NULL, remote_event_at DATETIME NULL, remote_created_at DATETIME NULL, remote_updated_at DATETIME NULL, patient_name VARCHAR(255) NULL, record_payload_json LONGTEXT NOT NULL, payload_hash CHAR(64) NOT NULL, sync_state VARCHAR(20) NOT NULL, last_pulled_at DATETIME NOT NULL, last_error TEXT NULL, UNIQUE KEY uq_provider_hospital_remote (provider, hospital_code, remote_record_id))"
    ))).update().await?;
    connection.query(AssertSqlSafe(String::from(
        "CREATE TABLE medical_record_api_sync_runs (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, provider VARCHAR(50) NOT NULL, hospital_code VARCHAR(50) NOT NULL, status VARCHAR(20) NOT NULL, pages_fetched INT UNSIGNED NOT NULL, records_received INT UNSIGNED NOT NULL, records_stored INT UNSIGNED NOT NULL, records_skipped INT UNSIGNED NOT NULL, error_message TEXT NULL, started_at DATETIME NOT NULL, finished_at DATETIME NOT NULL)"
    ))).update().await?;
    connection.query(AssertSqlSafe(String::from(
        "CREATE TABLE medical_record_assistants (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, medical_record_id INT NOT NULL, assistant_user_id INT NOT NULL, sort_order INT NOT NULL DEFAULT 1, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP)"
    ))).update().await?;
    connection.query(AssertSqlSafe(String::from(
        "CREATE TABLE disciplinary_cases (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, subject_user_id INT NOT NULL, case_date DATE NOT NULL, total_points INT NOT NULL DEFAULT 0)"
    ))).update().await?;
    connection.query(AssertSqlSafe(String::from(
        "CREATE TABLE disciplinary_point_reductions (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, subject_user_id INT NOT NULL, reduction_points INT NOT NULL DEFAULT 0)"
    ))).update().await?;
    connection.query(AssertSqlSafe(String::from(
        "CREATE TABLE disciplinary_point_reduction_requests (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, medical_record_id INT NULL, subject_user_id INT NOT NULL, related_case_id BIGINT UNSIGNED NULL, reduction_type VARCHAR(100) NOT NULL, reduction_points INT NOT NULL, activity_date DATE NOT NULL, notes TEXT NULL, submitted_by INT NOT NULL, UNIQUE KEY uq_medical_source (medical_record_id, subject_user_id, reduction_type))"
    ))).update().await?;
    connection.query(AssertSqlSafe(String::from(
        "CREATE TABLE medical_record_validation_findings (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, severity VARCHAR(20) NULL)"
    ))).update().await?;
    connection.query(AssertSqlSafe(String::from(
        "CREATE TABLE system_ai_settings (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, is_enabled TINYINT(1) NOT NULL DEFAULT 0, ai_max_queue_size INT NOT NULL DEFAULT 50)"
    ))).update().await?;
    connection.query(AssertSqlSafe(String::from(
        "CREATE TABLE system_ai_request_queue (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, job_type VARCHAR(80) NOT NULL, requester_id INT NOT NULL, feature_label VARCHAR(150) NOT NULL, references_json MEDIUMTEXT NOT NULL, status VARCHAR(20) NOT NULL, dedupe_key CHAR(64) NOT NULL, active_dedupe_key CHAR(64) NULL, UNIQUE KEY uq_ai_queue_active_dedupe (active_dedupe_key))"
    ))).update().await?;

    let fields = MIRROR_COLUMNS
        .iter()
        .map(|column| match *column {
            "source_provider" | "source_hospital" => format!("`{column}` VARCHAR(50) NULL"),
            "remote_record_id" | "record_code" => format!("`{column}` VARCHAR(100) NULL"),
            "doctor_id" | "assistant_id" | "created_by" => format!("`{column}` INT NULL"),
            "remote_event_at"
            | "remote_created_at"
            | "remote_updated_at"
            | "remote_last_pulled_at"
            | "created_at"
            | "updated_at" => format!("`{column}` DATETIME NULL"),
            "remote_sync_state"
            | "remote_operation_start_at"
            | "remote_operation_end_at"
            | "operasi_type"
            | "jenis_operasi" => {
                format!("`{column}` VARCHAR(50) NULL")
            }
            _ => format!("`{column}` LONGTEXT NULL"),
        })
        .collect::<Vec<_>>()
        .join(", ");
    let ddl = format!(
        "CREATE TABLE medical_records (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, {fields}, UNIQUE KEY uq_remote_identity (source_provider, source_hospital, remote_record_id), UNIQUE KEY uq_record_code (record_code))"
    );
    connection.query(AssertSqlSafe(ddl)).update().await?;
    let manager = laravel::db::manager();
    let connection_name = manager.default_connection_name().to_owned();
    manager.disconnect(&connection_name);
    manager.purge(&connection_name);
    Ok(())
}

async fn assert_test_database() -> laravel::Result<()> {
    let name: Option<String> = laravel::db::query!("SELECT DATABASE() AS name").scalar().await?;
    if !name.as_deref().is_some_and(|name| name.contains("test")) {
        return Err(laravel::Error::new(
            500,
            std::io::Error::other("Medical Center import test requires an isolated schema whose name contains 'test'."),
        ));
    }
    Ok(())
}

async fn insert_test_staff() -> laravel::Result<()> {
    let doctor_name = "Synthetic Import Doctor";
    let doctor_citizen_id = "DOC-IMPORT-1";
    let unit = "roxwood";
    laravel::db::query!(
        "INSERT INTO user_rh (full_name, citizen_id, unit_code) VALUES ({doctor_name}, {doctor_citizen_id}, {unit})"
    )
    .insert()
    .await?;
    let assistant_name = "Synthetic Import Assistant";
    let assistant_citizen_id = "AST-IMPORT-1";
    laravel::db::query!("INSERT INTO user_rh (full_name, citizen_id, unit_code) VALUES ({assistant_name}, {assistant_citizen_id}, {unit})").insert().await?;
    let doctor_id: i64 = laravel::db::query!("SELECT id FROM user_rh WHERE citizen_id = {doctor_citizen_id}")
        .scalar()
        .await?
        .unwrap_or_default();
    let assistant_id: i64 = laravel::db::query!("SELECT id FROM user_rh WHERE citizen_id = {assistant_citizen_id}")
        .scalar()
        .await?
        .unwrap_or_default();
    let case_date = "2026-11-01";
    for subject_user_id in [doctor_id, assistant_id] {
        laravel::db::query!("INSERT INTO disciplinary_cases (subject_user_id, case_date, total_points) VALUES ({subject_user_id}, {case_date}, 20)")
            .insert()
            .await?;
    }
    let auditor_name = "Synthetic Medical Affair Auditor";
    let auditor_division = "Medical Affair";
    laravel::db::query!(
        "INSERT INTO user_rh (full_name, division, unit_code) VALUES ({auditor_name}, {auditor_division}, {unit})"
    )
    .insert()
    .await?;
    laravel::db::query!("INSERT INTO system_ai_settings (is_enabled, ai_max_queue_size) VALUES (1, 50)")
        .insert()
        .await?;
    Ok(())
}

async fn table_count(table: &str) -> laravel::Result<i64> {
    let count = match table {
        "medical_record_integrations" => {
            laravel::db::query!("SELECT COUNT(*) AS total FROM medical_record_integrations")
                .scalar()
                .await?
        }
        "medical_records" => {
            laravel::db::query!("SELECT COUNT(*) AS total FROM medical_records")
                .scalar()
                .await?
        }
        "medical_record_api_sync_runs" => {
            laravel::db::query!("SELECT COUNT(*) AS total FROM medical_record_api_sync_runs")
                .scalar()
                .await?
        }
        "medical_record_assistants" => {
            laravel::db::query!("SELECT COUNT(*) AS total FROM medical_record_assistants")
                .scalar()
                .await?
        }
        "disciplinary_point_reduction_requests" => {
            laravel::db::query!("SELECT COUNT(*) AS total FROM disciplinary_point_reduction_requests")
                .scalar()
                .await?
        }
        "system_ai_request_queue" => {
            laravel::db::query!("SELECT COUNT(*) AS total FROM system_ai_request_queue")
                .scalar()
                .await?
        }
        _ => unreachable!("test table is statically selected"),
    };
    Ok(count.unwrap_or_default())
}

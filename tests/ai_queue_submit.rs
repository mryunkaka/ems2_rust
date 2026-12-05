use app::models::User;
use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;
use serde_json::json;

fn ai_submit_test_app() -> Application {
    let database_url = std::env::var("EMS2_AI_QUEUE_SUBMIT_TEST_DATABASE_URL")
        .expect("EMS2_AI_QUEUE_SUBMIT_TEST_DATABASE_URL must point to an isolated synthetic fixture");
    assert!(
        database_url.starts_with("mysql://")
            && (database_url.contains("@127.0.0.1:") || database_url.contains("@localhost:"))
            && database_url.ends_with("/ems2_ai_queue_submit_test"),
        "AI queue submit fixtures may only use loopback ems2_ai_queue_submit_test"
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

fn user(id: i64, division: &str) -> User {
    User {
        id,
        full_name: format!("Synthetic AI Submit User {id}"),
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

async fn create_tables() -> laravel::Result<()> {
    laravel::db::query!("DROP TABLE IF EXISTS system_ai_request_queue")
        .update()
        .await?;
    laravel::db::query!("DROP TABLE IF EXISTS system_ai_settings")
        .update()
        .await?;
    laravel::db::query!("DROP TABLE IF EXISTS medical_applicants")
        .update()
        .await?;
    laravel::db::query!("DROP TABLE IF EXISTS medical_records")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE system_ai_settings (id INT NOT NULL PRIMARY KEY, is_enabled TINYINT(1) NOT NULL DEFAULT 1, ai_max_queue_size SMALLINT UNSIGNED NOT NULL DEFAULT 50)")
        .update()
        .await?;
    laravel::db::query!("INSERT INTO system_ai_settings (id, is_enabled, ai_max_queue_size) VALUES (1, 1, 10)")
        .insert()
        .await?;
    laravel::db::query!("CREATE TABLE system_ai_request_queue (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, job_type VARCHAR(80) NOT NULL, requester_id INT NOT NULL, feature_label VARCHAR(150) NOT NULL, references_json MEDIUMTEXT NOT NULL, result_json LONGTEXT NULL, status ENUM('queued','running','completed','failed') NOT NULL DEFAULT 'queued', dedupe_key CHAR(64) NOT NULL, active_dedupe_key CHAR(64) NULL, error_message TEXT NULL, worker_slot TINYINT UNSIGNED NULL, queued_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, started_at DATETIME NULL, completed_at DATETIME NULL, lease_expires_at DATETIME NULL, UNIQUE KEY uniq_active_dedupe_key (active_dedupe_key))")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE medical_applicants (id INT NOT NULL PRIMARY KEY, status VARCHAR(40) NOT NULL, recruitment_type VARCHAR(40) NULL)")
        .update()
        .await?;
    laravel::db::query!("INSERT INTO medical_applicants (id, status, recruitment_type) VALUES (9001, 'ai_completed', 'assistant-manager'), (9002, 'submitted', 'medical_candidate'), (9004, 'ai_completed', 'medical_candidate'), (9005, 'ai_completed', 'medical_candidate')")
        .insert()
        .await?;
    laravel::db::query!("CREATE TABLE medical_records (id BIGINT UNSIGNED NOT NULL PRIMARY KEY, created_at DATETIME NOT NULL, visibility_scope ENUM('standard','forensic_private') NOT NULL DEFAULT 'standard')")
        .update()
        .await?;
    laravel::db::query!("INSERT INTO medical_records (id, created_at, visibility_scope) VALUES (8001, NOW(), 'standard'), (8002, NOW(), 'forensic_private'), (8003, DATE_SUB(NOW(), INTERVAL 8 DAY), 'standard')")
        .insert()
        .await?;
    Ok(())
}

fn submit(job_type: &str, references: serde_json::Value) -> serde_json::Value {
    json!({ "job_type": job_type, "references": references, "return_to": "/dashboard/candidates.php?tab=review" })
}

#[laravel::test(app = ai_submit_test_app)]
async fn ai_queue_submit_validates_typed_references_deduplicates_and_scopes_medical_jobs(
    app: Application,
) -> laravel::Result<()> {
    create_tables().await?;

    let first_response = app
        .post("/ajax/ai_queue_submit.php")
        .acting_as(&user(42, "Human Resource"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(submit(
            "candidate_interview_prepare",
            json!({ "applicant_id": 9001, "hr_id": 42, "unexpected": "must be dropped" }),
        ))
        .await;
    first_response.assert_ok();
    assert_eq!(
        first_response.header("cache-control"),
        Some("no-store, no-cache, must-revalidate, max-age=0")
    );
    let first = first_response.json();
    assert_eq!(first["ok"], true);
    assert_eq!(first["status"], "queued");
    assert_eq!(first["reused"], false);
    assert_eq!(
        first["wait_url"],
        format!(
            "/dashboard/ai_queue_wait.php?job_id={}",
            first["job_id"].as_i64().unwrap()
        )
    );

    let queued_id = first["job_id"].as_i64().unwrap();
    first_response.assert_session_has(
        &format!("ai_queue_return_{queued_id}"),
        "/dashboard/candidates.php?tab=review",
    );
    let stored_references: String =
        laravel::db::query!("SELECT references_json FROM system_ai_request_queue WHERE id = {queued_id}")
            .scalar()
            .await?
            .unwrap_or_default();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&stored_references)?,
        json!({ "applicant_id": 9001, "hr_id": 42, "recruitment_type": "assistant_manager" })
    );
    assert!(!stored_references.contains("unexpected"));

    let duplicate = app
        .post("/ajax/ai_queue_submit.php")
        .acting_as(&user(42, "Human Resource"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(submit(
            "candidate_interview_prepare",
            json!({ "applicant_id": "9001", "hr_id": "42" }),
        ))
        .await
        .assert_ok()
        .json();
    assert_eq!(duplicate["job_id"], queued_id);
    assert_eq!(duplicate["reused"], true);

    let wrong_owner = app
        .post("/ajax/ai_queue_submit.php")
        .acting_as(&user(42, "Human Resource"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(submit(
            "candidate_interview_prepare",
            json!({ "applicant_id": 9001, "hr_id": 43 }),
        ))
        .await
        .assert_status(400)
        .json();
    assert_eq!(wrong_owner["error"], "Rujukan kandidat tidak valid.");

    let invalid_status = app
        .post("/ajax/ai_queue_submit.php")
        .acting_as(&user(42, "Human Resource"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(submit(
            "candidate_interview_prepare",
            json!({ "applicant_id": 9002, "hr_id": 42 }),
        ))
        .await
        .assert_status(400)
        .json();
    assert_eq!(invalid_status["error"], "Kandidat tidak tersedia untuk interview.");

    let denied_medical = app
        .post("/ajax/ai_queue_submit.php")
        .acting_as(&user(42, "Medis"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(submit(
            "medical_record_validation",
            json!({ "record_id": 8001, "requester_id": 42 }),
        ))
        .await
        .assert_status(400)
        .json();
    assert_eq!(denied_medical["error"], "Akses pemeriksaan medis tidak diizinkan.");

    for record_id in [8002, 8003] {
        let unavailable = app
            .post("/ajax/ai_queue_submit.php")
            .acting_as(&user(42, "Forensic"))
            .header("x-csrf-token", "synthetic-csrf-token")
            .json(submit(
                "medical_record_validation",
                json!({ "record_id": record_id, "requester_id": 42 }),
            ))
            .await
            .assert_status(400)
            .json();
        assert_eq!(unavailable["error"], "Rekam medis tidak tersedia.");
    }

    let valid_medical = app
        .post("/ajax/ai_queue_submit.php")
        .acting_as(&user(42, "Forensic"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(submit(
            "medical_record_validation",
            json!({ "record_id": "8001", "requester_id": 42 }),
        ))
        .await
        .assert_ok()
        .json();
    assert_eq!(valid_medical["status"], "queued");

    let mut programmer_without_division = user(44, "");
    programmer_without_division.full_name = "Dr. Programmer Roxwood".to_owned();
    programmer_without_division.division = None;
    let programmer_medical = app
        .post("/ajax/ai_queue_submit.php")
        .acting_as(&programmer_without_division)
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(submit(
            "medical_record_validation",
            json!({ "record_id": 8001, "requester_id": 44 }),
        ))
        .await
        .assert_ok()
        .json();
    assert_eq!(programmer_medical["status"], "queued");

    let mut programmer_in_other_division = user(45, "General Affair");
    programmer_in_other_division.full_name = "Programmer Roxwood".to_owned();
    let programmer_other_division_medical = app
        .post("/ajax/ai_queue_submit.php")
        .acting_as(&programmer_in_other_division)
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(submit(
            "medical_record_validation",
            json!({ "record_id": 8001, "requester_id": 45 }),
        ))
        .await
        .assert_ok()
        .json();
    assert_eq!(programmer_other_division_medical["status"], "queued");

    let unknown_type = app
        .post("/ajax/ai_queue_submit.php")
        .acting_as(&user(42, "Human Resource"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(submit("unknown_job", json!({})))
        .await
        .assert_status(400)
        .json();
    assert_eq!(unknown_type["error"], "Jenis pekerjaan AI tidak diizinkan.");

    app.post("/ajax/ai_queue_submit.php")
        .acting_as(&user(42, "Human Resource"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(submit("candidate_interview_prepare", json!([])))
        .await
        .assert_status(400);

    app.post("/ajax/ai_queue_submit.php")
        .acting_as(&user(42, "Human Resource"))
        .header("x-csrf-token", "incorrect-csrf-token")
        .header("sec-fetch-site", "cross-site")
        .json(submit(
            "candidate_interview_prepare",
            json!({ "applicant_id": 9001, "hr_id": 42 }),
        ))
        .await
        .assert_status(419);

    for index in 0..8 {
        let dedupe_key = format!("{index:064x}");
        laravel::db::query!("INSERT INTO system_ai_request_queue (job_type, requester_id, feature_label, references_json, status, dedupe_key, active_dedupe_key) VALUES ('synthetic', 43, 'Capacity fixture', 'fixture', 'queued', {dedupe_key}, {dedupe_key})")
            .insert()
            .await?;
    }
    let full = app
        .post("/ajax/ai_queue_submit.php")
        .acting_as(&user(42, "Human Resource"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(submit(
            "candidate_interview_prepare",
            json!({ "applicant_id": 9004, "hr_id": 42 }),
        ))
        .await
        .assert_status(429)
        .json();
    assert_eq!(full["error"], "Antrean AI penuh. Silakan coba lagi beberapa saat.");

    laravel::db::query!("UPDATE system_ai_settings SET is_enabled = 0 WHERE id = 1")
        .update()
        .await?;
    app.post("/ajax/ai_queue_submit.php")
        .acting_as(&user(42, "Human Resource"))
        .header("x-csrf-token", "synthetic-csrf-token")
        .json(submit(
            "candidate_interview_prepare",
            json!({ "applicant_id": 9005, "hr_id": 42 }),
        ))
        .await
        .assert_status(500);
    Ok(())
}

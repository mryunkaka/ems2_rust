use app::models::User;
use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;

fn activity_test_app() -> Application {
    let database_url = std::env::var("EMS2_ACTIVITY_FEED_TEST_DATABASE_URL")
        .expect("EMS2_ACTIVITY_FEED_TEST_DATABASE_URL must target an isolated synthetic database");
    assert!(
        database_url.starts_with("mysql://")
            && database_url.contains("@127.0.0.1:")
            && database_url.ends_with("/ems2_activity_feed_test"),
        "activity feed tests may only use loopback ems2_activity_feed_test"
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

fn user(id: i64, unit: &str, all_units: bool) -> User {
    User {
        id,
        full_name: format!("Synthetic Activity User {id}"),
        pin: PasswordHash::from("synthetic-hash"),
        role: "Staff".to_owned(),
        division: Some("Medis".to_owned()),
        unit_code: Some(unit.to_owned()),
        can_view_all_units: Some(all_units),
        position: Some("Paramedic".to_owned()),
        is_verified: true,
        is_active: true,
        remember_token: None,
    }
}

async fn create_tables() -> laravel::Result<()> {
    use laravel::db;

    db::query!("DROP TABLE IF EXISTS applicant_final_decisions, medical_applicants, ems_sales, medical_records, position_promotion_requests, resign_requests, cuti_requests, farmasi_activities, user_rh")
        .update().await?;
    db::query!("CREATE TABLE user_rh (id BIGINT UNSIGNED PRIMARY KEY, full_name VARCHAR(150) NOT NULL, unit_code VARCHAR(32) NULL, created_at DATETIME NULL, position VARCHAR(100) NULL, role VARCHAR(100) NULL, batch INT NULL, cuti_status VARCHAR(16) NULL, cuti_approved_at DATETIME NULL, cuti_start_date DATE NULL, cuti_end_date DATE NULL)")
        .update().await?;
    db::query!("CREATE TABLE farmasi_activities (id BIGINT UNSIGNED PRIMARY KEY, activity_type VARCHAR(40), medic_name VARCHAR(150), description TEXT, created_at DATETIME, medic_user_id BIGINT UNSIGNED)")
        .update().await?;
    db::query!("CREATE TABLE cuti_requests (id BIGINT UNSIGNED PRIMARY KEY, user_id BIGINT UNSIGNED, request_code VARCHAR(50), status VARCHAR(20), start_date DATE, end_date DATE, approved_at DATETIME NULL, updated_at DATETIME NULL, created_at DATETIME)")
        .update().await?;
    db::query!("CREATE TABLE resign_requests (id BIGINT UNSIGNED PRIMARY KEY, user_id BIGINT UNSIGNED, request_code VARCHAR(50), status VARCHAR(20), approved_at DATETIME NULL, created_at DATETIME)")
        .update().await?;
    db::query!("CREATE TABLE position_promotion_requests (id BIGINT UNSIGNED PRIMARY KEY, user_id BIGINT UNSIGNED, status VARCHAR(20), from_position VARCHAR(100), to_position VARCHAR(100), submitted_at DATETIME, reviewed_at DATETIME NULL)")
        .update().await?;
    db::query!("CREATE TABLE medical_records (id BIGINT UNSIGNED PRIMARY KEY, created_by BIGINT UNSIGNED NULL, patient_name VARCHAR(150) NULL, created_at DATETIME)")
        .update().await?;
    db::query!("CREATE TABLE ems_sales (id BIGINT UNSIGNED PRIMARY KEY, unit_code VARCHAR(32), medic_name VARCHAR(150), service_type VARCHAR(120), service_detail VARCHAR(255) NULL, patient_name VARCHAR(150) NULL, created_at DATETIME)")
        .update().await?;
    db::query!(
        "CREATE TABLE medical_applicants (id BIGINT UNSIGNED PRIMARY KEY, ic_name VARCHAR(150), created_at DATETIME)"
    )
    .update()
    .await?;
    db::query!("CREATE TABLE applicant_final_decisions (id BIGINT UNSIGNED PRIMARY KEY, applicant_id BIGINT UNSIGNED, final_result VARCHAR(24), decided_at DATETIME NULL)")
        .update().await?;

    db::query!("INSERT INTO user_rh (id, full_name, unit_code, created_at, position, role, batch) VALUES (11, 'Synthetic Rox Medic', 'roxwood', NOW(), 'Paramedic', 'Staff', 7), (12, 'Synthetic Alta Medic', 'alta', NOW(), 'Paramedic', 'Staff', 8)")
        .insert().await?;
    db::query!("INSERT INTO farmasi_activities (id, activity_type, medic_name, description, created_at, medic_user_id) VALUES (1, 'online', 'Synthetic Rox Medic', 'Synthetic activity', NOW(), 11), (2, 'online', 'Synthetic Alta Medic', 'Other unit activity', NOW(), 12)")
        .insert().await?;
    db::query!("INSERT INTO medical_records (id, created_by, patient_name, created_at) VALUES (21, 11, 'SYNTHETIC-PHI-PATIENT-NAME', NOW())")
        .insert().await?;
    db::query!("INSERT INTO ems_sales (id, unit_code, medic_name, service_type, service_detail, patient_name, created_at) VALUES (31, 'roxwood', 'Synthetic Rox Medic', 'Pemeriksaan', 'SYNTHETIC-PHI-DETAIL', 'SYNTHETIC-PHI-SALES-NAME', NOW())")
        .insert().await?;
    db::query!("UPDATE user_rh SET cuti_status = 'active', cuti_approved_at = NOW(), cuti_start_date = CURDATE(), cuti_end_date = DATE_ADD(CURDATE(), INTERVAL 2 DAY) WHERE id = 11")
        .update().await?;
    db::query!("INSERT INTO cuti_requests (id, user_id, request_code, status, start_date, end_date, approved_at, updated_at, created_at) VALUES (61, 11, 'SYN-LEAVE-PENDING', 'pending', CURDATE(), DATE_ADD(CURDATE(), INTERVAL 1 DAY), NULL, NULL, NOW()), (62, 11, 'SYN-LEAVE-APPROVED', 'approved', CURDATE(), DATE_ADD(CURDATE(), INTERVAL 1 DAY), NOW(), NOW(), NOW())")
        .insert().await?;
    db::query!("INSERT INTO resign_requests (id, user_id, request_code, status, approved_at, created_at) VALUES (71, 11, 'SYN-RESIGN-PENDING', 'pending', NULL, NOW()), (72, 11, 'SYN-RESIGN-APPROVED', 'approved', NOW(), NOW())")
        .insert().await?;
    db::query!("INSERT INTO position_promotion_requests (id, user_id, status, from_position, to_position, submitted_at, reviewed_at) VALUES (81, 11, 'pending', 'paramedic', 'specialist', NOW(), NULL), (82, 11, 'approved', 'paramedic', 'specialist', NOW(), NOW())")
        .insert().await?;
    db::query!("INSERT INTO medical_applicants (id, ic_name, created_at) VALUES (41, 'Synthetic Applicant', NOW())")
        .insert()
        .await?;
    db::query!("INSERT INTO applicant_final_decisions (id, applicant_id, final_result, decided_at) VALUES (51, 41, 'lolos', NOW())")
        .insert().await?;
    Ok(())
}

#[laravel::test(app = activity_test_app)]
async fn activity_feed_auth_unit_filtering_redaction_and_alta_recruitment_scope(
    app: Application,
) -> laravel::Result<()> {
    create_tables().await?;

    app.get("/api/ui/activity-feed")
        .await
        .assert_redirect_contains("/login");
    app.get("/actions/get_activities.php")
        .await
        .assert_redirect_contains("/login");

    let roxwood_response = app
        .get("/api/ui/activity-feed")
        .acting_as(&user(101, "roxwood", false))
        .await;
    assert!(
        roxwood_response
            .header("cache-control")
            .unwrap_or_default()
            .contains("no-store")
    );
    let roxwood = roxwood_response.assert_ok().json();
    let records = roxwood.as_array().expect("activity JSON is an array");
    assert!(records.iter().any(|row| row["id"] == "farmasi-1"));
    assert!(!records.iter().any(|row| row["id"] == "farmasi-2"));
    assert!(records.iter().any(|row| row["id"] == "medical_record-21"));
    assert!(records.iter().any(|row| row["id"] == "ems_service-31"));
    assert!(records.iter().any(|row| row["id"] == "user_on_leave-11"));
    assert!(records.iter().any(|row| row["id"] == "cuti_request-61"));
    assert!(records.iter().any(|row| row["id"] == "cuti_review-62"));
    assert!(records.iter().any(|row| row["id"] == "resign_request-71"));
    assert!(records.iter().any(|row| row["id"] == "resign_approved-72"));
    assert!(records.iter().any(|row| row["id"] == "promotion_request-81"));
    assert!(records.iter().any(|row| row["id"] == "promotion_review-82"));
    assert!(records.iter().any(|row| row["id"] == "account_created-11"));
    assert!(records.iter().any(|row| row["id"] == "applicant_new-41"));
    assert!(records.iter().any(|row| row["id"] == "applicant_final-51"));
    let serialized = serde_json::to_string(&roxwood).expect("activity data serializes");
    assert!(!serialized.contains("SYNTHETIC-PHI"));

    for id in 100..140 {
        let age = id - 100;
        laravel::db::query!("INSERT INTO farmasi_activities (id, activity_type, medic_name, description, created_at, medic_user_id) VALUES ({id}, 'online', 'Synthetic Rox Medic', 'Synthetic limit event', DATE_SUB(NOW(), INTERVAL {age} MINUTE), 11)")
            .insert().await?;
    }
    let capped_response = app
        .get("/api/ui/activity-feed")
        .acting_as(&user(101, "roxwood", false))
        .await;
    let capped = capped_response.assert_ok().json();
    let capped_records = capped.as_array().expect("activity JSON is an array");
    assert_eq!(capped_records.len(), 30);
    let timestamps = capped_records
        .iter()
        .map(|row| row["timestamp"].as_i64().expect("activity timestamp is numeric"))
        .collect::<Vec<_>>();
    assert!(timestamps.windows(2).all(|window| window[0] >= window[1]));

    for _ in 0..28 {
        app.get("/api/ui/activity-feed")
            .acting_as(&user(101, "roxwood", false))
            .await
            .assert_ok();
    }
    let limited = app
        .get("/api/ui/activity-feed")
        .acting_as(&user(101, "roxwood", false))
        .await;
    limited.assert_status(429);
    assert!(
        limited
            .header("retry-after")
            .and_then(|value| value.parse::<u64>().ok())
            .is_some_and(|seconds| seconds > 0)
    );
    let rate_limit_body = limited.json();
    assert_eq!(rate_limit_body["success"], false);
    assert_eq!(
        rate_limit_body["message"],
        "Aktivitas dipanggil terlalu sering. Coba lagi sebentar."
    );
    assert!(
        rate_limit_body["retry_after"]
            .as_u64()
            .is_some_and(|seconds| seconds > 0)
    );

    app.get("/api/ui/activity-feed")
        .acting_as(&user(101, "roxwood", false))
        .with_ip([127, 0, 0, 2])
        .await
        .assert_ok();
    app.get("/api/ui/activity-feed")
        .acting_as(&user(103, "roxwood", false))
        .await
        .assert_ok();

    let alta_response = app
        .get("/api/ui/activity-feed?unit=alta")
        .acting_as(&user(102, "roxwood", true))
        .await;
    let alta = alta_response.assert_ok().json();
    let records = alta.as_array().expect("activity JSON is an array");
    assert!(records.iter().any(|row| row["id"] == "farmasi-2"));
    assert!(!records.iter().any(|row| row["id"] == "farmasi-1"));
    assert!(
        !records
            .iter()
            .any(|row| row["id"].as_str().unwrap_or_default().starts_with("applicant_"))
    );
    Ok(())
}

#[laravel::test(app = activity_test_app)]
async fn activity_feed_clean_and_compatibility_routes_require_authentication(app: Application) {
    app.get("/api/ui/activity-feed")
        .await
        .assert_redirect_contains("/login");
    app.get("/actions/get_activities.php")
        .await
        .assert_redirect_contains("/login");
}

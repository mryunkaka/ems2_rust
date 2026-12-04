use app::models::User;
use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;
use serde_json::json;
use time::{Duration, OffsetDateTime, UtcOffset};

fn leave_test_app() -> Application {
    let database_url = std::env::var("EMS2_LEAVE_TEST_DATABASE_URL")
        .expect("EMS2_LEAVE_TEST_DATABASE_URL must point to the isolated synthetic leave database");
    assert!(
        database_url.starts_with("mysql://")
            && (database_url.contains("@127.0.0.1:") || database_url.contains("@localhost:"))
            && database_url.ends_with("/ems2_leave_test"),
        "leave fixtures may only use loopback ems2_leave_test"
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

fn staff() -> User {
    User {
        id: 42,
        full_name: "Synthetic Leave Staff".to_owned(),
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

async fn create_tables() -> laravel::Result<()> {
    laravel::db::query!("DROP TABLE IF EXISTS cuti_requests, resign_requests, user_rh")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE user_rh (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, full_name VARCHAR(100) NOT NULL, role VARCHAR(100) NOT NULL DEFAULT 'Staff', position VARCHAR(100) NULL, batch INT NULL, is_active TINYINT(1) NOT NULL DEFAULT 1, cuti_status ENUM('active','inactive') NULL, cuti_start_date DATE NULL, cuti_end_date DATE NULL, cuti_days_total INT NULL, cuti_original_days INT NULL, cuti_approved_by INT NULL, cuti_approved_at DATETIME NULL, cuti_ended_at DATETIME NULL, cuti_ended_by INT NULL, resign_reason TEXT NULL, resigned_by INT NULL, resigned_at DATETIME NULL)")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE cuti_requests (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, user_id INT NOT NULL, request_code VARCHAR(50) NULL, start_date DATE NOT NULL, end_date DATE NOT NULL, actual_end_date DATE NULL, days_total INT NOT NULL, actual_days_used INT NULL, reason_ic TEXT NULL, reason_ooc TEXT NULL, manager_approval_reply TEXT NULL, status ENUM('pending','approved','rejected') NOT NULL DEFAULT 'pending', approved_by INT NULL, approved_at DATETIME NULL, returned_to_work_at DATETIME NULL, returned_to_work_by INT NULL, rejection_reason TEXT NULL, status_change_reason TEXT NULL, status_changed_by INT NULL, status_changed_at DATETIME NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP, UNIQUE KEY request_code (request_code), KEY idx_user_id (user_id), KEY idx_status (status), KEY idx_dates (start_date,end_date), KEY idx_approved_by (approved_by), KEY idx_cuti_requests_returned_to_work_at (returned_to_work_at))")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE resign_requests (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, user_id INT NOT NULL, request_code VARCHAR(50) NULL, reason_ic TEXT NULL, reason_ooc TEXT NULL, status ENUM('pending','approved','rejected') NOT NULL DEFAULT 'pending', approved_by INT NULL, approved_at DATETIME NULL, rejection_reason TEXT NULL, status_change_reason TEXT NULL, status_changed_by INT NULL, status_changed_at DATETIME NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP, UNIQUE KEY request_code (request_code), KEY idx_user_id (user_id), KEY idx_status (status), KEY idx_approved_by (approved_by))")
        .update()
        .await?;
    Ok(())
}

fn future_date(days: i64) -> String {
    let jakarta = UtcOffset::from_hms(7, 0, 0).expect("fixed Jakarta offset");
    let date = (OffsetDateTime::now_utc().to_offset(jakarta) + Duration::days(days)).date();
    format!("{:04}-{:02}-{:02}", date.year(), u8::from(date.month()), date.day())
}

#[laravel::test(app = leave_test_app)]
async fn staff_can_submit_cuti_and_resign_and_only_reads_own_history(app: Application) -> laravel::Result<()> {
    create_tables().await?;

    app.get("/api/ui/leave-requests")
        .await
        .assert_redirect_contains("/login");

    app.get("/hr/leave-requests").acting_as(&staff()).await.assert_ok();
    let empty = app
        .get("/api/ui/leave-requests")
        .acting_as(&staff())
        .await
        .assert_ok()
        .json();
    assert_eq!(empty["cuti"], json!([]));
    assert_eq!(empty["resign"], json!([]));

    app.post("/actions/pengajuan_cuti_resign_action.php")
        .acting_as(&staff())
        .form([
            ("action", "submit_cuti"),
            ("start_date", "2026-02-30"),
            ("end_date", "2026-03-02"),
            ("reason_ic", "Synthetic reason IC"),
            ("reason_ooc", "Synthetic reason OOC"),
        ])
        .await
        .assert_redirect_contains("/hr/leave-requests");
    let cuti_count: i64 = laravel::db::query!("SELECT COUNT(*) FROM cuti_requests")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(cuti_count, 0);

    let past_date = future_date(-1);
    app.post("/actions/pengajuan_cuti_resign_action.php")
        .acting_as(&staff())
        .form([
            ("action", "submit_cuti"),
            ("start_date", past_date.as_str()),
            ("end_date", past_date.as_str()),
            ("reason_ic", "Synthetic reason IC"),
            ("reason_ooc", "Synthetic reason OOC"),
        ])
        .await
        .assert_redirect_contains("/hr/leave-requests");

    let later_date = future_date(4);
    let earlier_date = future_date(3);
    app.post("/actions/pengajuan_cuti_resign_action.php")
        .acting_as(&staff())
        .form([
            ("action", "submit_cuti"),
            ("start_date", later_date.as_str()),
            ("end_date", earlier_date.as_str()),
            ("reason_ic", "Synthetic reason IC"),
            ("reason_ooc", "Synthetic reason OOC"),
        ])
        .await
        .assert_redirect_contains("/hr/leave-requests");

    app.post("/actions/pengajuan_cuti_resign_action.php")
        .acting_as(&staff())
        .form([
            ("action", "submit_cuti"),
            ("start_date", future_date(1).as_str()),
            ("end_date", future_date(1).as_str()),
            ("reason_ic", ""),
            ("reason_ooc", "Synthetic reason OOC"),
        ])
        .await
        .assert_redirect_contains("/hr/leave-requests");
    let cuti_count: i64 = laravel::db::query!("SELECT COUNT(*) FROM cuti_requests")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(cuti_count, 0);

    let start_date = future_date(2);
    let end_date = future_date(4);
    app.post("/actions/pengajuan_cuti_resign_action.php")
        .acting_as(&staff())
        .form([
            ("action", "submit_cuti"),
            ("start_date", start_date.as_str()),
            ("end_date", end_date.as_str()),
            ("reason_ic", "Synthetic leave IC reason"),
            ("reason_ooc", "Synthetic leave OOC reason"),
        ])
        .await
        .assert_redirect_to("/hr/leave-requests?tab=cuti");
    let row = laravel::db::query!("SELECT days_total, status FROM cuti_requests WHERE user_id = 42")
        .select_one_as::<(i32, String)>()
        .await?
        .expect("synthetic leave request exists");
    assert_eq!(row, (3, "pending".to_owned()));

    app.post("/actions/pengajuan_cuti_resign_action.php")
        .acting_as(&staff())
        .form([
            ("action", "submit_resign"),
            ("reason_ic", "Synthetic resign IC reason"),
            ("reason_ooc", "Synthetic resign OOC reason"),
        ])
        .await
        .assert_redirect_to("/hr/leave-requests?tab=resign");

    laravel::db::query!("INSERT INTO user_rh (id, full_name) VALUES (43, 'Other Synthetic Staff')")
        .insert()
        .await?;
    let other_user_id = 43;
    let other_start = future_date(5);
    let other_end = future_date(5);
    let other_code = "CT-SYNTH-OTHER";
    let other_reason = "Other user's synthetic leave reason";
    laravel::db::query!("INSERT INTO cuti_requests (user_id, request_code, start_date, end_date, days_total, reason_ic, reason_ooc) VALUES ({other_user_id}, {other_code}, {other_start}, {other_end}, 1, {other_reason}, {other_reason})")
        .insert()
        .await?;

    let history = app
        .get("/api/ui/leave-requests")
        .acting_as(&staff())
        .await
        .assert_ok()
        .json();
    assert_eq!(history["cuti"].as_array().unwrap().len(), 1);
    assert_eq!(history["resign"].as_array().unwrap().len(), 1);
    assert_eq!(history["cuti"][0]["days_total"], 3);
    assert_eq!(history["cuti"][0]["status"], "pending");
    Ok(())
}

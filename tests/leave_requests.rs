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

fn manager(role: &str) -> User {
    User {
        id: 99,
        role: role.to_owned(),
        ..staff()
    }
}

async fn create_tables() -> laravel::Result<()> {
    laravel::db::query!("DROP TABLE IF EXISTS account_logs, remember_tokens, cuti_requests, resign_requests, user_rh")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE user_rh (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, full_name VARCHAR(100) NOT NULL, role VARCHAR(100) NOT NULL DEFAULT 'Staff', division VARCHAR(150) NULL, position VARCHAR(100) NULL, batch INT NULL, is_active TINYINT(1) NOT NULL DEFAULT 1, cuti_status ENUM('active','inactive') NULL, cuti_start_date DATE NULL, cuti_end_date DATE NULL, cuti_days_total INT NULL, cuti_original_days INT NULL, cuti_approved_by INT NULL, cuti_approved_at DATETIME NULL, cuti_ended_at DATETIME NULL, cuti_ended_by INT NULL, resign_reason TEXT NULL, resigned_by INT NULL, resigned_at DATETIME NULL)")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE cuti_requests (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, user_id INT NOT NULL, request_code VARCHAR(50) NULL, start_date DATE NOT NULL, end_date DATE NOT NULL, actual_end_date DATE NULL, days_total INT NOT NULL, actual_days_used INT NULL, reason_ic TEXT NULL, reason_ooc TEXT NULL, manager_approval_reply TEXT NULL, status ENUM('pending','approved','rejected') NOT NULL DEFAULT 'pending', approved_by INT NULL, approved_at DATETIME NULL, returned_to_work_at DATETIME NULL, returned_to_work_by INT NULL, rejection_reason TEXT NULL, status_change_reason TEXT NULL, status_changed_by INT NULL, status_changed_at DATETIME NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP, UNIQUE KEY request_code (request_code), KEY idx_user_id (user_id), KEY idx_status (status), KEY idx_dates (start_date,end_date), KEY idx_approved_by (approved_by), KEY idx_cuti_requests_returned_to_work_at (returned_to_work_at))")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE resign_requests (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, user_id INT NOT NULL, request_code VARCHAR(50) NULL, reason_ic TEXT NULL, reason_ooc TEXT NULL, status ENUM('pending','approved','rejected') NOT NULL DEFAULT 'pending', approved_by INT NULL, approved_at DATETIME NULL, rejection_reason TEXT NULL, status_change_reason TEXT NULL, status_changed_by INT NULL, status_changed_at DATETIME NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP, UNIQUE KEY request_code (request_code), KEY idx_user_id (user_id), KEY idx_status (status), KEY idx_approved_by (approved_by))")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE remember_tokens (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, user_id INT NOT NULL, token_hash VARCHAR(255) NOT NULL, expired_at DATETIME NOT NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, KEY idx_user_id (user_id))")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE account_logs (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, user_id INT NOT NULL, full_name_after VARCHAR(100) NULL, position_after VARCHAR(100) NULL, pin_changed TINYINT(1) NULL DEFAULT 0, created_at DATETIME NULL)")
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
    assert_eq!(empty["can_approve"], false);
    assert_eq!(empty["pending_cuti"], json!([]));
    assert_eq!(empty["pending_resign"], json!([]));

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

#[laravel::test(app = leave_test_app)]
async fn request_details_are_owner_scoped_and_include_legacy_detail_fields(app: Application) -> laravel::Result<()> {
    create_tables().await?;
    let name = "Synthetic Detail Owner";
    let role = "Staff";
    let position = "Medic";
    laravel::db::query!(
        "INSERT INTO user_rh (id, full_name, role, position, batch) VALUES (42, {name}, {role}, {position}, 7)"
    )
    .insert()
    .await?;
    let cuti_code = "CT-SYNTH-DETAIL";
    let reason = "Synthetic detail reason";
    laravel::db::query!("INSERT INTO cuti_requests (user_id, request_code, start_date, end_date, actual_end_date, actual_days_used, days_total, reason_ic, reason_ooc, status, manager_approval_reply, rejection_reason, status_change_reason) VALUES (42, {cuti_code}, '2026-12-10', '2026-12-12', '2026-12-11', 2, 3, {reason}, {reason}, 'approved', 'Synthetic manager reply', NULL, 'Synthetic status note')")
        .insert()
        .await?;
    let cuti_id: i64 = laravel::db::query!("SELECT id FROM cuti_requests WHERE request_code = {cuti_code}")
        .scalar()
        .await?
        .expect("synthetic cuti detail exists");
    let resign_code = "RS-SYNTH-DETAIL";
    laravel::db::query!("INSERT INTO resign_requests (user_id, request_code, reason_ic, reason_ooc, status) VALUES (42, {resign_code}, {reason}, {reason}, 'pending')")
        .insert()
        .await?;
    let resign_id: i64 = laravel::db::query!("SELECT id FROM resign_requests WHERE request_code = {resign_code}")
        .scalar()
        .await?
        .expect("synthetic resign detail exists");
    laravel::db::query!("INSERT INTO user_rh (id, full_name, role, position, batch) VALUES (43, 'Synthetic Other Owner', 'Staff', 'Medic', 8)")
        .insert()
        .await?;
    let other_code = "CT-SYNTH-OTHER-DETAIL";
    laravel::db::query!("INSERT INTO cuti_requests (user_id, request_code, start_date, end_date, days_total, reason_ic, reason_ooc) VALUES (43, {other_code}, '2026-12-15', '2026-12-15', 1, {reason}, {reason})")
        .insert()
        .await?;
    let other_id: i64 = laravel::db::query!("SELECT id FROM cuti_requests WHERE request_code = {other_code}")
        .scalar()
        .await?
        .expect("synthetic other request exists");

    app.get(format!(
        "/api/ui/leave-request-detail?action=get_cuti_detail&request_id={cuti_id}"
    ))
    .await
    .assert_redirect_contains("/login");
    let cuti = app
        .get(format!(
            "/api/ui/leave-request-detail?action=get_cuti_detail&request_id={cuti_id}"
        ))
        .acting_as(&staff())
        .await
        .assert_ok()
        .json();
    assert_eq!(cuti["success"], true);
    assert_eq!(cuti["data"]["request_code"], cuti_code);
    assert_eq!(cuti["data"]["full_name"], name);
    assert_eq!(cuti["data"]["batch"], 7);
    assert_eq!(cuti["data"]["actual_days_used"], 2);
    assert_eq!(cuti["data"]["manager_approval_reply"], "Synthetic manager reply");
    assert!(cuti["data"].get("user_id").is_none());

    let resign = app
        .get(format!(
            "/dashboard/pengajuan_cuti_resign_action.php?action=get_resign_detail&request_id={resign_id}"
        ))
        .acting_as(&staff())
        .await
        .assert_ok()
        .json();
    assert_eq!(resign["data"]["request_code"], resign_code);
    assert_eq!(resign["data"]["start_date"], serde_json::Value::Null);
    assert_eq!(resign["data"]["reason_ooc"], reason);

    app.get(format!(
        "/api/ui/leave-request-detail?action=get_cuti_detail&request_id={other_id}"
    ))
    .acting_as(&staff())
    .await
    .assert_status(404);
    let manager_detail = app
        .get(format!(
            "/api/ui/leave-request-detail?action=get_cuti_detail&request_id={other_id}"
        ))
        .acting_as(&manager("Head Manager"))
        .await
        .assert_ok()
        .json();
    assert_eq!(manager_detail["data"]["request_code"], other_code);

    app.get("/api/ui/leave-request-detail?action=get_cuti_detail&request_id=0")
        .acting_as(&staff())
        .await
        .assert_status(400);
    app.get("/api/ui/leave-request-detail?action=unknown&request_id=1")
        .acting_as(&staff())
        .await
        .assert_status(400);
    app.get("/api/ui/leave-request-detail?action=get_cuti_detail&request_id=99999")
        .acting_as(&manager("Head Manager"))
        .await
        .assert_status(404);
    Ok(())
}

#[laravel::test(app = leave_test_app)]
async fn manager_approval_is_role_gated_atomic_and_revokes_resigned_tokens(app: Application) -> laravel::Result<()> {
    create_tables().await?;
    let staff_name = "Synthetic Approval Target";
    let staff_role = "Staff";
    let position = "Medic";
    laravel::db::query!(
        "INSERT INTO user_rh (id, full_name, role, position) VALUES (42, {staff_name}, {staff_role}, {position})"
    )
    .insert()
    .await?;

    let start = future_date(5);
    let end = future_date(7);
    let cuti_code = "CT-SYNTH-APPROVE";
    let reason = "Synthetic review reason";
    laravel::db::query!("INSERT INTO cuti_requests (user_id, request_code, start_date, end_date, days_total, reason_ic, reason_ooc, status) VALUES (42, {cuti_code}, {start}, {end}, 3, {reason}, {reason}, 'pending')")
        .insert()
        .await?;
    let cuti_id: i64 = laravel::db::query!("SELECT id FROM cuti_requests WHERE request_code = {cuti_code}")
        .scalar()
        .await?
        .expect("synthetic cuti fixture exists");

    let resign_code = "RS-SYNTH-APPROVE";
    laravel::db::query!("INSERT INTO resign_requests (user_id, request_code, reason_ic, reason_ooc, status) VALUES (42, {resign_code}, {reason}, {reason}, 'pending')")
        .insert()
        .await?;
    let resign_id: i64 = laravel::db::query!("SELECT id FROM resign_requests WHERE request_code = {resign_code}")
        .scalar()
        .await?
        .expect("synthetic resign fixture exists");
    let reject_cuti_code = "CT-SYNTH-REJECT";
    laravel::db::query!("INSERT INTO cuti_requests (user_id, request_code, start_date, end_date, days_total, reason_ic, reason_ooc, status) VALUES (42, {reject_cuti_code}, {start}, {end}, 3, {reason}, {reason}, 'pending')")
        .insert()
        .await?;
    let reject_cuti_id: i64 =
        laravel::db::query!("SELECT id FROM cuti_requests WHERE request_code = {reject_cuti_code}")
            .scalar()
            .await?
            .expect("synthetic rejected cuti fixture exists");
    let reject_resign_code = "RS-SYNTH-REJECT";
    laravel::db::query!("INSERT INTO resign_requests (user_id, request_code, reason_ic, reason_ooc, status) VALUES (42, {reject_resign_code}, {reason}, {reason}, 'pending')")
        .insert()
        .await?;
    let reject_resign_id: i64 =
        laravel::db::query!("SELECT id FROM resign_requests WHERE request_code = {reject_resign_code}")
            .scalar()
            .await?
            .expect("synthetic rejected resign fixture exists");
    let token_hash = "synthetic-token-hash";
    laravel::db::query!("INSERT INTO remember_tokens (user_id, token_hash, expired_at) VALUES (42, {token_hash}, DATE_ADD(NOW(), INTERVAL 1 DAY))")
        .insert()
        .await?;

    let staff_queue = app
        .get("/api/ui/leave-requests")
        .acting_as(&staff())
        .await
        .assert_ok()
        .json();
    assert_eq!(staff_queue["can_approve"], false);
    assert_eq!(staff_queue["pending_cuti"], json!([]));
    assert_eq!(staff_queue["pending_resign"], json!([]));

    let denied = app
        .post("/actions/leave-requests")
        .acting_as(&staff())
        .header("accept", "application/json")
        .form([
            ("action", "approve_cuti"),
            ("request_id", &cuti_id.to_string()),
            ("manager_approval_reply", "Synthetic approval with enough characters"),
        ])
        .await;
    denied.assert_forbidden();

    let pending = app
        .get("/api/ui/leave-requests")
        .acting_as(&manager("Assistant Manager"))
        .await
        .assert_ok()
        .json();
    assert_eq!(pending["can_approve"], true);
    assert_eq!(pending["pending_cuti"].as_array().unwrap().len(), 2);
    assert_eq!(pending["pending_resign"].as_array().unwrap().len(), 2);

    let too_short = app
        .post("/actions/leave-requests")
        .acting_as(&manager("Assisten Manager"))
        .header("accept", "application/json")
        .form([
            ("action", "approve_cuti"),
            ("request_id", &cuti_id.to_string()),
            ("manager_approval_reply", "Too short"),
        ])
        .await;
    too_short.assert_unprocessable();

    let reply = "Synthetic manager approval with sufficient detail";
    let approved_cuti = app
        .post("/actions/leave-requests")
        .acting_as(&manager("Assistant Manager"))
        .header("accept", "application/json")
        .form([
            ("action", "approve_cuti"),
            ("request_id", &cuti_id.to_string()),
            ("manager_approval_reply", reply),
        ])
        .await
        .assert_ok()
        .json();
    assert_eq!(approved_cuti["success"], true);
    let cuti_status: String = laravel::db::query!("SELECT status FROM cuti_requests WHERE id = {cuti_id}")
        .scalar()
        .await?
        .expect("synthetic cuti status exists");
    let target_leave: (String, String, i32, i64) = laravel::db::query!("SELECT cuti_status, DATE_FORMAT(cuti_start_date, '%Y-%m-%d'), cuti_days_total, cuti_approved_by FROM user_rh WHERE id = 42")
        .select_one_as()
        .await?
        .expect("synthetic target user exists");
    assert_eq!(cuti_status, "approved");
    assert_eq!(target_leave, ("active".to_owned(), start.clone(), 3, 99));

    let approved_resign = app
        .post("/actions/leave-requests")
        .acting_as(&manager("Assistant Manager"))
        .header("accept", "application/json")
        .form([("action", "approve_resign"), ("request_id", &resign_id.to_string())])
        .await
        .assert_ok()
        .json();
    assert_eq!(approved_resign["success"], true);

    let missing_rejection_reason = app
        .post("/actions/leave-requests")
        .acting_as(&manager("Director"))
        .header("accept", "application/json")
        .form([
            ("action", "reject_cuti"),
            ("request_id", &reject_cuti_id.to_string()),
            ("rejection_reason", ""),
        ])
        .await;
    missing_rejection_reason.assert_unprocessable();
    let rejection_reason = "Synthetic manager rejection reason";
    let rejected_cuti = app
        .post("/actions/leave-requests")
        .acting_as(&manager("Director"))
        .header("accept", "application/json")
        .form([
            ("action", "reject_cuti"),
            ("request_id", &reject_cuti_id.to_string()),
            ("rejection_reason", rejection_reason),
        ])
        .await
        .assert_ok()
        .json();
    assert_eq!(rejected_cuti["success"], true);
    let rejected_resign = app
        .post("/actions/leave-requests")
        .acting_as(&manager("Director"))
        .header("accept", "application/json")
        .form([
            ("action", "reject_resign"),
            ("request_id", &reject_resign_id.to_string()),
            ("rejection_reason", rejection_reason),
        ])
        .await
        .assert_ok()
        .json();
    assert_eq!(rejected_resign["success"], true);
    let rejection_state: (String, String, String, String) = laravel::db::query!("SELECT c.status, c.rejection_reason, r.status, r.rejection_reason FROM cuti_requests c CROSS JOIN resign_requests r WHERE c.id = {reject_cuti_id} AND r.id = {reject_resign_id}")
        .select_one_as()
        .await?
        .expect("synthetic rejection state exists");
    assert_eq!(
        rejection_state,
        (
            "rejected".to_owned(),
            rejection_reason.to_owned(),
            "rejected".to_owned(),
            rejection_reason.to_owned()
        )
    );
    let account_state: (bool, String) =
        laravel::db::query!("SELECT is_active, resign_reason FROM user_rh WHERE id = 42")
            .select_one_as()
            .await?
            .expect("synthetic target account state exists");
    assert_eq!(account_state, (false, format!("IC: {reason}\nOOC: {reason}")));
    let token_count: i64 = laravel::db::query!("SELECT COUNT(*) FROM remember_tokens WHERE user_id = 42")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(token_count, 0);
    let audit_count: i64 = laravel::db::query!("SELECT COUNT(*) FROM account_logs WHERE user_id = 42")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(audit_count, 4);
    Ok(())
}

#[laravel::test(app = leave_test_app)]
async fn leave_tracking_is_manager_only_and_filters_status_and_batch(app: Application) -> laravel::Result<()> {
    create_tables().await?;
    let name = "Synthetic Tracking Staff";
    let role = "Staff";
    let batch = 3;
    let start = future_date(-1);
    let end = future_date(2);
    let total_days = 4;
    laravel::db::query!(
        "INSERT INTO user_rh (id, full_name, role, position, batch, is_active, cuti_status, cuti_start_date, cuti_end_date, cuti_days_total) VALUES (42, {name}, {role}, 'Medic', {batch}, 1, 'active', {start}, {end}, {total_days})"
    )
    .insert()
    .await?;
    let resigned_name = "Synthetic Resigned Tracking Staff";
    let resigned_batch = 4;
    laravel::db::query!(
        "INSERT INTO user_rh (id, full_name, role, batch, is_active) VALUES (43, {resigned_name}, {role}, {resigned_batch}, 0)"
    )
    .insert()
    .await?;

    app.get("/api/ui/leave-tracking")
        .acting_as(&staff())
        .await
        .assert_forbidden();

    let all = app
        .get("/api/ui/leave-tracking")
        .acting_as(&manager("Manager"))
        .await
        .assert_ok()
        .json();
    assert_eq!(all["stats"]["total"], 2);
    assert_eq!(all["stats"]["on_cuti"], 1);
    assert_eq!(all["stats"]["resigned"], 1);
    assert_eq!(all["users"][0]["cuti_period_status"], "active");
    assert_eq!(all["batches"], json!([3, 4]));

    let filtered = app
        .get("/api/ui/leave-tracking?status=on_cuti&batch=3")
        .acting_as(&manager("Assistant Manager"))
        .await
        .assert_ok()
        .json();
    assert_eq!(filtered["users"].as_array().unwrap().len(), 1);
    assert_eq!(filtered["users"][0]["id"], 42);
    Ok(())
}

#[laravel::test(app = leave_test_app)]
async fn manager_can_return_staff_from_leave_early_and_audit_it_atomically(app: Application) -> laravel::Result<()> {
    create_tables().await?;
    let name = "Synthetic Early Return Staff";
    let role = "Staff";
    let batch = 5;
    let start = future_date(-2);
    let end = future_date(5);
    let total_days = 8;
    laravel::db::query!(
        "INSERT INTO user_rh (id, full_name, role, position, batch, is_active, cuti_status, cuti_start_date, cuti_end_date, cuti_days_total) VALUES (42, {name}, {role}, 'Medic', {batch}, 1, 'active', {start}, {end}, {total_days})"
    )
    .insert()
    .await?;
    let request_code = "CT-SYNTH-EARLY-RETURN";
    laravel::db::query!(
        "INSERT INTO cuti_requests (user_id, request_code, start_date, end_date, days_total, status, approved_at) VALUES (42, {request_code}, {start}, {end}, {total_days}, 'approved', NOW())"
    )
    .insert()
    .await?;

    app.post("/actions/leave-tracking")
        .acting_as(&staff())
        .form([("action", "return_cuti"), ("user_id", "42"), ("ajax", "1")])
        .await
        .assert_status(403);

    app.post("/actions/leave-tracking")
        .acting_as(&manager("Manager"))
        .form([("action", "return_cuti"), ("user_id", "42")])
        .await
        .assert_redirect_to("/hr/leave-tracking");

    let today = future_date(0);
    let user = laravel::db::query!(
        "SELECT cuti_status, DATE_FORMAT(cuti_end_date, '%Y-%m-%d') AS cuti_end_date, cuti_days_total, cuti_original_days, cuti_ended_by FROM user_rh WHERE id = 42"
    )
    .select_one_as::<(String, String, i32, i32, i64)>()
    .await?
    .expect("target staff exists");
    assert_eq!(user, ("inactive".to_owned(), today.clone(), 3, 8, 99));

    let request = laravel::db::query!(
        "SELECT DATE_FORMAT(actual_end_date, '%Y-%m-%d') AS actual_end_date, actual_days_used, DATE_FORMAT(returned_to_work_at, '%Y-%m-%d') AS returned_date, returned_to_work_by FROM cuti_requests WHERE request_code = {request_code}"
    )
    .select_one_as::<(String, i32, String, i64)>()
    .await?
    .expect("approved request exists");
    assert_eq!(request, (today, 3, future_date(0), 99));
    let audit_count: i64 = laravel::db::query!("SELECT COUNT(*) FROM account_logs WHERE user_id = 42")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(audit_count, 1);

    app.post("/dashboard/tracking_cuti_resign_action.php")
        .acting_as(&manager("Manager"))
        .form([("action", "return_cuti"), ("user_id", "42")])
        .await
        .assert_status(409)
        .assert_json(json!({"success": false, "message": "Pegawai tidak sedang dalam status cuti aktif."}));
    Ok(())
}

#[laravel::test(app = leave_test_app)]
async fn hr_history_is_division_scoped_and_reports_early_return_and_resign_rows(
    app: Application,
) -> laravel::Result<()> {
    create_tables().await?;
    let staff_name = "Synthetic HR History Staff";
    let staff_role = "Staff";
    let batch = 7;
    let start = future_date(-3);
    let end = future_date(1);
    let total_days = 5;
    laravel::db::query!(
        "INSERT INTO user_rh (id, full_name, role, division, position, batch, is_active, cuti_status, cuti_start_date, cuti_end_date, cuti_days_total, cuti_original_days, cuti_ended_at, cuti_ended_by) VALUES (42, {staff_name}, {staff_role}, 'Medis', 'Medic', {batch}, 1, 'inactive', {start}, {end}, 2, {total_days}, NOW(), 99)"
    )
    .insert()
    .await?;
    let manager_name = "Synthetic HR History Manager";
    let manager_role = "Manager";
    laravel::db::query!(
        "INSERT INTO user_rh (id, full_name, role, division, position) VALUES (99, {manager_name}, {manager_role}, 'Human Resource', 'Manager')"
    )
    .insert()
    .await?;
    let cuti_code = "CT-SYNTH-HISTORY";
    let reason = "Synthetic history reason";
    laravel::db::query!(
        "INSERT INTO cuti_requests (user_id, request_code, start_date, end_date, actual_end_date, days_total, actual_days_used, reason_ic, reason_ooc, status, approved_by, approved_at, returned_to_work_at, returned_to_work_by, status_change_reason, status_changed_by, status_changed_at) VALUES (42, {cuti_code}, {start}, {end}, {start}, 5, 2, {reason}, {reason}, 'approved', 99, NOW(), NOW(), 99, 'Synthetic audited correction', 99, NOW())"
    )
    .insert()
    .await?;
    let resign_code = "RS-SYNTH-HISTORY";
    laravel::db::query!(
        "INSERT INTO resign_requests (user_id, request_code, reason_ic, reason_ooc, status, rejection_reason) VALUES (42, {resign_code}, {reason}, {reason}, 'rejected', 'Synthetic test rejection')"
    )
    .insert()
    .await?;

    let staff_response = app.get("/api/ui/leave-history").acting_as(&staff()).await;
    staff_response.assert_forbidden();
    let hr_user = User {
        division: Some("Human Resource".to_owned()),
        role: "Manager".to_owned(),
        ..staff()
    };
    let history = app
        .get("/api/ui/leave-history")
        .acting_as(&hr_user)
        .await
        .assert_ok()
        .json();
    assert_eq!(history["stats"]["total_requesters"], 1);
    assert_eq!(history["stats"]["total_requests"], 1);
    assert_eq!(history["stats"]["approved"], 1);
    assert_eq!(history["stats"]["early_returns"], 1);
    assert_eq!(history["cuti"][0]["is_early_return"], true);
    assert_eq!(history["cuti"][0]["days_used_after_return"], 2);
    assert_eq!(history["cuti"][0]["returned_by_name"], manager_name);
    assert_eq!(history["resign"][0]["status"], "rejected");
    assert_eq!(history["can_edit_status"], true);
    Ok(())
}

#[laravel::test(app = leave_test_app)]
async fn manager_status_correction_updates_request_account_tokens_and_audit_atomically(
    app: Application,
) -> laravel::Result<()> {
    create_tables().await?;
    let staff_name = "Synthetic Status Correction Staff";
    let staff_role = "Staff";
    let position = "Medic";
    laravel::db::query!(
        "INSERT INTO user_rh (id, full_name, role, position) VALUES (42, {staff_name}, {staff_role}, {position})"
    )
    .insert()
    .await?;
    let start = future_date(4);
    let end = future_date(6);
    let reason = "Synthetic status correction reason";
    let cuti_code = "CT-SYNTH-CORRECTION";
    laravel::db::query!(
        "INSERT INTO cuti_requests (user_id, request_code, start_date, end_date, days_total, reason_ic, reason_ooc, status) VALUES (42, {cuti_code}, {start}, {end}, 3, {reason}, {reason}, 'pending')"
    )
    .insert()
    .await?;
    let cuti_id: i64 = laravel::db::query!("SELECT id FROM cuti_requests WHERE request_code = {cuti_code}")
        .scalar()
        .await?
        .expect("synthetic cuti correction request exists");
    let resign_code = "RS-SYNTH-CORRECTION";
    laravel::db::query!(
        "INSERT INTO resign_requests (user_id, request_code, reason_ic, reason_ooc, status) VALUES (42, {resign_code}, {reason}, {reason}, 'pending')"
    )
    .insert()
    .await?;
    let resign_id: i64 = laravel::db::query!("SELECT id FROM resign_requests WHERE request_code = {resign_code}")
        .scalar()
        .await?
        .expect("synthetic resign correction request exists");
    let token_hash = "synthetic-remember-token-hash";
    laravel::db::query!(
        "INSERT INTO remember_tokens (user_id, token_hash, expired_at) VALUES (42, {token_hash}, DATE_ADD(NOW(), INTERVAL 1 DAY))"
    )
    .insert()
    .await?;

    app.post("/actions/leave-requests")
        .acting_as(&staff())
        .form([
            ("action", "edit_cuti_status"),
            ("request_id", &cuti_id.to_string()),
            ("status", "approved"),
            ("status_change_reason", "Synthetic unauthorized correction"),
            ("ajax", "1"),
        ])
        .await
        .assert_status(403);
    app.post("/actions/leave-requests")
        .acting_as(&manager("Manager"))
        .form([
            ("action", "edit_cuti_status"),
            ("request_id", &cuti_id.to_string()),
            ("status", "approved"),
            ("status_change_reason", ""),
            ("ajax", "1"),
        ])
        .await
        .assert_status(422);

    app.post("/actions/leave-requests")
        .acting_as(&manager("Manager"))
        .form([
            ("action", "edit_cuti_status"),
            ("request_id", &cuti_id.to_string()),
            ("status", "approved"),
            ("status_change_reason", "Synthetic manager correction approval"),
            ("ajax", "1"),
        ])
        .await
        .assert_json(
            json!({"success": true, "message": "Status CT-SYNTH-CORRECTION diubah dari pending menjadi approved."}),
        );
    let cuti_state = laravel::db::query!(
        "SELECT c.status, c.approved_by, c.status_change_reason, u.cuti_status, DATE_FORMAT(u.cuti_start_date, '%Y-%m-%d') AS start_date, u.cuti_days_total FROM cuti_requests c JOIN user_rh u ON u.id = c.user_id WHERE c.id = {cuti_id}"
    )
    .select_one_as::<(String, i64, String, String, String, i32)>()
    .await?
    .expect("cuti correction state exists");
    assert_eq!(
        cuti_state,
        (
            "approved".to_owned(),
            99,
            "Synthetic manager correction approval".to_owned(),
            "active".to_owned(),
            start.clone(),
            3
        )
    );

    app.post("/actions/leave-requests")
        .acting_as(&manager("Manager"))
        .form([
            ("action", "edit_cuti_status"),
            ("request_id", &cuti_id.to_string()),
            ("status", "rejected"),
            ("status_change_reason", "Synthetic correction reversed approval"),
            ("ajax", "1"),
        ])
        .await
        .assert_json(
            json!({"success": true, "message": "Status CT-SYNTH-CORRECTION diubah dari approved menjadi rejected."}),
        );
    let cuti_reversed = laravel::db::query!(
        "SELECT c.status, c.rejection_reason, c.status_change_reason, u.cuti_status, u.cuti_start_date FROM cuti_requests c JOIN user_rh u ON u.id = c.user_id WHERE c.id = {cuti_id}"
    )
    .select_one_as::<(String, String, String, String, Option<String>)>()
    .await?
    .expect("reversed cuti state exists");
    assert_eq!(
        cuti_reversed,
        (
            "rejected".to_owned(),
            "Synthetic correction reversed approval".to_owned(),
            "Synthetic correction reversed approval".to_owned(),
            "inactive".to_owned(),
            None,
        )
    );

    app.post("/actions/leave-requests")
        .acting_as(&manager("Manager"))
        .form([
            ("action", "edit_resign_status"),
            ("request_id", &resign_id.to_string()),
            ("status", "approved"),
            ("status_change_reason", "Synthetic manager correction approval"),
            ("ajax", "1"),
        ])
        .await
        .assert_json(
            json!({"success": true, "message": "Status RS-SYNTH-CORRECTION diubah dari pending menjadi approved."}),
        );
    let resign_state = laravel::db::query!(
        "SELECT r.status, r.approved_by, r.status_change_reason, u.is_active FROM resign_requests r JOIN user_rh u ON u.id = r.user_id WHERE r.id = {resign_id}"
    )
    .select_one_as::<(String, i64, String, i32)>()
    .await?
    .expect("resign correction state exists");
    assert_eq!(
        resign_state,
        (
            "approved".to_owned(),
            99,
            "Synthetic manager correction approval".to_owned(),
            0
        )
    );
    let remaining_tokens: i64 = laravel::db::query!("SELECT COUNT(*) FROM remember_tokens WHERE user_id = 42")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(remaining_tokens, 0);

    app.post("/actions/leave-requests")
        .acting_as(&manager("Manager"))
        .form([
            ("action", "edit_resign_status"),
            ("request_id", &resign_id.to_string()),
            ("status", "pending"),
            ("status_change_reason", "Synthetic manager correction reversal"),
            ("ajax", "1"),
        ])
        .await
        .assert_json(
            json!({"success": true, "message": "Status RS-SYNTH-CORRECTION diubah dari approved menjadi pending."}),
        );
    let restored: i32 = laravel::db::query!("SELECT is_active FROM user_rh WHERE id = 42")
        .scalar()
        .await?
        .expect("synthetic user remains");
    assert_eq!(restored, 1);
    let audit_count: i64 = laravel::db::query!("SELECT COUNT(*) FROM account_logs WHERE user_id = 42")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(audit_count, 4);
    Ok(())
}

use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;

fn farmasi_test_app() -> Application {
    let database_url = std::env::var("FARMASI_TEST_DATABASE_URL")
        .expect("FARMASI_TEST_DATABASE_URL must point to the isolated synthetic farmasi test database");
    assert!(
        database_url.starts_with("mysql://")
            && (database_url.contains("@127.0.0.1:") || database_url.contains("@localhost:"))
            && database_url.ends_with("/ems2_farmasi_test"),
        "farmasi fixtures may only use the loopback ems2_farmasi_test database"
    );

    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing".to_owned()),
            ("APP_DEBUG", "true".to_owned()),
            ("BCRYPT_ROUNDS", "4".to_owned()),
            ("CACHE_STORE", "memory".to_owned()),
            ("FEATURE_STORE", "memory".to_owned()),
            ("QUEUE_CONNECTION", "sync".to_owned()),
            ("SESSION_DRIVER", "memory".to_owned()),
            ("WORKFLOW_STORE", "memory".to_owned()),
            ("DB_CONNECTION", "mysql".to_owned()),
            ("DATABASE_URL", database_url),
        ])
        .create()
}

fn user() -> app::models::User {
    app::models::User {
        id: 42,
        full_name: "Synthetic Pharmacy Status Tester".to_owned(),
        pin: PasswordHash::from("synthetic-hash"),
        role: "Staff".to_owned(),
        division: Some("Medis".to_owned()),
        unit_code: Some("roxwood".to_owned()),
        can_view_all_units: Some(false),
        position: Some("trainee".to_owned()),
        is_verified: true,
        is_active: true,
        remember_token: None,
    }
}

async fn create_fixtures() -> laravel::Result<()> {
    laravel::db::query!("DROP TABLE IF EXISTS user_farmasi_notifications, user_inbox, user_farmasi_force_logs, farmasi_activities, user_farmasi_sessions, user_farmasi_status, farmasi_online_settings, sales, user_rh")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE user_rh (id INT NOT NULL PRIMARY KEY, full_name VARCHAR(100) NOT NULL, role VARCHAR(100) NOT NULL, division VARCHAR(150) NULL, unit_code VARCHAR(20) NULL, can_view_all_units TINYINT(1) NULL, position VARCHAR(100) NULL, batch INT NULL, tanggal_masuk DATE NULL)")
        .update()
        .await?;
    laravel::db::query!("INSERT INTO user_rh (id, full_name, role, division, unit_code, can_view_all_units, position, batch, tanggal_masuk) VALUES (42, 'Synthetic Pharmacy Status Tester', 'Staff', 'Medis', 'roxwood', 0, 'trainee', 3, '2020-01-01'), (43, 'Synthetic Alta Tester', 'Interviewer & Trainer', 'Medical', 'alta', 0, 'paramedic', 4, '2021-02-03')")
        .insert()
        .await?;
    laravel::db::query!("CREATE TABLE farmasi_online_settings (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, max_duty_minutes INT NULL DEFAULT 0, max_online_medics INT NULL DEFAULT 0, cooldown_minutes INT NULL DEFAULT 0, updated_by INT NULL, updated_at DATETIME NULL)")
        .update()
        .await?;
    laravel::db::query!("INSERT INTO farmasi_online_settings (max_duty_minutes) VALUES (1)")
        .insert()
        .await?;
    laravel::db::query!("CREATE TABLE user_farmasi_status (user_id INT NOT NULL PRIMARY KEY, status ENUM('online','offline') NOT NULL DEFAULT 'offline', last_activity_at DATETIME NULL, last_confirm_at DATETIME NULL, auto_offline_at DATETIME NULL, current_session_number INT NULL DEFAULT 0, updated_at DATETIME NULL)")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE user_farmasi_sessions (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, user_id INT NOT NULL, medic_name VARCHAR(100) NOT NULL, medic_jabatan VARCHAR(100) NULL, session_start DATETIME NOT NULL, session_end DATETIME NULL, duration_seconds INT NULL, end_reason ENUM('manual_offline','auto_offline','force_offline','system') NULL, ended_by_user_id INT NULL, session_number INT NULL)")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE farmasi_activities (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, activity_type VARCHAR(50) NOT NULL, medic_user_id INT UNSIGNED NULL, medic_name VARCHAR(255) NOT NULL, description TEXT NOT NULL, created_at TIMESTAMP NULL DEFAULT CURRENT_TIMESTAMP)")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE user_farmasi_force_logs (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, target_user_id INT NOT NULL, forced_by_user_id INT NOT NULL, reason TEXT NOT NULL, forced_at DATETIME NOT NULL, created_at DATETIME NULL DEFAULT CURRENT_TIMESTAMP)")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE user_inbox (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, user_id INT NOT NULL, title VARCHAR(150) NOT NULL, message MEDIUMTEXT NOT NULL, type VARCHAR(50) NULL, is_read TINYINT(1) NULL DEFAULT 0, created_at DATETIME NULL DEFAULT CURRENT_TIMESTAMP)")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE user_farmasi_notifications (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, user_id INT NOT NULL, type VARCHAR(50) NOT NULL, message VARCHAR(255) NOT NULL, is_read TINYINT(1) NOT NULL DEFAULT 0, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP)")
        .update()
        .await?;
    laravel::db::query!("CREATE TABLE sales (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, consumer_name VARCHAR(100) NOT NULL DEFAULT '', medic_user_id INT NULL, medic_name VARCHAR(100) NOT NULL, medic_jabatan VARCHAR(50) NOT NULL DEFAULT '', package_name VARCHAR(100) NOT NULL DEFAULT '', unit_code VARCHAR(20) NULL, price INT NOT NULL, qty_bandage INT NOT NULL DEFAULT 0, qty_ifaks INT NOT NULL DEFAULT 0, qty_painkiller INT NOT NULL DEFAULT 0, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP)")
        .update()
        .await?;
    Ok(())
}

#[laravel::test(app = farmasi_test_app)]
async fn status_auto_offlines_expired_shift_and_records_one_activity(app: Application) -> laravel::Result<()> {
    create_fixtures().await?;
    let user_id = 42;
    laravel::db::query!(
        "INSERT INTO user_farmasi_status (user_id, status, current_session_number) VALUES ({user_id}, 'online', 3)"
    )
    .insert()
    .await?;
    laravel::db::query!("INSERT INTO user_farmasi_sessions (user_id, medic_name, medic_jabatan, session_start, session_number) VALUES (42, 'Synthetic Pharmacy Status Tester', 'trainee', DATE_SUB(NOW(), INTERVAL 61 SECOND), 3)")
        .insert()
        .await?;

    let response = app.get("/actions/get_farmasi_status.php").acting_as(&user()).await;
    response.assert_ok();
    assert_eq!(response.json(), serde_json::json!({ "status": "offline" }));
    assert_eq!(
        response.header("cache-control"),
        Some("no-store, no-cache, must-revalidate")
    );

    let reason: String = laravel::db::query!("SELECT end_reason FROM user_farmasi_sessions WHERE user_id = 42")
        .scalar()
        .await?
        .expect("expired synthetic shift is closed");
    assert_eq!(reason, "auto_offline");
    let activity_count: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM farmasi_activities WHERE activity_type = 'auto_offline' AND medic_user_id = 42"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    assert_eq!(activity_count, 1);

    laravel::db::query!("UPDATE farmasi_online_settings SET max_duty_minutes = 60")
        .update()
        .await?;
    laravel::db::query!(
        "UPDATE user_farmasi_status SET status = 'online', current_session_number = 4 WHERE user_id = 42"
    )
    .update()
    .await?;
    laravel::db::query!(
        "INSERT INTO user_farmasi_status (user_id, status, current_session_number) VALUES (43, 'online', 2)"
    )
    .insert()
    .await?;
    laravel::db::query!("INSERT INTO user_farmasi_sessions (user_id, medic_name, medic_jabatan, session_start, session_number) VALUES (42, 'Synthetic Pharmacy Status Tester', 'trainee', DATE_SUB(NOW(), INTERVAL 120 SECOND), 4), (43, 'Synthetic Alta Tester', 'paramedic', DATE_SUB(NOW(), INTERVAL 240 SECOND), 2)")
        .insert()
        .await?;
    laravel::db::query!("INSERT INTO sales (medic_user_id, medic_name, unit_code, price, created_at) VALUES (42, 'Synthetic Pharmacy Status Tester', 'roxwood', 100, NOW()), (42, 'Synthetic Pharmacy Status Tester', 'roxwood', 50, DATE_SUB(NOW(), INTERVAL 10 DAY)), (43, 'Synthetic Alta Tester', 'alta', 500, NOW())")
        .insert()
        .await?;

    let online = app.get("/actions/get_online_medics.php").acting_as(&user()).await;
    online.assert_ok();
    let medics = online.json();
    assert_eq!(medics.as_array().map(Vec::len), Some(1));
    assert_eq!(medics[0]["user_id"], 42);
    assert_eq!(medics[0]["medic_role_label"], "Staff");
    assert_eq!(medics[0]["medic_division_label"], "Medis");
    assert_eq!(medics[0]["medic_position_label"], "Trainee");
    assert_eq!(medics[0]["total_transaksi"], 1);
    assert_eq!(medics[0]["total_transaksi_semua"], 2);
    assert_eq!(medics[0]["weekly_transaksi"], 1);
    assert_eq!(medics[0]["total_pendapatan"], 100);
    assert_eq!(medics[0]["bonus_40"], 40);
    assert!(
        medics[0]["current_online_seconds"]
            .as_i64()
            .is_some_and(|value| value >= 120)
    );
    assert_ne!(medics[0]["join_duration_text"], "-");

    app.post("/actions/ping_farmasi_activity.php")
        .acting_as(&user())
        .await
        .assert_status(204);
    let last_activity: Option<String> = laravel::db::query!(
        "SELECT DATE_FORMAT(last_activity_at, '%Y-%m-%d %H:%i:%s') FROM user_farmasi_status WHERE user_id = 42"
    )
    .scalar()
    .await?;
    assert!(last_activity.is_some());

    laravel::db::query!("UPDATE farmasi_online_settings SET cooldown_minutes = 10")
        .update()
        .await?;
    let limits = app
        .get("/actions/check_farmasi_duty_limits.php")
        .acting_as(&user())
        .await;
    limits.assert_ok();
    assert_eq!(
        limits.header("cache-control"),
        Some("no-store, no-cache, must-revalidate")
    );
    let limits_json = limits.json();
    assert_eq!(limits_json["success"], true);
    assert_eq!(limits_json["max_duty_minutes"], 60);
    assert_eq!(limits_json["max_duty_seconds"], 3600);
    assert_eq!(limits_json["current_session_minutes"], 2);
    assert_eq!(limits_json["should_auto_offline"], false);
    assert_eq!(limits_json["auto_offline_reason"], "");
    assert!(
        limits_json["cooldown_remaining_seconds"]
            .as_i64()
            .is_some_and(|value| value > 0)
    );
    assert!(
        limits_json["cooldown_remaining_minutes"]
            .as_i64()
            .is_some_and(|value| value > 0)
    );
    laravel::db::query!("UPDATE farmasi_online_settings SET cooldown_minutes = 0")
        .update()
        .await?;

    let invalid = app
        .post("/actions/toggle_farmasi_status.php")
        .acting_as(&user())
        .json(serde_json::json!({ "status": "away" }))
        .await;
    invalid.assert_ok();
    assert_eq!(
        invalid.json(),
        serde_json::json!({ "success": false, "message": "Status tidak valid" })
    );

    let offline = app
        .post("/actions/toggle_farmasi_status.php")
        .acting_as(&user())
        .json(serde_json::json!({ "status": "offline" }))
        .await;
    offline.assert_ok();
    assert_eq!(
        offline.json(),
        serde_json::json!({ "success": true, "status": "offline" })
    );
    let closed_session: (String, i64) = laravel::db::query!(
        "SELECT end_reason, ended_by_user_id FROM user_farmasi_sessions WHERE user_id = 42 AND session_end IS NOT NULL ORDER BY id DESC LIMIT 1"
    )
    .select_one_as()
    .await?
    .expect("manual toggle closes the active session");
    assert_eq!(closed_session, ("manual_offline".to_owned(), 42));

    laravel::db::query!("UPDATE farmasi_online_settings SET max_online_medics = 1, cooldown_minutes = 0")
        .update()
        .await?;
    let at_capacity = app
        .post("/actions/toggle_farmasi_status.php")
        .acting_as(&user())
        .json(serde_json::json!({ "status": "online" }))
        .await;
    assert_eq!(
        at_capacity.json(),
        serde_json::json!({ "success": false, "message": "Maksimal medis online sudah tercapai." })
    );
    let status: String = laravel::db::query!("SELECT status FROM user_farmasi_status WHERE user_id = 42")
        .scalar()
        .await?
        .expect("status remains present after capacity rejection");
    assert_eq!(status, "offline");

    laravel::db::query!("UPDATE user_farmasi_status SET status = 'offline' WHERE user_id = 43")
        .update()
        .await?;
    laravel::db::query!("UPDATE farmasi_online_settings SET max_online_medics = 0, cooldown_minutes = 10")
        .update()
        .await?;
    let in_cooldown = app
        .post("/actions/toggle_farmasi_status.php")
        .acting_as(&user())
        .json(serde_json::json!({ "status": "online" }))
        .await;
    let cooldown_response = in_cooldown.json();
    assert_eq!(cooldown_response["success"], false);
    assert!(
        cooldown_response["message"]
            .as_str()
            .unwrap_or_default()
            .starts_with("Cooldown masih aktif.")
    );

    laravel::db::query!("UPDATE farmasi_online_settings SET cooldown_minutes = 0")
        .update()
        .await?;
    let online_again = app
        .post("/actions/toggle_farmasi_status.php")
        .acting_as(&user())
        .json(serde_json::json!({ "status": "online" }))
        .await;
    online_again.assert_ok();
    assert_eq!(
        online_again.json(),
        serde_json::json!({ "success": true, "status": "online" })
    );
    let current_session_number: i64 =
        laravel::db::query!("SELECT current_session_number FROM user_farmasi_status WHERE user_id = 42")
            .scalar()
            .await?
            .expect("online status points to the current session");
    assert_eq!(current_session_number, 5);
    let session_count: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM user_farmasi_sessions WHERE user_id = 42 AND session_end IS NULL"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    assert_eq!(session_count, 1);
    let repeated_online = app
        .post("/actions/toggle_farmasi_status.php")
        .acting_as(&user())
        .json(serde_json::json!({ "status": "online" }))
        .await;
    repeated_online.assert_ok();
    assert_eq!(
        repeated_online.json(),
        serde_json::json!({ "success": true, "status": "online" })
    );
    let session_count: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM user_farmasi_sessions WHERE user_id = 42 AND session_end IS NULL"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    assert_eq!(session_count, 1);

    let invalid_force = app
        .post("/actions/force_offline_medis.php")
        .acting_as(&user())
        .json(serde_json::json!({ "target_user_id": 0, "reason": "abc" }))
        .await;
    assert_eq!(
        invalid_force.json(),
        serde_json::json!({ "success": false, "message": "Data tidak valid" })
    );
    laravel::db::query!("UPDATE user_farmasi_status SET status = 'online' WHERE user_id = 43")
        .update()
        .await?;
    let force_reason = "Tes <script>\nlanjut";
    let forced = app
        .post("/actions/force_offline_medis.php")
        .acting_as(&user())
        .json(serde_json::json!({ "target_user_id": 43, "reason": force_reason }))
        .await;
    forced.assert_ok();
    assert_eq!(forced.json(), serde_json::json!({ "success": true }));
    let target_status: (String, i64) =
        laravel::db::query!("SELECT status, current_session_number FROM user_farmasi_status WHERE user_id = 43")
            .select_one_as()
            .await?
            .expect("target status row is updated");
    assert_eq!(target_status, ("offline".to_owned(), 0));
    let force_metadata: (String, i64) = laravel::db::query!(
        "SELECT end_reason, ended_by_user_id FROM user_farmasi_sessions WHERE user_id = 43 AND session_end IS NOT NULL ORDER BY session_start DESC LIMIT 1"
    )
    .select_one_as()
    .await?
    .expect("latest target session is closed");
    assert_eq!(force_metadata, ("force_offline".to_owned(), 42));
    let force_log: (i64, i64, String) = laravel::db::query!(
        "SELECT target_user_id, forced_by_user_id, reason FROM user_farmasi_force_logs ORDER BY id DESC LIMIT 1"
    )
    .select_one_as()
    .await?
    .expect("force action is recorded");
    assert_eq!(force_log, (43, 42, force_reason.to_owned()));
    let inbox_message: String = laravel::db::query!(
        "SELECT message FROM user_inbox WHERE user_id = 43 AND type = 'force_offline' ORDER BY id DESC LIMIT 1"
    )
    .scalar()
    .await?
    .expect("target receives an inbox notification");
    assert!(inbox_message.contains("&lt;script&gt;<br>lanjut"));
    let activity_count: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM farmasi_activities WHERE activity_type = 'force_offline' AND medic_user_id = 43"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    assert_eq!(activity_count, 1);

    let denied_settings = app
        .post("/actions/save_farmasi_settings.php")
        .acting_as(&user())
        .json(serde_json::json!({ "max_online_medics": 2, "max_duty_duration": "01:00:00", "cooldown_minutes": 5 }))
        .await;
    assert_eq!(
        denied_settings.json(),
        serde_json::json!({ "success": false, "message": "Akses ditolak" })
    );
    let mut settings_manager = user();
    settings_manager.division = Some("General Affair".to_owned());
    let invalid_duration = app
        .post("/actions/save_farmasi_settings.php")
        .acting_as(&settings_manager)
        .json(serde_json::json!({ "max_online_medics": 2, "max_duty_duration": "1:60:00", "cooldown_minutes": 5 }))
        .await;
    assert_eq!(
        invalid_duration.json(),
        serde_json::json!({
            "success": false,
            "message": "Format maksimal waktu jaga harus HH:MM:SS atau H:MM:SS"
        })
    );
    let saved_settings = app
        .post("/actions/save_farmasi_settings.php")
        .acting_as(&settings_manager)
        .json(serde_json::json!({
            "max_online_medics": -4,
            "max_duty_duration": "1:02:30",
            "max_duty_minutes": 9,
            "cooldown_minutes": "7"
        }))
        .await;
    saved_settings.assert_ok();
    assert_eq!(
        saved_settings.json(),
        serde_json::json!({
            "success": true,
            "message": "Settings berhasil disimpan",
            "settings": { "max_online_medics": 0, "max_duty_minutes": 63, "cooldown_minutes": 7 }
        })
    );
    let saved_row: (i32, i32, i32, i64) = laravel::db::query!(
        "SELECT max_online_medics, max_duty_minutes, cooldown_minutes, updated_by FROM farmasi_online_settings WHERE id = 1"
    )
    .select_one_as()
    .await?
    .expect("authorized settings save upserts row 1");
    assert_eq!(saved_row, (0, 63, 7, 42));
    let settings_activity: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM farmasi_activities WHERE activity_type = 'settings_update' AND medic_user_id = 42"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    assert_eq!(settings_activity, 1);

    laravel::db::query!(
        "UPDATE user_farmasi_status SET auto_offline_at = NOW(), last_activity_at = NULL, last_confirm_at = NULL WHERE user_id = 42"
    )
    .update()
    .await?;
    laravel::db::query!("INSERT INTO user_farmasi_notifications (user_id, type, message, is_read) VALUES (42, 'check_online', 'Synthetic confirmation reminder', 0), (42, 'other', 'Synthetic unrelated reminder', 0)")
        .insert()
        .await?;
    let confirmed = app.post("/actions/confirm_farmasi_online.php").acting_as(&user()).await;
    confirmed.assert_ok();
    assert_eq!(confirmed.text(), "OK");
    let confirmation: (String, Option<String>, Option<String>) = laravel::db::query!(
        "SELECT status, DATE_FORMAT(last_confirm_at, '%Y-%m-%d %H:%i:%s'), DATE_FORMAT(auto_offline_at, '%Y-%m-%d %H:%i:%s') FROM user_farmasi_status WHERE user_id = 42"
    )
    .select_one_as()
    .await?
    .expect("confirmation resets online timer");
    assert_eq!(confirmation.0, "online");
    assert!(confirmation.1.is_some());
    assert_eq!(confirmation.2, None);
    let unread_check_online: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM user_farmasi_notifications WHERE user_id = 42 AND type = 'check_online' AND is_read = 0"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    let unrelated_notifications: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM user_farmasi_notifications WHERE user_id = 42 AND type = 'other'"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    assert_eq!(unread_check_online, 0);
    assert_eq!(unrelated_notifications, 1);

    let selected_offline = app.post("/actions/set_farmasi_offline.php").acting_as(&user()).await;
    selected_offline.assert_ok();
    assert_eq!(selected_offline.text(), "OK");
    let offline_state: (String, Option<String>) = laravel::db::query!(
        "SELECT status, DATE_FORMAT(auto_offline_at, '%Y-%m-%d %H:%i:%s') FROM user_farmasi_status WHERE user_id = 42"
    )
    .select_one_as()
    .await?
    .expect("offline choice updates the status row");
    assert_eq!(offline_state.0, "offline");
    assert!(offline_state.1.is_some());
    let remaining_notifications: i64 =
        laravel::db::query!("SELECT COUNT(*) AS total FROM user_farmasi_notifications WHERE user_id = 42")
            .scalar()
            .await?
            .unwrap_or_default();
    assert_eq!(remaining_notifications, 0);
    laravel::db::query!(
        "UPDATE user_farmasi_status SET status = 'online', current_session_number = 5 WHERE user_id = 42"
    )
    .update()
    .await?;
    laravel::db::query!("INSERT INTO user_farmasi_notifications (user_id, type, message, is_read) VALUES (42, 'check_online', 'Synthetic reminder message', 0)")
        .insert()
        .await?;
    let notification = app.get("/actions/check_farmasi_notif.php").acting_as(&user()).await;
    notification.assert_ok();
    assert_eq!(notification.header("cache-control"), Some("no-store"));
    assert_eq!(
        notification.json(),
        serde_json::json!({ "has_notif": true, "message": "Synthetic reminder message", "status": "online" })
    );
    let guest_notification = app.get("/actions/check_farmasi_notif.php").await;
    assert_eq!(
        guest_notification.json(),
        serde_json::json!({ "has_notif": false, "status": "offline" })
    );
    for _ in 0..30 {
        app.get("/actions/check_farmasi_notif.php")
            .acting_as(&user())
            .with_ip([127, 0, 0, 9])
            .await
            .assert_ok();
    }
    let blocked = app
        .get("/actions/check_farmasi_notif.php")
        .acting_as(&user())
        .with_ip([127, 0, 0, 9])
        .await;
    assert_eq!(blocked.status(), 429);
    assert!(
        blocked
            .header("retry-after")
            .and_then(|value| value.parse::<u64>().ok())
            .is_some_and(|seconds| seconds > 0)
    );
    let payload = blocked.json();
    assert_eq!(payload["success"], false);
    assert_eq!(payload["message"], "Pengecekan notifikasi terlalu sering.");
    assert!(payload["retry_after"].as_u64().is_some_and(|seconds| seconds > 0));
    app.get("/actions/check_farmasi_notif.php")
        .acting_as(&user())
        .with_ip([127, 0, 0, 10])
        .await
        .assert_ok();
    let mut other_user = user();
    other_user.id = 43;
    app.get("/actions/check_farmasi_notif.php")
        .acting_as(&other_user)
        .with_ip([127, 0, 0, 9])
        .await
        .assert_ok();
    let auto_offline = app.post("/actions/auto_offline_farmasi.php").acting_as(&user()).await;
    auto_offline.assert_ok();
    assert_eq!(
        auto_offline.json(),
        serde_json::json!({ "success": true, "message": "Auto offline berhasil", "status": "offline" })
    );
    let auto_offline_state: (String, i64) =
        laravel::db::query!("SELECT status, current_session_number FROM user_farmasi_status WHERE user_id = 42")
            .select_one_as()
            .await?
            .expect("auto-offline sets offline status and resets session number");
    assert_eq!(auto_offline_state, ("offline".to_owned(), 0));
    let auto_offline_session_reason: String = laravel::db::query!(
        "SELECT end_reason FROM user_farmasi_sessions WHERE user_id = 42 AND session_end IS NOT NULL ORDER BY id DESC LIMIT 1"
    )
    .scalar()
    .await?
    .expect("auto-offline closes the current shift");
    assert_eq!(auto_offline_session_reason, "auto_offline");

    laravel::db::query!("INSERT INTO sales (consumer_name, medic_user_id, medic_name, medic_jabatan, package_name, unit_code, price, created_at) VALUES (' ab-123456-xy ', 42, 'Synthetic Pharmacy Status Tester', 'trainee', '<b>Detox</b>', 'roxwood', 250, NOW())")
        .insert()
        .await?;
    let medic_export = app
        .get("/actions/export_rekap_farmasi.php?export=medic&range=today")
        .acting_as(&user())
        .await;
    medic_export.assert_ok();
    assert_eq!(
        medic_export.header("content-type"),
        Some("application/vnd.ms-excel; charset=utf-8")
    );
    assert!(
        medic_export
            .header("content-disposition")
            .unwrap_or_default()
            .contains("rekap_farmasi_")
    );
    let medic_export_body = medic_export.text();
    assert!(medic_export_body.contains("AB123456XY"));
    assert!(medic_export_body.contains("&lt;b&gt;Detox&lt;/b&gt;"));
    assert!(!medic_export_body.contains("Synthetic Alta Tester"));
    let all_export = app
        .get("/actions/export_rekap_farmasi.php?export=medic&show_all=1&range=today")
        .acting_as(&user())
        .await;
    all_export.assert_ok();
    assert!(all_export.text().contains("Synthetic Alta Tester"));
    let invalid_export = app
        .get("/actions/export_rekap_farmasi.php?export=invalid")
        .acting_as(&user())
        .await;
    assert_eq!(invalid_export.text(), "Export tidak valid");
    Ok(())
}

#[laravel::test(app = farmasi_test_app)]
async fn heartbeat_reports_only_online_farmasi_sessions_as_active(app: Application) -> laravel::Result<()> {
    create_fixtures().await?;

    app.get("/actions/heartbeat.php")
        .await
        .assert_json(serde_json::json!({ "active": false }));

    laravel::db::query!("INSERT INTO user_farmasi_status (user_id, status) VALUES (42, 'offline')")
        .insert()
        .await?;
    app.get("/actions/heartbeat.php")
        .acting_as(&user())
        .await
        .assert_json(serde_json::json!({ "active": false }));
    let offline_activity_is_null =
        laravel::db::query!("SELECT last_activity_at IS NULL FROM user_farmasi_status WHERE user_id = 42")
            .scalar::<i64>()
            .await?
            .unwrap_or_default();
    assert_eq!(offline_activity_is_null, 1);

    laravel::db::query!("UPDATE user_farmasi_status SET status = 'online' WHERE user_id = 42")
        .update()
        .await?;
    let response = app.get("/actions/heartbeat.php").acting_as(&user()).await;
    response.assert_ok();
    let payload = response.json();
    assert_eq!(payload["active"], true);
    assert!(payload["time"].as_str().is_some_and(|time| time.len() == 19));
    let online_activity = laravel::db::query!(
        "SELECT DATE_FORMAT(last_activity_at, '%Y-%m-%d %H:%i:%s') FROM user_farmasi_status WHERE user_id = 42"
    )
    .scalar::<String>()
    .await?
    .unwrap_or_default();
    assert_eq!(online_activity, payload["time"].as_str().unwrap_or_default());

    Ok(())
}

#[laravel::test(app = farmasi_test_app)]
async fn heartbeat_limits_each_user_to_120_requests_per_minute(app: Application) -> laravel::Result<()> {
    create_fixtures().await?;
    laravel::db::query!("INSERT INTO user_farmasi_status (user_id, status) VALUES (42, 'online')")
        .insert()
        .await?;

    for _ in 0..120 {
        app.get("/actions/heartbeat.php")
            .acting_as(&user())
            .with_ip([127, 0, 0, 9])
            .await
            .assert_ok();
    }
    let blocked = app
        .get("/actions/heartbeat.php")
        .acting_as(&user())
        .with_ip([127, 0, 0, 9])
        .await;
    assert_eq!(blocked.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(
        blocked
            .header("retry-after")
            .and_then(|value| value.parse::<u64>().ok())
            .is_some_and(|seconds| seconds > 0)
    );
    let payload = blocked.json();
    assert_eq!(payload["success"], false);
    assert_eq!(payload["message"], "Heartbeat terlalu sering.");
    assert!(payload["retry_after"].as_u64().is_some_and(|seconds| seconds > 0));

    app.get("/actions/heartbeat.php")
        .acting_as(&user())
        .with_ip([127, 0, 0, 10])
        .await
        .assert_ok();
    let mut other_user = user();
    other_user.id = 43;
    app.get("/actions/heartbeat.php")
        .acting_as(&other_user)
        .with_ip([127, 0, 0, 9])
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn status_requires_an_authenticated_session(app: Application) {
    app.get("/actions/get_farmasi_status.php")
        .await
        .assert_redirect_contains("/login");
    app.get("/actions/get_online_medics.php")
        .await
        .assert_redirect_contains("/login");
    app.get("/actions/check_farmasi_duty_limits.php")
        .await
        .assert_redirect_contains("/login");
    app.post("/actions/ping_farmasi_activity.php").await.assert_status(204);
    app.post("/actions/toggle_farmasi_status.php")
        .json(serde_json::json!({ "status": "online" }))
        .await
        .assert_status(401);
    app.post("/actions/force_offline_medis.php")
        .json(serde_json::json!({ "target_user_id": 42, "reason": "test reason" }))
        .await
        .assert_status(401);
    app.post("/actions/save_farmasi_settings.php")
        .json(serde_json::json!({ "max_online_medics": 1 }))
        .await
        .assert_status(401);
    app.post("/actions/confirm_farmasi_online.php").await.assert_status(401);
    app.post("/actions/set_farmasi_offline.php").await.assert_status(401);
    app.post("/actions/auto_offline_farmasi.php")
        .await
        .assert_json(serde_json::json!({ "success": false, "message": "Unauthorized" }));
    app.get("/actions/check_farmasi_notif.php")
        .await
        .assert_json(serde_json::json!({ "has_notif": false, "status": "offline" }));
}

#[laravel::test(app = farmasi_test_app)]
async fn pharmacy_sales_feed_filters_by_staff_and_effective_unit(app: Application) -> laravel::Result<()> {
    create_fixtures().await?;
    laravel::db::query!("INSERT INTO sales (consumer_name, medic_user_id, medic_name, medic_jabatan, package_name, unit_code, price, qty_bandage, qty_ifaks, qty_painkiller, created_at) VALUES ('SYNTHETIC-A1B2C3', 42, 'Synthetic Pharmacy Status Tester', 'paramedic', 'Synthetic Pack A', 'roxwood', 120, 2, 1, 0, NOW()), ('SYNTHETIC-G7H8I9', 43, 'Synthetic Roxwood Colleague', 'paramedic', 'Synthetic Pack C', 'roxwood', 180, 3, 0, 1, NOW()), ('SYNTHETIC-D4E5F6', 43, 'Synthetic Alta Tester', 'paramedic', 'Synthetic Pack B', 'alta', 250, 1, 0, 1, NOW())")
        .insert()
        .await?;
    app.get("/api/ui/pharmacy-sales?range=today")
        .acting_as(&user())
        .await
        .assert_status(403);
    let mut viewer = user();
    viewer.position = Some("paramedic".to_owned());

    let own = app.get("/api/ui/pharmacy-sales?range=today").acting_as(&viewer).await;
    own.assert_ok();
    let own_body = own.json();
    assert_eq!(own_body["sales"].as_array().map(Vec::len), Some(1));
    assert_eq!(own_body["sales"][0]["consumer_name"], "SYNTHETIC-A1B2C3");

    let all = app
        .get("/api/ui/pharmacy-sales?range=today&show_all=1")
        .acting_as(&viewer)
        .await;
    all.assert_ok();
    assert_eq!(all.json()["sales"].as_array().map(Vec::len), Some(2));
    Ok(())
}

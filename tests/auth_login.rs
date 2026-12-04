use laravel::testing::prelude::*;

async fn create_auth_tables() -> laravel::Result<()> {
    laravel::db::query!(
        "CREATE TABLE user_rh (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, full_name VARCHAR(100) NOT NULL UNIQUE, pin VARCHAR(255) NOT NULL, role VARCHAR(50) NOT NULL, division VARCHAR(150) NULL, unit_code VARCHAR(20) NULL, can_view_all_units TINYINT(1) NULL, position VARCHAR(100) NULL, cuti_status VARCHAR(30) NULL, cuti_start_date DATE NULL, cuti_end_date DATE NULL, is_verified TINYINT(1) NOT NULL DEFAULT 0, is_active TINYINT(1) NOT NULL DEFAULT 1)"
    )
    .update()
    .await?;
    laravel::db::query!(
        "CREATE TABLE remember_tokens (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, user_id INT NOT NULL, token_hash VARCHAR(255) NOT NULL, expired_at DATETIME NOT NULL, created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP, INDEX (user_id))"
    )
    .update()
    .await?;
    Ok(())
}

#[laravel::test]
async fn check_session_returns_false_without_a_session_or_cookie(app: Application) -> laravel::Result<()> {
    app.get("/auth/check_session.php")
        .await
        .assert_json(serde_json::json!({"valid": false}));
    Ok(())
}

#[laravel::test]
async fn check_session_preserves_an_authenticated_session_when_cookie_is_empty_or_malformed(
    app: Application,
) -> laravel::Result<()> {
    create_auth_tables().await?;
    let pin = laravel::hash::make("1234").await?;
    let full_name = "Synthetic Session State Tester";
    let role = "Staff";
    let position = "trainee";
    laravel::db::query!(
        "INSERT INTO user_rh (full_name, pin, role, position, is_verified, is_active) VALUES ({full_name}, {pin}, {role}, {position}, 1, 1)"
    )
    .insert()
    .await?;
    let login = app
        .post("/auth/login_process.php")
        .form(serde_json::json!({
            "full_name": full_name,
            "pin": "1234",
            "login_unit": "roxwood"
        }))
        .await;

    app.get("/auth/check_session.php")
        .with_cookies_from(&login)
        .cookie("remember_login", "")
        .await
        .assert_json(serde_json::json!({"valid": true}));
    app.get("/auth/check_session.php")
        .with_cookies_from(&login)
        .cookie("remember_login", "malformed-cookie")
        .await
        .assert_json(serde_json::json!({"valid": true}));
    Ok(())
}

#[laravel::test]
async fn check_session_accepts_a_matching_legacy_remember_cookie_without_restoring_session(
    app: Application,
) -> laravel::Result<()> {
    create_auth_tables().await?;
    let pin = laravel::hash::make("1234").await?;
    let full_name = "Synthetic Check Session Tester";
    let role = "Staff";
    let position = "trainee";
    laravel::db::query!(
        "INSERT INTO user_rh (full_name, pin, role, position, is_verified, is_active) VALUES ({full_name}, {pin}, {role}, {position}, 1, 1)"
    )
    .insert()
    .await?;
    let user_id: i64 = laravel::db::query!("SELECT id FROM user_rh WHERE full_name = {full_name}")
        .scalar()
        .await?
        .expect("akun sintetis memiliki id");
    let token = "synthetic-check-session-token";
    let token_hash = laravel::hash::make(token).await?;
    laravel::db::query!(
        "INSERT INTO remember_tokens (user_id, token_hash, expired_at) VALUES ({user_id}, {token_hash}, DATE_ADD(NOW(), INTERVAL 30 DAY))"
    )
    .insert()
    .await?;

    app.get("/auth/check_session.php")
        .cookie("remember_login", format!("{user_id}:{token}"))
        .await
        .assert_json(serde_json::json!({"valid": true}))
        .assert_guest();
    Ok(())
}

#[laravel::test]
async fn check_session_rejects_an_expired_token_and_expires_its_cookie(app: Application) -> laravel::Result<()> {
    create_auth_tables().await?;
    let pin = laravel::hash::make("1234").await?;
    let full_name = "Synthetic Expired Session Tester";
    let role = "Staff";
    let position = "trainee";
    laravel::db::query!(
        "INSERT INTO user_rh (full_name, pin, role, position, is_verified, is_active) VALUES ({full_name}, {pin}, {role}, {position}, 1, 1)"
    )
    .insert()
    .await?;
    let user_id: i64 = laravel::db::query!("SELECT id FROM user_rh WHERE full_name = {full_name}")
        .scalar()
        .await?
        .expect("akun sintetis memiliki id");
    let token = "synthetic-expired-session-token";
    let token_hash = laravel::hash::make(token).await?;
    laravel::db::query!(
        "INSERT INTO remember_tokens (user_id, token_hash, expired_at) VALUES ({user_id}, {token_hash}, DATE_SUB(NOW(), INTERVAL 1 DAY))"
    )
    .insert()
    .await?;

    app.get("/auth/check_session.php")
        .cookie("remember_login", format!("{user_id}:{token}"))
        .await
        .assert_json(serde_json::json!({"valid": false}))
        .assert_cookie_expired("remember_login")
        .assert_guest();
    Ok(())
}

#[laravel::test]
async fn check_session_invalid_token_destroys_the_session_and_expires_cookie(app: Application) -> laravel::Result<()> {
    create_auth_tables().await?;
    let pin = laravel::hash::make("1234").await?;
    let full_name = "Synthetic Invalid Session Tester";
    let role = "Staff";
    let position = "trainee";
    laravel::db::query!(
        "INSERT INTO user_rh (full_name, pin, role, position, is_verified, is_active) VALUES ({full_name}, {pin}, {role}, {position}, 1, 1)"
    )
    .insert()
    .await?;
    let login = app
        .post("/auth/login_process.php")
        .form(serde_json::json!({
            "full_name": full_name,
            "pin": "1234",
            "login_unit": "roxwood"
        }))
        .await;
    let user_id: i64 = laravel::db::query!("SELECT id FROM user_rh WHERE full_name = {full_name}")
        .scalar()
        .await?
        .expect("akun sintetis memiliki id");

    app.get("/auth/check_session.php")
        .with_cookies_from(&login)
        .cookie("remember_login", format!("{user_id}:synthetic-invalid-token"))
        .await
        .assert_json(serde_json::json!({"valid": false}))
        .assert_cookie_expired("remember_login")
        .assert_guest();
    Ok(())
}

#[laravel::test]
async fn synthetic_user_can_log_in_and_open_the_protected_dashboard(app: Application) -> laravel::Result<()> {
    create_auth_tables().await?;

    let pin = laravel::hash::make("1234").await?;
    let full_name = "dr. Synthetic Tester, Sp.OG";
    let role = "Staff";
    let position = "Interviewer";
    laravel::db::query!(
        "INSERT INTO user_rh (full_name, pin, role, position, is_verified, is_active) VALUES ({full_name}, {pin}, {role}, {position}, 1, 1)"
    )
    .update()
    .await?;

    let login = app
        .post("/auth/login_process.php")
        .form(serde_json::json!({
            "full_name": "Synthetic Tester",
            "pin": "1234",
            "login_unit": "roxwood"
        }))
        .await;
    login.assert_redirect_to("/pharmacy/recap");
    login.assert_cookie_present("remember_login");

    app.get("/dashboard/index.php")
        .with_cookies_from(&login)
        .await
        .assert_ok();

    let user_id: i64 = laravel::db::query!("SELECT id FROM user_rh WHERE full_name = {full_name}")
        .scalar()
        .await?
        .expect("akun sintetis memiliki id");
    app.post("/auth/logout.php")
        .with_cookies_from(&login)
        .await
        .assert_redirect_to("/login?unit=roxwood")
        .assert_cookie_expired("remember_login");
    let token_count = laravel::db::query!("SELECT COUNT(*) AS total FROM remember_tokens WHERE user_id = {user_id}")
        .scalar::<i64>()
        .await?
        .unwrap_or_default();
    assert_eq!(token_count, 0);

    Ok(())
}

#[laravel::test]
async fn trainee_cannot_open_the_pharmacy_recap_page(app: Application) -> laravel::Result<()> {
    create_auth_tables().await?;
    let pin = laravel::hash::make("1234").await?;
    let full_name = "Synthetic Trainee Recap Tester";
    let role = "Staff";
    let position = "trainee";
    laravel::db::query!(
        "INSERT INTO user_rh (full_name, pin, role, position, is_verified, is_active) VALUES ({full_name}, {pin}, {role}, {position}, 1, 1)"
    )
    .insert()
    .await?;

    let login = app
        .post("/auth/login_process.php")
        .form(serde_json::json!({
            "full_name": full_name,
            "pin": "1234",
            "login_unit": "roxwood"
        }))
        .await;
    app.get("/dashboard/rekap_farmasi.php")
        .with_cookies_from(&login)
        .await
        .assert_status(403);
    Ok(())
}

#[laravel::test]
async fn legacy_get_logout_revokes_the_session_and_remember_token(app: Application) -> laravel::Result<()> {
    create_auth_tables().await?;
    let pin = laravel::hash::make("7531").await?;
    let full_name = "Synthetic Legacy Logout Tester";
    let role = "Staff";
    let position = "trainee";
    let unit_code = "alta";
    laravel::db::query!(
        "INSERT INTO user_rh (full_name, pin, role, position, unit_code, is_verified, is_active) VALUES ({full_name}, {pin}, {role}, {position}, {unit_code}, 1, 1)"
    )
    .insert()
    .await?;
    let login = app
        .post("/auth/login_process.php")
        .form(serde_json::json!({
            "full_name": full_name,
            "pin": "7531",
            "login_unit": "alta"
        }))
        .await;
    let user_id: i64 = laravel::db::query!("SELECT id FROM user_rh WHERE full_name = {full_name}")
        .scalar()
        .await?
        .expect("akun sintetis memiliki id");

    app.get("/auth/logout.php")
        .with_cookies_from(&login)
        .await
        .assert_redirect_to("/login?unit=alta")
        .assert_cookie_expired("remember_login")
        .assert_guest();
    let token_count: i64 =
        laravel::db::query!("SELECT COUNT(*) AS total FROM remember_tokens WHERE user_id = {user_id}")
            .scalar()
            .await?
            .unwrap_or_default();
    assert_eq!(token_count, 0);
    Ok(())
}

#[laravel::test]
async fn incorrect_pin_does_not_create_an_authenticated_session(app: Application) -> laravel::Result<()> {
    create_auth_tables().await?;

    let pin = laravel::hash::make("1234").await?;
    let full_name = "Synthetic Tester";
    let role = "Staff";
    let position = "Interviewer";
    laravel::db::query!(
        "INSERT INTO user_rh (full_name, pin, role, position, is_verified, is_active) VALUES ({full_name}, {pin}, {role}, {position}, 1, 1)"
    )
    .update()
    .await?;

    for _ in 0..5 {
        app.post("/auth/login_process.php")
            .form(serde_json::json!({
                "full_name": "Synthetic Tester",
                "pin": "9999",
                "login_unit": "roxwood"
            }))
            .await
            .assert_redirect_contains("/login");
    }

    app.post("/auth/login_process.php")
        .form(serde_json::json!({
            "full_name": "Synthetic Tester",
            "pin": "9999",
            "login_unit": "roxwood"
        }))
        .await
        .assert_too_many_requests();

    Ok(())
}

#[laravel::test]
async fn invalid_non_numeric_pin_is_rejected(app: Application) {
    app.post("/auth/login_process.php")
        .form(serde_json::json!({
            "full_name": "Synthetic Tester",
            "pin": "12a4",
            "login_unit": "roxwood"
        }))
        .await
        .assert_redirect_contains("/login")
        .assert_session_has("error", "PIN harus berupa angka.");
}

#[laravel::test]
async fn four_digit_pin_preserves_and_accepts_a_leading_zero(app: Application) -> laravel::Result<()> {
    create_auth_tables().await?;
    let pin = laravel::hash::make("0420").await?;
    let full_name = "Synthetic Leading Zero Tester";
    let role = "Staff";
    let position = "trainee";
    laravel::db::query!(
        "INSERT INTO user_rh (full_name, pin, role, position, is_verified, is_active) VALUES ({full_name}, {pin}, {role}, {position}, 1, 1)"
    )
    .insert()
    .await?;

    app.post("/login/process")
        .form(serde_json::json!({
            "full_name": full_name,
            "pin": "0420",
            "login_unit": "roxwood"
        }))
        .await
        .assert_redirect_to("/dashboard")
        .assert_cookie_present("remember_login");
    Ok(())
}

#[laravel::test]
async fn login_accepts_legacy_numeric_pin_longer_than_four_digits(app: Application) -> laravel::Result<()> {
    create_auth_tables().await?;
    let pin = laravel::hash::make("123456").await?;
    let full_name = "Synthetic Six Digit PIN Tester";
    let role = "Staff";
    let position = "trainee";
    laravel::db::query!(
        "INSERT INTO user_rh (full_name, pin, role, position, is_verified, is_active) VALUES ({full_name}, {pin}, {role}, {position}, 1, 1)"
    )
    .insert()
    .await?;

    app.post("/login/process")
        .form(serde_json::json!({
            "full_name": full_name,
            "pin": "123456",
            "login_unit": "roxwood"
        }))
        .await
        .assert_redirect_to("/dashboard")
        .assert_cookie_present("remember_login");
    Ok(())
}

#[laravel::test]
async fn active_device_token_requires_confirmation_and_force_login_replaces_it(
    app: Application,
) -> laravel::Result<()> {
    create_auth_tables().await?;
    let pin = laravel::hash::make("2468").await?;
    let full_name = "Synthetic Device Tester";
    let role = "Staff";
    let position = "trainee";
    laravel::db::query!(
        "INSERT INTO user_rh (full_name, pin, role, position, is_verified, is_active) VALUES ({full_name}, {pin}, {role}, {position}, 1, 1)"
    )
    .insert()
    .await?;
    let user_id: i64 = laravel::db::query!("SELECT id FROM user_rh WHERE full_name = {full_name}")
        .scalar()
        .await?
        .expect("akun sintetis memiliki id");
    let old_hash = laravel::hash::make("synthetic-active-device-token").await?;
    laravel::db::query!(
        "INSERT INTO remember_tokens (user_id, token_hash, expired_at) VALUES ({user_id}, {old_hash}, DATE_ADD(NOW(), INTERVAL 30 DAY))"
    )
    .insert()
    .await?;

    let pending = app
        .post("/auth/login_process.php")
        .form(serde_json::json!({
            "full_name": full_name,
            "pin": "2468",
            "login_unit": "roxwood"
        }))
        .await;
    pending
        .assert_redirect_to("/login?confirm=1&unit=roxwood")
        .assert_session_has("pending_login_user_id", user_id)
        .assert_guest();

    app.get("/login?confirm=1&unit=roxwood")
        .with_cookies_from(&pending)
        .await
        .assert_ok();

    let forced = app
        .post("/auth/login_process.php")
        .with_cookies_from(&pending)
        .form(serde_json::json!({"force_login": "1", "login_unit": "roxwood"}))
        .await;
    forced
        .assert_redirect_to("/dashboard")
        .assert_cookie_present("remember_login");

    let active_count = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM remember_tokens WHERE user_id = {user_id} AND expired_at > NOW()"
    )
    .scalar::<i64>()
    .await?
    .unwrap_or_default();
    assert_eq!(active_count, 1);
    app.get("/dashboard/index.php")
        .with_cookies_from(&forced)
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn legacy_remember_cookie_restores_only_a_matching_active_token(app: Application) -> laravel::Result<()> {
    create_auth_tables().await?;
    let pin = laravel::hash::make("1357").await?;
    let full_name = "Synthetic Remember Tester";
    let role = "Staff";
    let position = "trainee";
    laravel::db::query!(
        "INSERT INTO user_rh (full_name, pin, role, position, is_verified, is_active) VALUES ({full_name}, {pin}, {role}, {position}, 1, 1)"
    )
    .insert()
    .await?;
    let user_id: i64 = laravel::db::query!("SELECT id FROM user_rh WHERE full_name = {full_name}")
        .scalar()
        .await?
        .expect("akun sintetis memiliki id");
    let token = "synthetic-remember-token";
    let token_hash = laravel::hash::make(token).await?;
    laravel::db::query!(
        "INSERT INTO remember_tokens (user_id, token_hash, expired_at) VALUES ({user_id}, {token_hash}, DATE_ADD(NOW(), INTERVAL 30 DAY))"
    )
    .insert()
    .await?;

    app.get("/dashboard/index.php")
        .cookie("remember_login", format!("{user_id}:{token}"))
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn login_redirects_to_only_a_safe_intended_event_url(app: Application) -> laravel::Result<()> {
    create_auth_tables().await?;
    let pin = laravel::hash::make("9753").await?;
    let full_name = "Synthetic Intended Tester";
    let role = "Staff";
    let position = "general practitioner";
    laravel::db::query!(
        "INSERT INTO user_rh (full_name, pin, role, position, is_verified, is_active) VALUES ({full_name}, {pin}, {role}, {position}, 1, 1)"
    )
    .insert()
    .await?;

    let guest_event = app.get("/dashboard/events.php?id=42").await;
    let intended = app
        .post("/auth/login_process.php")
        .with_cookies_from(&guest_event)
        .form(serde_json::json!({
            "full_name": full_name,
            "pin": "9753",
            "login_unit": "roxwood"
        }))
        .await;
    intended
        .assert_redirect_to("/dashboard/events.php?id=42")
        .assert_session_missing("auth_intended_url");

    Ok(())
}

#[laravel::test]
async fn dashboard_shows_cuti_information_only_during_an_active_period(app: Application) -> laravel::Result<()> {
    create_auth_tables().await?;
    let pin = laravel::hash::make("8642").await?;
    let full_name = "Synthetic Cuti Tester";
    let role = "Staff";
    let position = "trainee";
    let cuti_status = "active";
    laravel::db::query!(
        "INSERT INTO user_rh (full_name, pin, role, position, cuti_status, cuti_start_date, cuti_end_date, is_verified, is_active) VALUES ({full_name}, {pin}, {role}, {position}, {cuti_status}, DATE_SUB(CURRENT_DATE(), INTERVAL 1 DAY), DATE_ADD(CURRENT_DATE(), INTERVAL 1 DAY), 1, 1)"
    )
    .insert()
    .await?;

    let login = app
        .post("/auth/login_process.php")
        .form(serde_json::json!({
            "full_name": full_name,
            "pin": "8642",
            "login_unit": "roxwood"
        }))
        .await;
    app.get("/dashboard/index.php")
        .with_cookies_from(&login)
        .await
        .assert_ok();
    let dashboard = app
        .get("/api/ui/dashboard")
        .with_cookies_from(&login)
        .await
        .assert_ok()
        .json();
    assert_eq!(dashboard["user"]["position"], "trainee");
    assert_eq!(dashboard["user"]["division"], "Medis");
    assert_eq!(dashboard["user"]["canViewAllUnits"], false);
    assert_eq!(
        dashboard["cutiInfo"],
        serde_json::json!({
            "onCuti": true,
            "message": "Anda sedang dalam masa cuti. Sistem tetap dapat diakses."
        }),
    );

    Ok(())
}

#[laravel::test]
async fn specialist_without_a_valid_degree_is_sent_to_account_settings(app: Application) -> laravel::Result<()> {
    create_auth_tables().await?;
    laravel::db::query!("ALTER TABLE user_rh ADD specialist_degrees VARCHAR(255) NULL")
        .update()
        .await?;
    let pin = laravel::hash::make("6420").await?;
    let full_name = "Synthetic Specialist Tester";
    let role = "Staff";
    let position = "specialist";
    laravel::db::query!(
        "INSERT INTO user_rh (full_name, pin, role, position, is_verified, is_active) VALUES ({full_name}, {pin}, {role}, {position}, 1, 1)"
    )
    .insert()
    .await?;
    let login = app
        .post("/auth/login_process.php")
        .form(serde_json::json!({
            "full_name": full_name,
            "pin": "6420",
            "login_unit": "roxwood"
        }))
        .await;
    let protected = app.get("/dashboard/index.php").with_cookies_from(&login).await;
    protected
        .assert_redirect_to("/dashboard/setting_akun.php")
        .assert_session_has(
            "error",
            "Dokter spesialis wajib mengisi gelar spesialis di Setting Akun sebelum membuka halaman dashboard.",
        );

    Ok(())
}

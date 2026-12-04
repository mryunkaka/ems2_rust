use laravel::testing::prelude::*;

#[laravel::test]
async fn synthetic_user_can_log_in_and_open_the_protected_dashboard(app: Application) -> laravel::Result<()> {
    laravel::db::query!(
        "CREATE TABLE user_rh (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, full_name VARCHAR(100) NOT NULL UNIQUE, pin VARCHAR(255) NOT NULL, role VARCHAR(50) NOT NULL, division VARCHAR(150) NULL, unit_code VARCHAR(20) NULL, can_view_all_units TINYINT(1) NULL, position VARCHAR(100) NULL, is_verified TINYINT(1) NOT NULL DEFAULT 0, is_active TINYINT(1) NOT NULL DEFAULT 1)"
    )
    .update()
    .await?;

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
    login.assert_redirect_to("/dashboard/index.php");

    app.get("/dashboard/index.php")
        .with_cookies_from(&login)
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn incorrect_pin_does_not_create_an_authenticated_session(app: Application) -> laravel::Result<()> {
    laravel::db::query!(
        "CREATE TABLE user_rh (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, full_name VARCHAR(100) NOT NULL UNIQUE, pin VARCHAR(255) NOT NULL, role VARCHAR(50) NOT NULL, division VARCHAR(150) NULL, unit_code VARCHAR(20) NULL, can_view_all_units TINYINT(1) NULL, position VARCHAR(100) NULL, is_verified TINYINT(1) NOT NULL DEFAULT 0, is_active TINYINT(1) NOT NULL DEFAULT 1)"
    )
    .update()
    .await?;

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
            .assert_redirect_contains("/auth/login.php");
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

use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;

fn user(division: &str) -> app::models::User {
    app::models::User {
        id: 42,
        full_name: "Synthetic Settings Tester".to_owned(),
        pin: PasswordHash::from("synthetic-hash"),
        role: "Staff".to_owned(),
        division: Some(division.to_owned()),
        unit_code: Some("roxwood".to_owned()),
        can_view_all_units: Some(false),
        position: Some("trainee".to_owned()),
        is_verified: true,
        is_active: true,
        remember_token: None,
    }
}

async fn create_settings_table() -> laravel::Result<()> {
    laravel::db::query!(
        "CREATE TABLE farmasi_online_settings (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, max_online_medics INT NULL DEFAULT 0, max_duty_minutes INT NULL DEFAULT 0, cooldown_minutes INT NULL DEFAULT 0, updated_at DATETIME NULL)"
    )
    .update()
    .await?;
    Ok(())
}

#[laravel::test]
async fn settings_returns_configuration_and_matches_legacy_division_edit_access(
    app: Application,
) -> laravel::Result<()> {
    create_settings_table().await?;
    laravel::db::query!(
        "INSERT INTO farmasi_online_settings (max_online_medics, max_duty_minutes, cooldown_minutes, updated_at) VALUES (7, 125, 15, '2026-12-04 09:30:00')"
    )
    .insert()
    .await?;

    let response = app
        .get("/actions/get_farmasi_settings.php")
        .acting_as(&user("General Affair"))
        .await
        .assert_ok()
        .json();
    assert_eq!(response["success"], true);
    assert_eq!(response["settings"]["max_online_medics"], 7);
    assert_eq!(response["settings"]["max_duty_minutes"], 125);
    assert_eq!(response["settings"]["cooldown_minutes"], 15);
    assert_eq!(response["settings"]["max_duty_duration"], "02:05:00");
    assert_eq!(response["settings"]["updated_at"], "2026-12-04 09:30:00");
    assert_eq!(response["can_edit"], true);

    for division in ["Executive", "Comite Disiplin", "Disciplinary-Committee"] {
        let response = app
            .get("/actions/get_farmasi_settings.php")
            .acting_as(&user(division))
            .await
            .assert_ok()
            .json();
        assert_eq!(response["can_edit"], true, "{division}");
    }
    let response = app
        .get("/actions/get_farmasi_settings.php")
        .acting_as(&user("Medis"))
        .await
        .assert_ok()
        .json();
    assert_eq!(response["can_edit"], false);

    Ok(())
}

#[laravel::test]
async fn settings_uses_zero_defaults_when_no_configuration_row_exists(app: Application) -> laravel::Result<()> {
    create_settings_table().await?;
    let response = app
        .get("/actions/get_farmasi_settings.php")
        .acting_as(&user("Medis"))
        .await
        .assert_ok()
        .json();
    assert_eq!(response["settings"]["max_online_medics"], 0);
    assert_eq!(response["settings"]["max_duty_duration"], "");
    assert_eq!(response["settings"]["updated_at"], serde_json::Value::Null);
    assert_eq!(response["can_edit"], false);
    Ok(())
}

#[laravel::test]
async fn settings_requires_an_authenticated_session(app: Application) {
    app.get("/actions/get_farmasi_settings.php")
        .await
        .assert_redirect_contains("/auth/login.php");
}

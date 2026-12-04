use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;

fn user() -> app::models::User {
    app::models::User {
        id: 42,
        full_name: "Synthetic Cooldown Tester".to_owned(),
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

#[laravel::test]
async fn cooldown_endpoint_returns_private_inactive_status_without_sales(app: Application) -> laravel::Result<()> {
    laravel::db::query!(
        "CREATE TABLE sales (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, medic_user_id INT NULL, medic_name VARCHAR(255) NOT NULL, created_at DATETIME NULL)"
    )
    .update()
    .await?;

    let response = app.get("/actions/get_global_cooldown.php").acting_as(&user()).await;
    response.assert_ok();
    assert_eq!(
        response.header("cache-control"),
        Some("no-store, no-cache, must-revalidate")
    );
    assert_eq!(response.json()["active"], false);
    Ok(())
}

#[laravel::test]
async fn cooldown_endpoint_requires_authentication(app: Application) {
    app.get("/actions/get_global_cooldown.php")
        .await
        .assert_redirect_contains("/auth/login.php");
}

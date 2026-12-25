use app::models::UserRh;
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn sign_out_ends_the_session_and_revokes_the_device(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Sign Out QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let login = app
        .post("/login")
        .json(json!({"full_name": "Sign Out QA", "pin": "1234"}))
        .await;
    let logout = app.post("/logout").with_cookies_from(&login).await;
    logout.assert_redirect_to("/login");
    app.get("/dashboard")
        .with_cookies_from(&logout)
        .await
        .assert_redirect_to("/login");
    let device = laravel::db::query!(
        "SELECT expires_at <= CURRENT_TIMESTAMP AS expired FROM login_devices WHERE user_id={user.id}"
    )
    .select_one()
    .await?;
    assert!(device.is_none() || device.unwrap().try_get::<bool>("expired")?);
    Ok(())
}

#[laravel::test]
async fn sign_out_confirmation_requires_login(app: Application) -> laravel::Result<()> {
    app.get("/auth/logout.php").await.assert_redirect_to("/login");
    Ok(())
}

#[laravel::test]
async fn account_logout_form_returns_to_login(app: Application) -> laravel::Result<()> {
    create!(UserRh {
        full_name: "Logout Form QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let login = app
        .post("/login")
        .json(json!({"full_name": "Logout Form QA", "pin": "1234"}))
        .await;
    app.get("/auth/logout.php").with_cookies_from(&login).await.assert_ok();
    let logout = app.post("/auth/logout.php").with_cookies_from(&login).await;
    logout.assert_redirect_to("/login");
    app.get("/dashboard/leave-requests")
        .with_cookies_from(&logout)
        .await
        .assert_redirect_to("/login");
    Ok(())
}

#[laravel::test]
async fn account_logout_json_ends_the_session_without_redirecting(app: Application) -> laravel::Result<()> {
    create!(UserRh {
        full_name: "Account Menu Logout QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let login = app
        .post("/login")
        .json(json!({"full_name": "Account Menu Logout QA", "pin": "1234"}))
        .await;
    let logout = app
        .post("/auth/logout.php")
        .header("Accept", "application/json")
        .json(json!({"_token": "test"}))
        .with_cookies_from(&login)
        .await;
    logout.assert_ok().assert_json_path("redirect", "/login");
    app.get("/auth/check_session.php")
        .with_cookies_from(&logout)
        .await
        .assert_json_path("valid", false);
    Ok(())
}

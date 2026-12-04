use laravel::hash::{self, PasswordHash};
use laravel::testing::prelude::*;

async fn create_pin_user() -> laravel::Result<app::models::User> {
    laravel::db::query!(
        "CREATE TABLE user_rh (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, full_name VARCHAR(100) NOT NULL, pin VARCHAR(255) NOT NULL, role VARCHAR(50) NOT NULL, division VARCHAR(150) NULL, unit_code VARCHAR(20) NULL, can_view_all_units TINYINT(1) NULL, position VARCHAR(100) NULL, is_verified TINYINT(1) NOT NULL DEFAULT 1, is_active TINYINT(1) NOT NULL DEFAULT 1)"
    )
    .update()
    .await?;
    let full_name = "Synthetic PIN Change Tester";
    let role = "Staff";
    let division = "Medis";
    let unit_code = "roxwood";
    let position = "trainee";
    let pin_hash = hash::make("0420").await?;
    laravel::db::query!(
        "INSERT INTO user_rh (full_name, pin, role, division, unit_code, position, is_verified, is_active) VALUES ({full_name}, {pin_hash}, {role}, {division}, {unit_code}, {position}, 1, 1)"
    )
    .insert()
    .await?;
    let id = laravel::db::query!("SELECT id FROM user_rh WHERE full_name = {full_name}")
        .scalar::<i64>()
        .await?
        .expect("akun sintetis memiliki id");

    Ok(app::models::User {
        id,
        full_name: full_name.to_owned(),
        pin: pin_hash,
        role: role.to_owned(),
        division: Some(division.to_owned()),
        unit_code: Some(unit_code.to_owned()),
        can_view_all_units: Some(false),
        position: Some(position.to_owned()),
        is_verified: true,
        is_active: true,
        remember_token: None,
    })
}

#[laravel::test]
async fn account_pin_change_verifies_old_pin_and_saves_new_bcrypt_hash(app: Application) -> laravel::Result<()> {
    let user = create_pin_user().await?;
    app.post("/account/pin")
        .acting_as(&user)
        .form(serde_json::json!({
            "current_pin": "0420",
            "new_pin": "0007",
            "confirm_pin": "0007"
        }))
        .await
        .assert_redirect_to("/account/documents")
        .assert_session_has("success", "PIN akun berhasil diperbarui.");

    let stored_hash = laravel::db::query!("SELECT pin FROM user_rh WHERE id = {user.id}")
        .scalar::<String>()
        .await?
        .expect("hash PIN tetap ada");
    let stored_hash = PasswordHash::from(stored_hash);
    assert!(hash::check("0007", &stored_hash).await);
    assert!(!hash::check("0420", &stored_hash).await);
    Ok(())
}

#[laravel::test]
async fn account_pin_change_rejects_wrong_old_pin_without_writing(app: Application) -> laravel::Result<()> {
    let user = create_pin_user().await?;
    app.post("/account/pin")
        .acting_as(&user)
        .form(serde_json::json!({
            "current_pin": "9999",
            "new_pin": "1234",
            "confirm_pin": "1234"
        }))
        .await
        .assert_redirect_to("/account/documents")
        .assert_session_has("error", "PIN lama salah.");

    let stored_hash = laravel::db::query!("SELECT pin FROM user_rh WHERE id = {user.id}")
        .scalar::<String>()
        .await?
        .expect("hash PIN tetap ada");
    assert!(hash::check("0420", &PasswordHash::from(stored_hash)).await);
    Ok(())
}

#[laravel::test]
async fn account_pin_change_requires_authentication(app: Application) {
    app.post("/account/pin")
        .form(serde_json::json!({
            "current_pin": "0420",
            "new_pin": "0007",
            "confirm_pin": "0007"
        }))
        .await
        .assert_redirect_contains("/login");
}

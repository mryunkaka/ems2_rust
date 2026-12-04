use laravel::hash::PasswordHash;
use laravel::http::client::Attachment;
use laravel::storage;
use laravel::testing::prelude::*;

async fn create_profile_user() -> laravel::Result<app::models::User> {
    laravel::db::query!(
        "CREATE TABLE user_rh (id INT NOT NULL AUTO_INCREMENT PRIMARY KEY, full_name VARCHAR(100) NOT NULL UNIQUE, citizen_id VARCHAR(30) NULL, tanggal_lahir_ic DATE NULL, no_hp_ic VARCHAR(20) NULL, jenis_kelamin ENUM('Laki-laki','Perempuan') NULL, pin VARCHAR(255) NOT NULL, role VARCHAR(50) NOT NULL, division VARCHAR(150) NULL, unit_code VARCHAR(20) NULL, can_view_all_units TINYINT(1) NULL, batch INT NULL, kode_nomor_induk_rs VARCHAR(30) NULL, position VARCHAR(100) NULL, specialist_degrees VARCHAR(255) NULL, tanggal_masuk DATE NULL, file_ktp VARCHAR(255) NULL, file_skb VARCHAR(255) NULL, file_kta VARCHAR(255) NULL, file_kontrak_kerja VARCHAR(255) NULL, is_verified TINYINT(1) NOT NULL DEFAULT 1, is_active TINYINT(1) NOT NULL DEFAULT 1)"
    )
    .update()
    .await?;
    let full_name = "Synthetic Tester";
    let role = "Staff";
    let division = "Medis";
    let unit = "roxwood";
    let position = "trainee";
    let hash = PasswordHash::from("synthetic-existing-hash");
    laravel::db::query!(
        "INSERT INTO user_rh (full_name, pin, role, division, unit_code, position, batch, file_ktp, file_skb, file_kta, is_verified, is_active) VALUES ({full_name}, {hash}, {role}, {division}, {unit}, {position}, 0, 'storage/user_docs/test/ktp.png', 'storage/user_docs/test/skb.png', 'storage/user_docs/test/kta.png', 1, 1)"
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
        pin: hash,
        role: role.to_owned(),
        division: Some(division.to_owned()),
        unit_code: Some(unit.to_owned()),
        can_view_all_units: Some(false),
        position: Some(position.to_owned()),
        is_verified: true,
        is_active: true,
        remember_token: None,
    })
}

fn valid_update_payload() -> serde_json::Value {
    serde_json::json!({
        "full_name": "  New   Synthetic Person ",
        "citizen_id": "ab c123456",
        "no_hp_ic": "0800123456",
        "jenis_kelamin": "Perempuan",
        "tanggal_masuk": "2024-02-29",
        "tanggal_lahir_ic": "1990-03-04",
        "batch": 7
    })
}

#[laravel::test]
async fn account_profile_read_and_update_are_scoped_to_the_authenticated_user(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let user = create_profile_user().await?;
    let profile = app
        .get("/api/ui/account-profile")
        .acting_as(&user)
        .await
        .assert_ok()
        .json();
    assert_eq!(profile["full_name"], "Synthetic Tester");
    assert_eq!(profile["batch"], 0);
    assert!(profile.get("file_ktp").is_none(), "private file paths are not exposed");

    app.post("/account/profile")
        .acting_as(&user)
        .attach("file_ktp", Attachment::fake_image("identity.png", 64, 64))
        .form(valid_update_payload())
        .await
        .assert_redirect_to("/account/documents")
        .assert_session_has("success", "Profil akun berhasil diperbarui.");

    let row = laravel::db::query!(
        "SELECT full_name, citizen_id, no_hp_ic, jenis_kelamin, DATE_FORMAT(tanggal_masuk, '%Y-%m-%d') AS tanggal_masuk, DATE_FORMAT(tanggal_lahir_ic, '%Y-%m-%d') AS tanggal_lahir_ic, batch, kode_nomor_induk_rs, file_ktp FROM user_rh WHERE id = {user.id}"
    )
    .select_one_as::<SavedProfile>()
    .await?
    .expect("profil tersimpan");
    assert_eq!(row.full_name, "New Synthetic Person");
    assert_eq!(row.citizen_id.as_deref(), Some("ABC123456"));
    assert_eq!(row.no_hp_ic.as_deref(), Some("0800123456"));
    assert_eq!(row.jenis_kelamin.as_deref(), Some("Perempuan"));
    assert_eq!(row.tanggal_masuk.as_deref(), Some("2024-02-29"));
    assert_eq!(row.tanggal_lahir_ic.as_deref(), Some("1990-03-04"));
    assert_eq!(row.batch, Some(7));
    assert_eq!(row.kode_nomor_induk_rs.as_deref(), Some("RHG-0114051605"));
    let path = row.file_ktp.as_deref().expect("KTP baru tersimpan");
    assert!(path.starts_with("storage/user_docs/user_1/file_ktp_"));
    disk.assert_exists(path.trim_start_matches("storage/")).await;
    Ok(())
}

#[derive(laravel::db::FromRow)]
struct SavedProfile {
    full_name: String,
    citizen_id: Option<String>,
    no_hp_ic: Option<String>,
    jenis_kelamin: Option<String>,
    tanggal_masuk: Option<String>,
    tanggal_lahir_ic: Option<String>,
    batch: Option<i32>,
    kode_nomor_induk_rs: Option<String>,
    file_ktp: Option<String>,
}

#[laravel::test]
async fn account_profile_rejects_invalid_citizen_id_without_writing(app: Application) -> laravel::Result<()> {
    let user = create_profile_user().await?;
    let mut payload = valid_update_payload();
    payload["citizen_id"] = serde_json::json!("12345678");
    app.post("/account/profile")
        .acting_as(&user)
        .form(payload)
        .await
        .assert_redirect_to("/account/documents")
        .assert_session_has("error", "Citizen ID harus mengandung minimal 1 huruf.");

    let name: String = laravel::db::query!("SELECT full_name FROM user_rh WHERE id = {user.id}")
        .scalar()
        .await?
        .expect("profil tetap ada");
    assert_eq!(name, "Synthetic Tester");
    Ok(())
}

#[laravel::test]
async fn account_profile_requires_authentication(app: Application) {
    app.get("/api/ui/account-profile")
        .await
        .assert_redirect_contains("/login");
}

#[laravel::test]
async fn account_profile_requires_legacy_identity_documents_before_editing(app: Application) -> laravel::Result<()> {
    let user = create_profile_user().await?;
    laravel::db::query!("UPDATE user_rh SET file_kta = NULL WHERE id = {user.id}")
        .update()
        .await?;

    app.post("/account/profile")
        .acting_as(&user)
        .form(valid_update_payload())
        .await
        .assert_redirect_to("/account/documents")
        .assert_session_has("error", "Upload KTA wajib diunggah.");

    let name: String = laravel::db::query!("SELECT full_name FROM user_rh WHERE id = {user.id}")
        .scalar()
        .await?
        .expect("profil tetap ada");
    assert_eq!(name, "Synthetic Tester");
    Ok(())
}

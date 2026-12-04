use laravel::http::client::Attachment;
use laravel::storage;
use laravel::testing::prelude::*;

#[derive(laravel::db::FromRow)]
struct RegisteredAccount {
    full_name: String,
    pin: String,
    position: String,
    division: String,
    role: String,
    batch: i32,
    citizen_id: String,
    phone: String,
    gender: String,
    unit_code: String,
    staff_code: Option<String>,
    file_ktp: Option<String>,
    file_skb: Option<String>,
    is_verified: bool,
    is_active: bool,
}

#[laravel::test]
async fn registration_creates_pending_accounts_and_requires_roxwood_identity_docs(
    app: Application,
) -> laravel::Result<()> {
    app.get("/auth/register.php?unit=roxwood").await.assert_ok();
    let disk = storage::fake("local")?;
    laravel::db::query!(
        "CREATE TABLE user_rh (
            id INT NOT NULL AUTO_INCREMENT PRIMARY KEY,
            full_name VARCHAR(100) NOT NULL UNIQUE,
            citizen_id VARCHAR(30) NULL,
            no_hp_ic VARCHAR(20) NULL,
            jenis_kelamin ENUM('Laki-laki','Perempuan') NULL,
            pin VARCHAR(255) NOT NULL,
            role VARCHAR(50) NOT NULL DEFAULT 'Staff',
            division VARCHAR(150) NULL,
            unit_code VARCHAR(20) NULL,
            batch INT NULL,
            kode_nomor_induk_rs VARCHAR(30) NULL,
            position VARCHAR(100) NULL,
            file_ktp VARCHAR(255) NULL,
            file_skb VARCHAR(255) NULL,
            file_sim VARCHAR(255) NULL,
            file_kta VARCHAR(255) NULL,
            sertifikat_heli VARCHAR(255) NULL,
            sertifikat_operasi VARCHAR(255) NULL,
            dokumen_lainnya TEXT NULL,
            is_verified TINYINT(1) NOT NULL DEFAULT 0,
            is_active TINYINT(1) NOT NULL DEFAULT 0
        )"
    )
    .update()
    .await?;

    app.post("/auth/register_process.php")
        .form([
            ("full_name", "Synthetic Roxwood Tester"),
            ("pin", "1234"),
            ("citizen_id", "SYNTH-REG-001"),
            ("no_hp_ic", "5550001"),
            ("jenis_kelamin", "Perempuan"),
            ("batch", "3"),
            ("unit_code", "roxwood"),
        ])
        .await
        .assert_redirect_contains("/auth/login.php")
        .assert_session_has("error", "KTP dan SKB wajib diunggah untuk Roxwood.");

    let before = laravel::db::query!("SELECT COUNT(*) AS total FROM user_rh")
        .scalar::<i64>()
        .await?
        .unwrap_or_default();
    assert_eq!(before, 0);

    let response = app
        .post("/auth/register_process.php")
        .attach("file_ktp", Attachment::fake_image("identity.png", 64, 64))
        .attach("file_skb", Attachment::fake_image("approval.png", 64, 64))
        .form([
            ("full_name", "Synthetic Roxwood Tester"),
            ("pin", "1234"),
            ("citizen_id", "SYNTH-REG-001"),
            ("no_hp_ic", "5550001"),
            ("jenis_kelamin", "Perempuan"),
            ("batch", "3"),
            ("unit_code", "roxwood"),
        ])
        .await;
    response
        .assert_redirect_to("/auth/login.php?unit=roxwood")
        .assert_session_has(
            "success",
            "Registrasi berhasil. Akun menunggu verifikasi dan aktivasi manager sebelum bisa login.",
        );

    let account = laravel::db::query!(
        "SELECT full_name, pin, position, division, role, batch, citizen_id, no_hp_ic AS phone, jenis_kelamin AS gender, unit_code, kode_nomor_induk_rs AS staff_code, file_ktp, file_skb, is_verified, is_active FROM user_rh WHERE citizen_id = 'SYNTH-REG-001'"
    )
    .select_one_as::<RegisteredAccount>()
    .await?
    .expect("akun sintetis dibuat");
    assert_eq!(account.full_name, "Synthetic Roxwood Tester");
    assert_ne!(account.pin, "1234");
    assert_eq!(account.position, "trainee");
    assert_eq!(account.division, "Medis");
    assert_eq!(account.role, "Staff");
    assert_eq!(account.batch, 3);
    assert_eq!(account.citizen_id, "SYNTH-REG-001");
    assert_eq!(account.phone, "5550001");
    assert_eq!(account.gender, "Perempuan");
    assert_eq!(account.unit_code, "roxwood");
    assert_eq!(account.staff_code.as_deref(), Some("RHC-0119252005"));
    assert!(
        account
            .file_ktp
            .as_deref()
            .is_some_and(|path| path.ends_with("file_ktp.png"))
    );
    assert!(
        account
            .file_skb
            .as_deref()
            .is_some_and(|path| path.ends_with("file_skb.png"))
    );
    assert!(!account.is_verified);
    assert!(!account.is_active);
    disk.assert_exists("user_docs/user_1-rhc-0119252005/file_ktp.png").await;

    app.post("/auth/register_process.php")
        .attach("file_ktp", Attachment::fake_image("identity.png", 64, 64))
        .attach("file_skb", Attachment::fake_image("approval.png", 64, 64))
        .form([
            ("full_name", "Synthetic Duplicate Tester"),
            ("pin", "1234"),
            ("citizen_id", "SYNTH-REG-001"),
            ("no_hp_ic", "5550099"),
            ("jenis_kelamin", "Laki-laki"),
            ("batch", "3"),
            ("unit_code", "roxwood"),
        ])
        .await
        .assert_redirect_to("/auth/login.php?unit=roxwood")
        .assert_session_has("error", "Citizen ID sudah terdaftar.");

    app.post("/auth/register_process.php")
        .form([
            ("full_name", "Synthetic Alta Tester"),
            ("pin", "9876"),
            ("citizen_id", "SYNTH-REG-002"),
            ("no_hp_ic", "5550002"),
            ("jenis_kelamin", "Laki-laki"),
            ("batch", "4"),
            ("unit_code", "alta"),
        ])
        .await
        .assert_redirect_to("/auth/login.php?unit=alta");
    let alta_count = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM user_rh WHERE citizen_id = 'SYNTH-REG-002' AND is_active = 0 AND is_verified = 0"
    )
    .scalar::<i64>()
    .await?
    .unwrap_or_default();
    assert_eq!(alta_count, 1);

    laravel::db::query!("ALTER TABLE user_rh DROP COLUMN kode_nomor_induk_rs")
        .update()
        .await?;
    app.post("/auth/register_process.php")
        .attach("file_sim", Attachment::fake_image("license.png", 64, 64))
        .form([
            ("full_name", "Cleanup Tester"),
            ("pin", "2468"),
            ("citizen_id", "SYNTH-REG-003"),
            ("no_hp_ic", "5550003"),
            ("jenis_kelamin", "Laki-laki"),
            ("batch", "2"),
            ("unit_code", "alta"),
        ])
        .await
        .assert_server_error();
    let failed_account_count =
        laravel::db::query!("SELECT COUNT(*) AS total FROM user_rh WHERE citizen_id = 'SYNTH-REG-003'")
            .scalar::<i64>()
            .await?
            .unwrap_or_default();
    assert_eq!(failed_account_count, 0);
    disk.assert_missing("user_docs/user_3-rhb-0303122005/file_sim.png")
        .await;

    Ok(())
}

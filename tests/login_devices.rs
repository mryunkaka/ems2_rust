use app::models::UserRh;
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;

#[laravel::test]
async fn legacy_login_rejections_are_visible_on_the_login_page(app: Application) -> laravel::Result<()> {
    create!(UserRh {
        full_name: "Legacy Pending QA",
        password: "1234",
        is_active: 0,
        is_verified: 0,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let invalid = app
        .post("/auth/login_process.php")
        .form([("full_name", "Legacy Pending QA"), ("pin", "9999")])
        .await;
    invalid.assert_redirect_to("/login");
    app.get("/login")
        .with_cookies_from(&invalid)
        .await
        .assert_inertia()
        .equals("auth_error", "Nama atau PIN tidak cocok.");
    let pending = app
        .post("/auth/login_process.php")
        .form([("full_name", "Legacy Pending QA"), ("pin", "1234")])
        .await;
    pending.assert_redirect_to("/login");
    app.get("/login")
        .with_cookies_from(&pending)
        .await
        .assert_inertia()
        .equals("auth_error", "Pendaftaran belum diverifikasi administrator.");
    Ok(())
}

#[laravel::test]
async fn legacy_login_preserves_the_selected_hospital(app: Application) -> laravel::Result<()> {
    app.get("/auth/login.php?unit=alta")
        .await
        .assert_redirect_to("/login?unit=alta");
    app.get("/auth/login.php?unit=unknown")
        .await
        .assert_redirect_to("/login");
    app.get("/login?unit=alta")
        .await
        .assert_ok()
        .assert_inertia()
        .component("Login");
    Ok(())
}

#[laravel::test]
async fn async_logout_returns_a_destination_and_invalidates_the_session(app: Application) -> laravel::Result<()> {
    create!(UserRh {
        full_name: "Async Logout QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let login = app
        .post("/auth/login_process.php")
        .json(json!({"full_name":"Async Logout QA","pin":"1234"}))
        .await;
    let logout = app
        .post("/logout")
        .header("Accept", "application/json")
        .with_cookies_from(&login)
        .await;
    logout.assert_ok().assert_json_path("redirect", "/login");
    app.get("/auth/check_session.php")
        .with_cookies_from(&logout)
        .await
        .assert_json_path("valid", false);
    Ok(())
}

#[laravel::test]
async fn registration_preserves_unnamed_supporting_documents(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    app.post("/register")
        .attach("file_ktp", Attachment::fake_image("ktp.png", 32, 32))
        .attach("file_skb", Attachment::fake_image("skb.png", 32, 32))
        .attach("other_doc_files[]", Attachment::fake_image("support.png", 32, 32))
        .form([
            ("full_name", "Document Registration QA"),
            ("pin", "1234"),
            ("batch", "3"),
            ("unit_code", "alta"),
            ("citizen_id", "QADOC123"),
            ("no_hp_ic", "12345678"),
            ("jenis_kelamin", "Laki-laki"),
        ])
        .await
        .assert_redirect_to("/login?unit=alta");
    let row = laravel::db::query!(
        "SELECT dokumen_lainnya,kode_nomor_induk_rs,position,division FROM user_rh WHERE citizen_id='QADOC123'"
    )
    .select_one()
    .await?
    .unwrap();
    let raw: String = row.try_get("dokumen_lainnya")?;
    let documents: serde_json::Value = serde_json::from_str(&raw)?;
    assert_eq!(documents[0]["name"], "File Lainnya");
    assert_eq!(documents[0]["id"].as_str().unwrap().len(), 16);
    assert!(row.try_get::<String>("kode_nomor_induk_rs")?.starts_with("RHC-"));
    assert_eq!(row.try_get::<String>("position")?, "trainee");
    assert_eq!(row.try_get::<String>("division")?, "Medis");
    disk.assert_exists(documents[0]["path"].as_str().unwrap()).await;
    Ok(())
}

#[laravel::test]
async fn legacy_registration_preserves_academy_document_names_and_files(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    app.post("/auth/register_process.php")
        .attach("file_ktp", Attachment::fake_image("ktp.png", 32, 32))
        .attach("file_skb", Attachment::fake_image("skb.png", 32, 32))
        .attach("academy_doc_file[0]", Attachment::fake_image("certificate.png", 32, 32))
        .attach("academy_doc_file[1]", Attachment::fake_image("extra.png", 32, 32))
        .form([
            ("full_name", "Legacy Document Registration QA"),
            ("pin", "1234"),
            ("batch", "3"),
            ("unit_code", "alta"),
            ("citizen_id", "QALEGACYDOC"),
            ("no_hp_ic", "12345678"),
            ("jenis_kelamin", "Laki-laki"),
            ("academy_doc_name[0]", "Training certificate"),
            ("academy_doc_name[1]", ""),
        ])
        .await
        .assert_redirect_to("/login?unit=alta");
    let row = laravel::db::query!("SELECT dokumen_lainnya FROM user_rh WHERE citizen_id='QALEGACYDOC'")
        .select_one()
        .await?
        .unwrap();
    let raw: String = row.try_get("dokumen_lainnya")?;
    let documents: serde_json::Value = serde_json::from_str(&raw)?;
    assert_eq!(documents[0]["name"], "Training certificate");
    assert_eq!(documents[1]["name"], "File Lainnya");
    disk.assert_exists(documents[0]["path"].as_str().unwrap()).await;
    Ok(())
}

#[laravel::test]
async fn legacy_auth_routes_preserve_login_and_require_confirmation_before_logout(
    app: Application,
) -> laravel::Result<()> {
    create!(UserRh {
        full_name: "Legacy Auth QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/auth/login.php").await.assert_redirect_to("/login");
    app.get("/auth/logout.php").await.assert_redirect_to("/login");
    let login = app
        .post("/auth/login_process.php")
        .json(json!({"full_name":"Legacy Auth QA","pin":"1234"}))
        .await;
    login.assert_redirect_to("/dashboard/account-settings");
    app.get("/auth/logout.php")
        .with_cookies_from(&login)
        .await
        .assert_ok()
        .assert_see("action=\"/auth/logout.php\"")
        .assert_see("name=\"_token\"");
    app.get("/auth/check_session.php")
        .with_cookies_from(&login)
        .await
        .assert_json_path("valid", true);
    let logout = app.post("/auth/logout.php").with_cookies_from(&login).await;
    logout.assert_redirect_to("/login");
    app.get("/auth/check_session.php")
        .with_cookies_from(&logout)
        .await
        .assert_json_path("valid", false);
    Ok(())
}

#[laravel::test]
async fn registration_creates_pending_medical_identity_and_requires_manager_approval(
    app: Application,
) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let director = create!(UserRh {
        full_name: "Registration QA Director",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    laravel::db::query!(
        "UPDATE user_rh SET division='Human Resource',tanggal_lahir_ic='1990-01-01',file_kontrak_kerja='qa/contract.png' WHERE id={director.id}"
    )
    .statement()
    .await?;
    let fields = [
        ("full_name", "dr. Registration QA, S. Ked"),
        ("pin", "5678"),
        ("batch", "3"),
        ("unit_code", "roxwood"),
        ("citizen_id", "qareg123"),
        ("no_hp_ic", "12345678"),
        ("jenis_kelamin", "Laki-laki"),
    ];
    app.post("/register")
        .header("Accept", "application/json")
        .form(fields)
        .await
        .assert_status(422);
    app.post("/register")
        .attach("file_ktp", Attachment::fake_image("ktp.png", 32, 32))
        .attach("file_skb", Attachment::fake_image("skb.png", 32, 32))
        .form(fields)
        .await
        .assert_redirect_to("/login");
    let row = laravel::db::query!("SELECT id,kode_nomor_induk_rs FROM user_rh WHERE citizen_id='QAREG123'")
        .select_one()
        .await?
        .unwrap();
    let id: i32 = row.try_get("id")?;
    let code: String = row.try_get("kode_nomor_induk_rs")?;
    assert!(code.starts_with(&format!("RHC-{id:02}")));
    app.assert_database_has(
        "user_rh",
        json!({
            "id":id,"full_name":"Registration QA","position":"trainee","division":"Medis",
            "is_active":0,"is_verified":0,"role":"Staff"
        }),
    )
    .await;
    app.post("/login")
        .json(json!({"full_name":"Registration QA","pin":"5678"}))
        .await
        .assert_status(422);
    app.post(&format!("/dashboard/user-validations/{id}"))
        .acting_as(&director)
        .json(json!({"action":"approve"}))
        .await
        .assert_redirect();
    app.post("/login")
        .json(json!({"full_name":"Registration QA","pin":"5678"}))
        .await
        .assert_redirect_to("/dashboard/account-settings");
    Ok(())
}

#[laravel::test]
async fn alta_registration_allows_optional_documents_and_rejects_duplicate_citizen(
    app: Application,
) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let fields = [
        ("full_name", "Alta Registration QA"),
        ("pin", "5678"),
        ("batch", "2"),
        ("unit_code", "alta"),
        ("citizen_id", "QAALTA123"),
        ("no_hp_ic", "12345678"),
        ("jenis_kelamin", "Perempuan"),
    ];
    app.post("/auth/register_process.php")
        .header("Accept", "application/json")
        .form(fields)
        .await
        .assert_status(422);
    app.post("/auth/register_process.php")
        .attach("file_ktp", Attachment::fake_image("ktp.png", 32, 32))
        .attach("file_skb", Attachment::fake_image("skb.png", 32, 32))
        .form(fields)
        .await
        .assert_redirect_to("/login?unit=alta");
    app.assert_database_has(
        "user_rh",
        json!({"full_name":"Alta Registration QA","unit_code":"alta",
        "is_active":0,"is_verified":0,"file_sim":null}),
    )
    .await;
    let mut duplicate = fields;
    duplicate[0].1 = "Other Registration QA";
    app.post("/register")
        .header("Accept", "application/json")
        .attach("file_ktp", Attachment::fake_image("ktp.png", 32, 32))
        .attach("file_skb", Attachment::fake_image("skb.png", 32, 32))
        .form(duplicate)
        .await
        .assert_status(422);
    Ok(())
}

#[laravel::test]
async fn login_accepts_names_without_titles_and_resolves_matching_pin(app: Application) -> laravel::Result<()> {
    create!(UserRh {
        full_name: "dr. Title Matching QA, S. Ked",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    create!(UserRh {
        full_name: "Title Matching QA",
        password: "5678",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    app.post("/login")
        .json(json!({"full_name":"Title Matching QA","pin":"1234"}))
        .await
        .assert_redirect_to("/dashboard/account-settings");
    app.post("/login")
        .json(json!({"full_name":"dr. Title Matching QA, S. Ked","pin":"5678"}))
        .await
        .assert_redirect_to("/dashboard/account-settings");
    Ok(())
}

#[laravel::test]
async fn login_rejects_ambiguous_normalized_names_with_the_same_pin(app: Application) -> laravel::Result<()> {
    for name in ["dr. Ambiguous Title QA, S. Ked", "Ambiguous Title QA"] {
        create!(UserRh {
            full_name: name,
            password: "1234",
            is_active: 1,
            is_verified: 1,
            role: "Staff",
            unit_code: "roxwood"
        })
        .await?;
    }
    app.post("/login")
        .json(json!({"full_name":"Ambiguous Title QA","pin":"1234"}))
        .await
        .assert_status(422);
    Ok(())
}

#[laravel::test]
async fn login_returns_to_the_requested_dashboard_after_authentication(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Intended Dashboard QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    laravel::db::query!(
        "UPDATE user_rh SET tanggal_lahir_ic='1998-04-28',file_kontrak_kerja='qa/contract.png' WHERE id={user.id}"
    )
    .statement()
    .await?;
    let guest = app.get("/dashboard?range=today").await;
    guest.assert_redirect_to("/login");
    app.post("/login")
        .with_cookies_from(&guest)
        .json(json!({"full_name":"Intended Dashboard QA","pin":"1234"}))
        .await
        .assert_redirect_to("/dashboard?range=today");
    Ok(())
}

#[laravel::test]
async fn legacy_device_confirmation_uses_a_single_use_session_proof(app: Application) -> laravel::Result<()> {
    create!(UserRh {
        full_name: "Legacy Device QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let first = app
        .post("/login")
        .json(json!({"full_name":"Legacy Device QA","pin":"1234"}))
        .await;
    let pending = app
        .post("/auth/login_process.php")
        .form([("full_name", "Legacy Device QA"), ("pin", "1234")])
        .await;
    pending.assert_redirect_to("/login?confirm=1");
    app.get("/login?confirm=1")
        .with_cookies_from(&pending)
        .await
        .assert_inertia()
        .equals("pending_legacy", true);
    let confirmed = app
        .post("/auth/login_process.php")
        .with_cookies_from(&pending)
        .form([("force_login", "1")])
        .await;
    confirmed.assert_redirect();
    app.get("/auth/check_session.php")
        .with_cookies_from(&confirmed)
        .await
        .assert_json_path("valid", true);
    app.get("/auth/check_session.php")
        .with_cookies_from(&first)
        .await
        .assert_json_path("valid", false);
    let replay = app
        .post("/auth/login_process.php")
        .with_cookies_from(&confirmed)
        .form([("force_login", "1")])
        .await;
    replay.assert_redirect_to("/dashboard");
    app.post("/auth/login_process.php")
        .form([("force_login", "1")])
        .await
        .assert_redirect_to("/login");
    Ok(())
}

#[laravel::test]
async fn legacy_device_confirmation_rejects_changed_credentials(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Legacy Changed QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let first = app
        .post("/login")
        .json(json!({"full_name":"Legacy Changed QA","pin":"1234"}))
        .await;
    let pending = app
        .post("/auth/login_process.php")
        .form([("full_name", "Legacy Changed QA"), ("pin", "1234")])
        .await;
    pending.assert_redirect_to("/login?confirm=1");
    let new_hash = laravel::hash::make("5678").await?;
    let new_hash = new_hash.as_ref();
    laravel::db::query!("UPDATE user_rh SET pin={new_hash} WHERE id={user.id}")
        .statement()
        .await?;
    let rejected = app
        .post("/auth/login_process.php")
        .with_cookies_from(&pending)
        .form([("force_login", "1")])
        .await;
    rejected.assert_redirect_to("/login");
    app.get("/auth/check_session.php")
        .with_cookies_from(&first)
        .await
        .assert_json_path("valid", true);
    Ok(())
}

#[laravel::test]
async fn legacy_session_status_tracks_device_replacement_and_logout(app: Application) -> laravel::Result<()> {
    create!(UserRh {
        full_name: "Session Status QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/auth/check_session.php")
        .await
        .assert_ok()
        .assert_json_path("valid", false);
    let credentials = json!({"full_name":"Session Status QA","pin":"1234"});
    let first = app.post("/login").json(credentials.clone()).await;
    app.get("/auth/check_session.php")
        .with_cookies_from(&first)
        .await
        .assert_ok()
        .assert_json_path("valid", true);
    let second = app
        .post("/login")
        .json(json!({"full_name":"Session Status QA","pin":"1234","confirm_device":true}))
        .await;
    app.get("/auth/check_session.php")
        .with_cookies_from(&first)
        .await
        .assert_ok()
        .assert_json_path("valid", false);
    app.get("/auth/check_session.php")
        .with_cookies_from(&second)
        .await
        .assert_ok()
        .assert_json_path("valid", true);
    let logout = app.post("/logout").with_cookies_from(&second).await;
    app.get("/auth/check_session.php")
        .with_cookies_from(&logout)
        .await
        .assert_ok()
        .assert_json_path("valid", false);
    Ok(())
}

#[laravel::test]
async fn login_requires_confirmation_to_replace_another_device(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Device Login QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    laravel::db::query!(
        "UPDATE user_rh SET tanggal_lahir_ic='1998-04-28',file_kontrak_kerja='qa/contract.png' WHERE id={user.id}"
    )
    .statement()
    .await?;
    let credentials = json!({"full_name":"Device Login QA","pin":"1234"});
    let first = app.post("/login").json(credentials.clone()).await;
    first
        .assert_redirect_to("/dashboard/pharmacy-summary")
        .assert_cookie_present("ems_login_device");
    let cookie = first.cookie("ems_login_device").unwrap();
    app.get("/dashboard").with_cookies_from(&first).await.assert_ok();
    app.get("/dashboard")
        .cookie("ems_login_device", &cookie)
        .await
        .assert_ok();

    let pending = app.post("/login").json(credentials).await;
    pending.assert_status(422).assert_cookie_missing("ems_login_device");
    let second = app
        .post("/login")
        .json(json!({"full_name":"Device Login QA","pin":"1234","confirm_device":true}))
        .await;
    second
        .assert_redirect_to("/dashboard/pharmacy-summary")
        .assert_cookie_present("ems_login_device");
    app.get("/dashboard")
        .with_cookies_from(&first)
        .await
        .assert_redirect_to("/login");
    app.get("/dashboard").with_cookies_from(&second).await.assert_ok();
    app.post("/logout")
        .with_cookies_from(&second)
        .await
        .assert_redirect_to("/login");
    let second_cookie = second.cookie("ems_login_device").unwrap();
    app.get("/dashboard")
        .cookie("ems_login_device", &second_cookie)
        .await
        .assert_redirect_to("/login");
    let _ = user;
    Ok(())
}

#[laravel::test]
async fn changing_pin_revokes_persistent_device_access(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Device PIN QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    laravel::db::query!("UPDATE user_rh SET file_ktp='qa/ktp.png',file_skb='qa/skb.png',file_kta='qa/kta.png',file_kontrak_kerja='qa/contract.png' WHERE id={user.id}")
        .statement().await?;
    let login = app
        .post("/login")
        .json(json!({"full_name":"Device PIN QA","pin":"1234"}))
        .await;
    login.assert_redirect_to("/dashboard/account-settings");
    let cookie = login.cookie("ems_login_device").unwrap();
    app.post("/dashboard/account-settings")
        .with_cookies_from(&login)
        .json(
            json!({"full_name":"Device PIN QA","citizen_id":"QAPIN123","gender":"Laki-laki",
            "phone":"1234567","birth":"1998-04-28","joined":"2025-01-01","batch":3,
            "old_pin":"1234","new_pin":"5678","confirm_pin":"5678"}),
        )
        .await
        .assert_redirect();
    app.get("/dashboard")
        .cookie("ems_login_device", &cookie)
        .await
        .assert_redirect_to("/login");
    app.post("/login")
        .json(json!({"full_name":"Device PIN QA","pin":"5678"}))
        .await
        .assert_redirect_to("/dashboard/pharmacy-summary");
    Ok(())
}

#[laravel::test]
async fn inertia_login_confirmation_returns_to_login_with_errors(app: Application) -> laravel::Result<()> {
    let _user = create!(UserRh {
        full_name: "Inertia Device QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    app.post("/login")
        .json(json!({"full_name":"Inertia Device QA","pin":"1234"}))
        .await
        .assert_redirect_to("/dashboard/account-settings");
    let response = app
        .post("/login")
        .json(json!({"full_name":"Inertia Device QA","pin":"1234"}))
        .header("X-Inertia", "true")
        .header("Accept", "text/html, application/xhtml+xml")
        .header("Referer", "http://localhost/login")
        .await;
    response.assert_redirect_back_with_errors(&["confirm_device"]);
    Ok(())
}

#[laravel::test]
async fn programmer_devices_can_login_and_logout_independently(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Programmer Roxwood",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    laravel::db::query!("UPDATE user_rh SET id=5 WHERE id={user.id}")
        .statement()
        .await?;
    let credentials = json!({"full_name":"Programmer Roxwood","pin":"1234"});
    let first = app.post("/login").json(credentials.clone()).await;
    let second = app.post("/login").json(credentials).await;
    first.assert_cookie_present("ems_login_device");
    second.assert_cookie_present("ems_login_device");
    let one = first.cookie("ems_login_device").unwrap();
    let two = second.cookie("ems_login_device").unwrap();
    assert_ne!(one, two);
    for login in [&first, &second] {
        app.get("/auth/check_session.php")
            .with_cookies_from(login)
            .await
            .assert_ok()
            .assert_json_path("valid", true);
    }
    app.post("/logout")
        .with_cookies_from(&second)
        .await
        .assert_redirect_to("/login");
    app.get("/dashboard")
        .cookie("ems_login_device", &two)
        .await
        .assert_redirect_to("/login");
    app.get("/auth/check_session.php")
        .cookie("ems_login_device", &one)
        .await
        .assert_json_path("valid", true);
    Ok(())
}

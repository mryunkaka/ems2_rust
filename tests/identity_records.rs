use app::models::UserRh;
use laravel::db;
use laravel::http::client::Attachment;
mod support;

use laravel::storage;
use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn identity_details_show_history_and_protect_images_by_unit(app: Application) -> laravel::Result<()> {
    let viewer = create!(UserRh {
        full_name: "QA Identity Viewer",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id: i64 = db::query!("INSERT INTO identity_master (citizen_id,first_name,last_name,sex,image_path) VALUES ('QADETAIL123','QA','Person','F','identity-scans/qa.jpg') RETURNING id")
        .select_one().await?.or_abort(500)?.try_get("id")?;
    let version: i64 = db::query!("INSERT INTO identity_versions (identity_id,citizen_id,first_name,last_name,change_reason,image_path) VALUES ({id},'QADETAIL123','Old','Person','QA','storage/identity/QADETAIL123/old.jpg') RETURNING id")
        .select_one().await?.or_abort(500)?.try_get("id")?;
    let package: i32 =
        db::query!("INSERT INTO packages (name,price,unit_code) VALUES ('QA Identity',100,'roxwood') RETURNING id")
            .select_one()
            .await?
            .or_abort(500)?
            .try_get("id")?;
    db::query!("INSERT INTO sales (identity_id,consumer_name,medic_name,medic_jabatan,unit_code,package_id,package_name,price,tx_hash) VALUES ({id},'QADETAIL123','QA','Staff','roxwood',{package},'QA Identity',100,md5(random()::text)||md5(random()::text))")
        .statement().await?;
    let disk = storage::fake("local")?;
    disk.put("identity-scans/qa.jpg", b"synthetic image".as_slice()).await?;
    let url = format!("/dashboard/identity-details?id={id}");
    app.get(&url).await.assert_redirect_to("/login");
    app.get(&url)
        .acting_as(&viewer)
        .await
        .assert_json_path("active.citizen_id", "QADETAIL123")
        .assert_json_path("active.has_image", true)
        .assert_json_path("history.0.reason", "QA")
        .assert_json_path("history.0.has_image", false)
        .assert_json_path("history.0.legacy_image_unavailable", true)
        .assert_json_path("active.legacy_image_unavailable", false);
    let legacy = app
        .get(&format!("/ajax/get_identity_detail.php?id={id}"))
        .acting_as(&viewer)
        .await;
    legacy.assert_ok();
    let fragment = legacy.text();
    assert!(fragment.contains("Data Aktif"));
    assert!(fragment.contains("Riwayat Perubahan (1)"));
    assert!(fragment.contains(&format!("/dashboard/identity-details/{id}/image")));
    assert!(fragment.contains("Foto lama belum tersedia di penyimpanan lokal."));
    assert!(fragment.contains("QADETAIL123"));
    db::query!("UPDATE identity_versions SET change_reason='<script>alert(1)</script>' WHERE id={version}")
        .statement()
        .await?;
    let escaped = app
        .get(&format!("/ajax/get_identity_detail.php?id={id}"))
        .acting_as(&viewer)
        .await;
    assert!(escaped.text().contains("&lt;script&gt;"));
    assert!(!escaped.text().contains("<script>"));
    app.get(&format!("/ajax/get_identity_detail.php?id={id}&unit=alta"))
        .acting_as(&viewer)
        .await
        .assert_forbidden();
    app.get(&format!("{url}&unit=alta"))
        .acting_as(&viewer)
        .await
        .assert_forbidden();
    app.get(&format!("/dashboard/identity-details/{id}/image?version={version}"))
        .acting_as(&viewer)
        .await
        .assert_status(404);
    app.get(&format!("/dashboard/identity-details/{id}/image?unit=alta"))
        .acting_as(&viewer)
        .await
        .assert_forbidden();
    db::query!("UPDATE identity_versions SET image_path='../private' WHERE id={version}")
        .statement()
        .await?;
    app.get(&url)
        .acting_as(&viewer)
        .await
        .assert_json_path("history.0.legacy_image_unavailable", false);
    Ok(())
}

#[laravel::test]
async fn identity_scanner_versions_are_saved_without_duplicates(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let user = create!(UserRh {
        full_name: "Identity QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let path = "/dashboard/identity-scanner";
    app.get(path).await.assert_redirect_to("/login");
    app.get(path)
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("IdentityScanner");
    for first in ["Noval", "Noval", "Nova"] {
        app.post(path)
            .acting_as(&user)
            .attach("image", Attachment::fake_image("identity.png", 32, 32))
            .form([
                ("citizen_id", "F2C9RJXR"),
                ("first_name", first),
                ("last_name", "Putra"),
                ("dob", "2005-06-11"),
                ("sex", "M"),
                ("nationality", "Indonesia"),
            ])
            .await
            .assert_redirect_to(path);
    }
    app.get("/dashboard/identity-scanner/F2C9RJXR")
        .acting_as(&user)
        .await
        .assert_ok();
    app.assert_database_has(
        "identity_master",
        json!({"citizen_id":"F2C9RJXR","first_name":"Nova","sex":"M"}),
    )
    .await;
    let count = db::query!("SELECT count(*)::bigint AS total FROM identity_versions WHERE citizen_id='F2C9RJXR'")
        .select_one()
        .await?
        .or_abort(500)?
        .try_get::<i64>("total")?;
    assert_eq!(count, 2);
    app.post(path)
        .acting_as(&user)
        .attach("image", Attachment::fake_image("identity.png", 32, 32))
        .form([
            ("citizen_id", "ABC12345"),
            ("first_name", "Test"),
            ("dob", ""),
            ("sex", ""),
            ("nationality", ""),
        ])
        .await
        .assert_redirect_to(path);
    app.assert_database_has("identity_master", json!({"citizen_id":"ABC12345","first_name":"Test"}))
        .await;
    app.get("/dashboard/identity-scanner/F2C9RJXR")
        .await
        .assert_redirect_to("/login");
    let legacy = "/dashboard/identity_test.php";
    app.post(legacy)
        .acting_as(&user)
        .form([
            ("action", "check_identity"),
            ("citizen_id", "F2C9RJXR"),
            ("first_name", "Nova"),
            ("last_name", "Putra"),
        ])
        .await
        .assert_json_fragment(json!({"exists":true,"auto_close":true}));
    app.post(legacy)
        .acting_as(&user)
        .form([
            ("action", "check_identity"),
            ("citizen_id", "F2C9RJXR"),
            ("first_name", "Changed"),
            ("last_name", "Putra"),
        ])
        .await
        .assert_json_fragment(json!({"exists":true,"name_changed":true}));
    app.post(legacy)
        .acting_as(&user)
        .attach("image", Attachment::fake_image("identity.png", 32, 32))
        .form([
            ("action", "save_identity"),
            ("citizen_id", "LEGACY123"),
            ("first_name", "QA"),
            ("last_name", "Legacy"),
        ])
        .await
        .assert_json_fragment(json!({"success":true,"new_version":true}));
    app.assert_database_has("identity_master", json!({"citizen_id":"LEGACY123","first_name":"QA"}))
        .await;
    app.post(legacy)
        .acting_as(&user)
        .form([("action", "delete_temp"), ("temp_file", "../private.jpg")])
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn local_ocr_test_requires_login_and_respects_ocr_switch(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "QA OCR Test",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/dashboard/tesseract_test.php")
        .await
        .assert_redirect_to("/login");
    db::query!("INSERT INTO system_api_controls (control_key,is_enabled) VALUES ('ocr',1),('all_external_apis',1) ON CONFLICT (control_key) DO UPDATE SET is_enabled=EXCLUDED.is_enabled")
        .statement().await?;
    app.get("/dashboard/tesseract_test.php")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("OcrTest")
        .equals("enabled", true);
    db::query!("UPDATE system_api_controls SET is_enabled=0 WHERE control_key='ocr'")
        .statement()
        .await?;
    app.get("/dashboard/ocr-test")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("OcrTest")
        .equals("enabled", false);
    Ok(())
}

#[laravel::test]
async fn legacy_identity_preview_uses_authenticated_scan_url(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let user = create!(UserRh {
        full_name: "QA Scanner Preview",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    app.post("/dashboard/identity_test.php")
        .acting_as(&user)
        .attach("image", Attachment::fake_image("identity.png", 32, 32))
        .form([
            ("action", "save_identity"),
            ("citizen_id", "QAPREVIEW1"),
            ("first_name", "QA"),
            ("last_name", "Preview"),
        ])
        .await
        .assert_json_fragment(json!({"success":true,"new_version":true}));
    let id = db::query!("SELECT id FROM identity_master WHERE citizen_id='QAPREVIEW1'")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i64>("id")?;
    let url = format!("/dashboard/identity-scanner-images/{id}");
    app.post("/dashboard/identity_test.php")
        .acting_as(&user)
        .form([
            ("action", "check_identity"),
            ("citizen_id", "QAPREVIEW1"),
            ("first_name", "QA"),
            ("last_name", "Preview"),
        ])
        .await
        .assert_json_path("data.image_path", url.as_str());
    app.get(&url).await.assert_redirect_to("/login");
    app.get(&url).acting_as(&user).await.assert_ok();
    db::query!("UPDATE identity_master SET image_path='identity-scans/../private.jpg' WHERE id={id}")
        .statement()
        .await?;
    app.get(&url).acting_as(&user).await.assert_not_found();
    Ok(())
}

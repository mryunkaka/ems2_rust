use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn ocr_key_management_never_exposes_the_key(app: Application) -> laravel::Result<()> {
    // This test runs in its own test process.
    unsafe {
        std::env::set_var("EMS_OCR_KEYS_ENCRYPTION_KEY", "qa-only-encryption-secret-32-characters");
    }
    let manager = create!(UserRh {
        full_name: "dr. Programmer Roxwood",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "OCR QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/dashboard/ocr-api-status")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .component("OcrApiStatus")
        .equals("can_manage", false)
        .equals("keys", json!([]));
    app.post("/dashboard/ocr-api-status")
        .acting_as(&staff)
        .json(json!({"label":"QA","api_key":"qa-secret-key"}))
        .await
        .assert_forbidden();
    app.post("/dashboard/ocr-api-status")
        .acting_as(&manager)
        .json(json!({"label":"QA","api_key":"qa-secret-key"}))
        .await
        .assert_redirect();
    let row = db::query!("SELECT id,encrypted_key FROM ocr_api_keys WHERE label='QA'")
        .select_one()
        .await?
        .or_abort(500)?;
    let id: i64 = row.try_get("id")?;
    let encrypted: String = row.try_get("encrypted_key")?;
    assert_ne!(encrypted, "qa-secret-key");
    let http = laravel::http::client::fake().with(
        "myapi.ocr.space/*",
        json!({"count_engine1":20,"count_engine2":30,"count_engine3":4}),
    );
    app.post(&format!("/dashboard/ocr-api-status/{id}/usage"))
        .acting_as(&manager)
        .await
        .assert_redirect();
    http.assert_sent_count(1);
    let probe = laravel::http::client::fake().with(
        "api.ocr.space/*",
        json!({"IsErroredOnProcessing":false,"OCRExitCode":1,"ParsedResults":[{"ParsedText":"OCR test"}]}),
    );
    app.post("/dashboard/ocr-api-status/test-enabled")
        .acting_as(&staff)
        .await
        .assert_forbidden();
    app.post("/dashboard/ocr-api-status/test-enabled")
        .acting_as(&manager)
        .await
        .assert_redirect();
    probe.assert_sent_count(1);
    app.assert_database_has("ocr_api_keys", json!({"id":id,"last_test_status":"success"}))
        .await;

    app.assert_database_has(
        "ocr_api_keys",
        json!({"id":id,"count_engine1":20,"count_engine2":30,"count_engine3":4}),
    )
    .await;
    app.post(&format!("/dashboard/ocr-api-status/{id}/toggle"))
        .acting_as(&manager)
        .json(json!({"enabled":"0"}))
        .await
        .assert_redirect();
    app.assert_database_has("ocr_api_keys", json!({"id":id,"enabled":0}))
        .await;
    app.get("/dashboard/ocr-api-status")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("OcrApiStatus");
    app.post(&format!("/dashboard/ocr-api-status/{id}/replace"))
        .acting_as(&manager)
        .json(json!({"label":"QA replacement","api_key":"replacement-secret-key"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "ocr_api_keys",
        json!({"id":id,"label":"QA replacement","count_engine1":null,"usage_checked_at":null}),
    )
    .await;
    let legacy = "/dashboard/ocr_api_status.php";
    let id_string = id.to_string();
    app.post(legacy)
        .acting_as(&staff)
        .form([("ocr_action", "enable"), ("key_id", id_string.as_str())])
        .await
        .assert_forbidden();
    app.post(legacy)
        .acting_as(&manager)
        .form([("ocr_action", "enable"), ("key_id", id_string.as_str())])
        .await
        .assert_redirect();
    app.assert_database_has("ocr_api_keys", json!({"id":id,"enabled":1}))
        .await;
    app.post(legacy)
        .acting_as(&manager)
        .form([
            ("ocr_action", "replace"),
            ("key_id", id_string.as_str()),
            ("label", "Legacy QA"),
            ("api_key", "legacy-qa-secret-key"),
        ])
        .await
        .assert_redirect();
    app.assert_database_has("ocr_api_keys", json!({"id":id,"label":"Legacy QA"}))
        .await;
    app.post(&format!("/dashboard/ocr-api-status/{id}/delete"))
        .acting_as(&staff)
        .await
        .assert_forbidden();
    app.post(&format!("/dashboard/ocr-api-status/{id}/delete"))
        .acting_as(&manager)
        .await
        .assert_redirect();
    assert!(
        db::query!("SELECT id FROM ocr_api_keys WHERE id={id}")
            .select()
            .await?
            .is_empty()
    );
    Ok(())
}

#[laravel::test]
async fn identity_ocr_rotates_enabled_keys(app: Application) -> laravel::Result<()> {
    use laravel::http::client::Attachment;
    unsafe {
        std::env::set_var("EMS_OCR_KEYS_ENCRYPTION_KEY", "qa-only-encryption-secret-32-characters");
    }
    let user = create!(UserRh {
        full_name: "dr. Programmer Roxwood",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    for label in ["First", "Second"] {
        app.post("/dashboard/ocr-api-status")
            .acting_as(&user)
            .json(json!({"label":label,"api_key":"qa-provider-key"}))
            .await
            .assert_redirect();
    }
    let keys = db::query!("SELECT id FROM ocr_api_keys ORDER BY id").select().await?;
    let first: i64 = keys[0].try_get("id")?;
    let second: i64 = keys[1].try_get("id")?;
    let http = laravel::http::client::fake().with(
        "api.ocr.space/*",
        json!({"IsErroredOnProcessing":false,"ParsedResults":[{"ParsedText":"Citizen ID: ABC12345"}]}),
    );
    for next in [second, first] {
        app.post("/dashboard/pharmacy-summary/identity-ocr")
            .acting_as(&user)
            .attach("identity_image", Attachment::fake_image("id.png", 32, 32))
            .form([] as [(&str, &str); 0])
            .await
            .assert_ok();
        app.assert_database_has("ocr_api_key_rotation", json!({"id":1,"next_key_id":next}))
            .await;
    }
    http.assert_sent_count(2);
    let legacy_http = laravel::http::client::fake().with(
        "api.ocr.space/*",
        json!({"IsErroredOnProcessing":false,"OCRExitCode":1,"ParsedResults":[{"ParsedText":"Citizen ID: ABC12345"}]}),
    );
    let preflight = app
        .post("/dashboard/identity_test.php")
        .acting_as(&user)
        .form([("action", "ocr_preflight")])
        .await;
    preflight.assert_json_fragment(json!({"ok":true,"cached":false}));
    app.post("/dashboard/identity_test.php")
        .acting_as(&user)
        .with_cookies_from(&preflight)
        .form([("action", "ocr_preflight")])
        .await
        .assert_json_fragment(json!({"ok":true,"cached":true}));
    app.post("/dashboard/identity_test.php")
        .acting_as(&user)
        .attach("image", laravel::http::client::Attachment::fake_image("id.png", 32, 32))
        .form([("action", "ocr_ajax")])
        .await
        .assert_json_fragment(json!({"citizen_id":"ABC12345"}));
    legacy_http.assert_sent_count(2);
    Ok(())
}
#[laravel::test]
async fn disabled_ocr_blocks_legacy_preflight_without_contacting_the_provider(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "OCR Control QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let http = laravel::http::client::fake().with("api.ocr.space/*", json!({"IsErroredOnProcessing":false}));
    for disabled in ["all_external_apis", "ocr"] {
        db::query!(
            "INSERT INTO system_api_controls (control_key,is_enabled) VALUES ('all_external_apis',1),('ocr',1) ON CONFLICT (control_key) DO UPDATE SET is_enabled=1"
        )
        .statement()
        .await?;
        db::query!("UPDATE system_api_controls SET is_enabled=0 WHERE control_key={disabled}")
            .statement()
            .await?;
        app.post("/dashboard/identity_test.php")
            .acting_as(&user)
            .form([("action", "ocr_preflight")])
            .await
            .assert_status(503)
            .assert_json_fragment(
                json!({"ok":false,"cached":false,"message":"Integrasi OCR sedang dinonaktifkan administrator."}),
            );
        app.post("/dashboard/pharmacy-summary/identity-ocr")
            .acting_as(&user)
            .attach(
                "identity_image",
                laravel::http::client::Attachment::fake_image("id.png", 32, 32),
            )
            .form([] as [(&str, &str); 0])
            .await
            .assert_status(503);
    }
    http.assert_sent_count(0);
    Ok(())
}

#[laravel::test]
async fn failed_ocr_preflight_returns_unavailable_and_is_not_cached(app: Application) -> laravel::Result<()> {
    unsafe {
        std::env::set_var("EMS_OCR_KEYS_ENCRYPTION_KEY", "qa-only-encryption-secret-32-characters");
    }
    let manager = create!(UserRh {
        full_name: "dr. Programmer Roxwood",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    app.post("/dashboard/ocr-api-status")
        .acting_as(&manager)
        .json(json!({"label":"Unavailable QA","api_key":"qa-secret-key"}))
        .await
        .assert_redirect();
    let http =
        laravel::http::client::fake().with("api.ocr.space/*", json!({"IsErroredOnProcessing":true,"OCRExitCode":3}));
    let first = app
        .post("/dashboard/identity_test.php")
        .acting_as(&manager)
        .form([("action", "ocr_preflight")])
        .await;
    first.assert_status(503).assert_json_fragment(json!({
        "ok":false,"cached":false,"message":"Layanan OCR menolak permintaan atau sedang bermasalah. Foto belum dapat diproses."
    }));
    app.post("/dashboard/identity_test.php")
        .acting_as(&manager)
        .with_cookies_from(&first)
        .form([("action", "ocr_preflight")])
        .await
        .assert_status(503)
        .assert_json_fragment(json!({"ok":false,"cached":false}));
    http.assert_sent_count(2);
    Ok(())
}

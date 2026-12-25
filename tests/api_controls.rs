use app::models::UserRh;
use laravel::http::client::Attachment;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn api_controls_require_programmer_and_disable_ocr(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Programmer Roxwood",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "API QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/dashboard/api-controls").await.assert_redirect_to("/login");
    app.get("/dashboard/api-controls")
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get("/dashboard/api-controls")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("ApiControls");
    let data = json!({"key":"ocr","enabled":"0"});
    app.post("/dashboard/api-controls")
        .acting_as(&staff)
        .json(data.clone())
        .await
        .assert_forbidden();
    app.post("/dashboard/api-controls")
        .acting_as(&manager)
        .json(data)
        .await
        .assert_redirect();
    app.assert_database_has("system_api_controls", json!({"control_key":"ocr","is_enabled":0}))
        .await;
    app.post("/dashboard/pharmacy-summary/identity-ocr")
        .acting_as(&staff)
        .attach("identity_image", Attachment::fake_image("id.png", 32, 32))
        .form([] as [(&str, &str); 0])
        .await
        .assert_status(503);
    app.post("/dashboard/api-controls")
        .acting_as(&manager)
        .json(json!({"key":"ocr","enabled":"1"}))
        .await
        .assert_redirect();
    app.assert_database_has("system_api_controls", json!({"control_key":"ocr","is_enabled":1}))
        .await;
    app.post("/dashboard/api-controls")
        .acting_as(&manager)
        .json(json!({"key":"all_external_apis","enabled":"0"}))
        .await
        .assert_redirect();
    app.get("/dashboard/api-controls")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("controls.0.enabled", false)
        .equals("controls.3.enabled", true)
        .equals("controls.3.effective", false)
        .has("controls.3.updated_at");
    app.post("/dashboard/pharmacy-summary/identity-ocr")
        .acting_as(&staff)
        .attach("identity_image", Attachment::fake_image("id.png", 32, 32))
        .form([] as [(&str, &str); 0])
        .await
        .assert_status(503);
    app.post("/dashboard/api-controls")
        .acting_as(&manager)
        .json(json!({"key":"all_external_apis","enabled":"1"}))
        .await
        .assert_redirect();
    app.get("/dashboard/api-controls")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("controls.3.effective", true);
    Ok(())
}

#[laravel::test]
async fn legacy_api_controls_validate_and_require_programmer(app: Application) -> laravel::Result<()> {
    let programmer = create!(UserRh {
        full_name: "Programmer Roxwood",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "API Other",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let path = "/dashboard/api_controls.php";
    app.post(path)
        .acting_as(&other)
        .json(json!({"control_key":"ocr","is_enabled":"0"}))
        .await
        .assert_forbidden();
    app.post(path)
        .acting_as(&programmer)
        .json(json!({"control_key":"unknown","is_enabled":"0"}))
        .await
        .assert_status(422);
    app.post(path)
        .acting_as(&programmer)
        .json(json!({"control_key":"ocr","is_enabled":"0"}))
        .await
        .assert_redirect();
    app.assert_database_has("system_api_controls", json!({"control_key":"ocr","is_enabled":0}))
        .await;
    Ok(())
}

#[laravel::test]
async fn medical_api_tests_require_programmer_and_reject_bad_payloads(app: Application) -> laravel::Result<()> {
    let programmer = create!(UserRh {
        full_name: "Programmer Roxwood",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "API QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let url = "/dashboard/api-controls/connection";
    let data = json!({"service":"duty","action":"replace","api_key":"invalid-test-key"});
    let http = laravel::http::client::fake()
        .with("*duty-hours*", json!({"success":false}))
        .prevent_stray_requests();
    app.post(url)
        .acting_as(&staff)
        .json(data.clone())
        .await
        .assert_forbidden();
    app.post(url)
        .acting_as(&programmer)
        .json(data.clone())
        .await
        .assert_status(422);
    app.post("/dashboard/api-controls")
        .acting_as(&programmer)
        .json(json!({"key":"medical_center","enabled":"0"}))
        .await
        .assert_redirect();
    app.post(url).acting_as(&programmer).json(data).await.assert_status(422);
    http.assert_sent_count(1);
    Ok(())
}

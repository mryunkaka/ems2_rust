use app::models::UserRh;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn spreadsheet_settings_are_restricted_and_validate_identifiers(app: Application) -> laravel::Result<()> {
    let programmer = create!(UserRh {
        full_name: "programmer roxwood",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Other QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let path = "/dashboard/spreadsheet-settings";
    app.get(path)
        .acting_as(&other)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get(path)
        .acting_as(&programmer)
        .await
        .assert_ok()
        .assert_inertia()
        .component("SpreadsheetSettings");
    app.post(path)
        .acting_as(&programmer)
        .json(json!({"spreadsheet_id":"https://invalid","sheet_gid":"123"}))
        .await
        .assert_status(422);
    app.post(path)
        .acting_as(&programmer)
        .json(json!({"spreadsheet_id":"qa_test-id","sheet_gid":"123"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "spreadsheet_settings",
        json!({"id":1,"spreadsheet_id":"qa_test-id","sheet_gid":"123"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn spreadsheet_legacy_sync_requires_programmer_and_respects_disabled_provider(
    app: Application,
) -> laravel::Result<()> {
    use laravel::db;

    let programmer = create!(UserRh {
        full_name: "dr. programmer roxwood",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "QA Spreadsheet Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("INSERT INTO system_api_controls (control_key,is_enabled) VALUES ('google_sheets',0) ON CONFLICT (control_key) DO UPDATE SET is_enabled=0")
        .statement().await?;
    app.get("/dashboard/sync_from_sheet.php")
        .acting_as(&other)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.post("/dashboard/sync_from_sheet.php")
        .acting_as(&other)
        .await
        .assert_forbidden();
    app.post("/dashboard/spreadsheet-settings/synchronize")
        .acting_as(&other)
        .await
        .assert_forbidden();
    app.get("/dashboard/sync_from_sheet.php")
        .acting_as(&programmer)
        .await
        .assert_redirect_to("/dashboard/spreadsheet-settings");
    app.post("/dashboard/sync_from_sheet.php")
        .acting_as(&programmer)
        .await
        .assert_redirect_to("/dashboard/spreadsheet-settings");
    app.post("/dashboard/spreadsheet-settings/synchronize")
        .acting_as(&programmer)
        .await
        .assert_redirect_to("/dashboard/spreadsheet-settings");
    Ok(())
}

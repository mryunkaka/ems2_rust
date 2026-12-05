use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;

fn user(name: &str, division: &str) -> app::models::User {
    app::models::User {
        id: 42,
        full_name: name.to_owned(),
        pin: PasswordHash::from("synthetic-hash"),
        role: "Staff".to_owned(),
        division: Some(division.to_owned()),
        unit_code: Some("alta".to_owned()),
        can_view_all_units: Some(false),
        position: Some("Interviewer".to_owned()),
        is_verified: true,
        is_active: true,
        remember_token: None,
    }
}

#[laravel::test]
async fn programmer_with_unrelated_division_can_open_monitor_and_sees_navigation(
    app: Application,
) -> laravel::Result<()> {
    laravel::db::query!(
        "CREATE TABLE medical_record_api_sync_runs (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, provider VARCHAR(50) NOT NULL, hospital_code VARCHAR(50) NOT NULL, status VARCHAR(30) NOT NULL, pages_fetched INT UNSIGNED NOT NULL DEFAULT 0, records_received INT UNSIGNED NOT NULL DEFAULT 0, records_stored INT UNSIGNED NOT NULL DEFAULT 0, records_skipped INT UNSIGNED NOT NULL DEFAULT 0, started_at DATETIME NOT NULL, finished_at DATETIME NOT NULL)"
    )
    .update()
    .await?;
    laravel::db::query!(
        "CREATE TABLE medical_record_integrations (id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY, provider VARCHAR(50) NOT NULL, hospital_code VARCHAR(50) NOT NULL, sync_state VARCHAR(30) NOT NULL)"
    )
    .update()
    .await?;

    let provider = "medical_center";
    let hospital = "roxwood";
    let status = "synced";
    let started = "2026-12-04 10:00:00";
    let finished = "2026-12-04 10:01:00";
    laravel::db::query!(
        "INSERT INTO medical_record_api_sync_runs (provider, hospital_code, status, pages_fetched, records_received, records_stored, records_skipped, started_at, finished_at) VALUES ({provider}, {hospital}, {status}, 2, 7, 6, 1, {started}, {finished})"
    )
    .update()
    .await?;
    let state = "synced";
    laravel::db::query!(
        "INSERT INTO medical_record_integrations (provider, hospital_code, sync_state) VALUES ({provider}, {hospital}, {state}), ({provider}, {hospital}, {state})"
    )
    .update()
    .await?;

    let programmer = user("Dr. Programmer Roxwood", "General Affair");
    app.get("/dashboard/index.php").acting_as(&programmer).await.assert_ok();
    let dashboard = app
        .get("/api/ui/dashboard")
        .acting_as(&programmer)
        .await
        .assert_ok()
        .json();
    assert_eq!(dashboard["canViewMedicalCenterMonitor"], true);
    assert_eq!(dashboard["canViewAiQueueMonitor"], true);
    app.get("/ai/queue-monitor").acting_as(&programmer).await.assert_ok();
    app.get("/dashboard/ai_usage_monitoring.php")
        .acting_as(&programmer)
        .await
        .assert_ok();

    app.get("/dashboard/medical_center_records_monitor.php")
        .acting_as(&programmer)
        .await
        .assert_ok();
    let monitor = app
        .get("/api/ui/medical-center-monitor")
        .acting_as(&programmer)
        .await
        .assert_ok()
        .json();
    assert_eq!(monitor["monitoringAvailable"], true);
    assert_eq!(monitor["stateCounts"]["synced"], 2);
    assert_eq!(monitor["latest"]["records_received"], 7);

    Ok(())
}

#[laravel::test]
async fn executive_can_view_monitor_but_other_divisions_cannot(app: Application) {
    let executive = user("Executive Staff", "Division Executive");
    app.get("/dashboard/medical_center_records_monitor.php")
        .acting_as(&executive)
        .await
        .assert_ok();

    let other = user("General Staff", "General Affair");
    app.get("/dashboard/index.php").acting_as(&other).await.assert_ok();
    let dashboard = app.get("/api/ui/dashboard").acting_as(&other).await.assert_ok().json();
    assert_eq!(dashboard["canViewMedicalCenterMonitor"], false);
    assert_eq!(dashboard["canViewAiQueueMonitor"], false);
    app.get("/ai/queue-monitor").acting_as(&other).await.assert_forbidden();
    app.get("/dashboard/ai_usage_monitoring.php")
        .acting_as(&other)
        .await
        .assert_forbidden();
    app.get("/dashboard/medical_center_records_monitor.php")
        .acting_as(&other)
        .await
        .assert_forbidden();
}

#[laravel::test]
async fn manual_pull_requires_an_authenticated_authorized_user(app: Application) {
    app.post("/dashboard/medical_center_records_monitor.php")
        .form(serde_json::json!({ "action": "manual_pull" }))
        .await
        .assert_redirect_contains("/login");

    let other = user("General Staff", "General Affair");
    app.post("/dashboard/medical_center_records_monitor.php")
        .acting_as(&other)
        .form(serde_json::json!({ "action": "manual_pull" }))
        .await
        .assert_forbidden();
}

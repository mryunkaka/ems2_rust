use std::time::Duration;

use app::integrations::duty_hours::{DutyHoursApiConfig, fetch_with_config};
use laravel::Application;
use laravel::http::client;
use laravel::time::ExactDuration;
use serde_json::json;

fn config(key: Option<&str>) -> DutyHoursApiConfig {
    DutyHoursApiConfig {
        key: key.map(str::to_owned),
        timeout: ExactDuration::from(Duration::from_secs(2)),
    }
}

#[laravel::test]
async fn missing_api_key_fails_without_sending_a_request(_app: Application) {
    let http = client::fake().prevent_stray_requests();
    let error = fetch_with_config(&config(None), "1_week", "", "").await.unwrap_err();
    assert_eq!(error.status(), 502);
    http.assert_nothing_sent();
}

#[laravel::test]
async fn upstream_failure_is_redacted_and_request_is_pinned_to_duty_hours(_app: Application) {
    let http = client::fake()
        .with(
            "medicalcenterime.my.id/api/duty-hours*",
            client::response().status(503).json(json!({"secret": "not for client"})),
        )
        .prevent_stray_requests();
    let error = fetch_with_config(&config(Some("synthetic-api-key")), "1_week", "", "")
        .await
        .unwrap_err();
    assert_eq!(error.status(), 502);
    assert!(!error.to_string().contains("synthetic-api-key"));
    http.assert_sent_count(1)
        .assert_sent(|request| {
            request
                .url()
                .starts_with("https://medicalcenterime.my.id/api/duty-hours?")
        })
        .assert_sent(|request| request.header("X-API-Key") == Some("synthetic-api-key"))
        .assert_sent(|request| request.url().contains("period=1_week"))
        .assert_sent(|request| request.url().contains("per_page=1000"));
}

#[laravel::test]
async fn unsuccessful_payload_is_rejected_before_database_mapping(_app: Application) {
    let http = client::fake()
        .with(
            "medicalcenterime.my.id/api/duty-hours*",
            json!({"success": false, "data": []}),
        )
        .prevent_stray_requests();
    let error = fetch_with_config(
        &config(Some("synthetic-api-key")),
        "custom_range",
        "2026-12-01",
        "2026-12-05",
    )
    .await
    .unwrap_err();
    assert_eq!(error.status(), 502);
    http.assert_sent_count(1)
        .assert_sent(|request| request.url().contains("start_date=2026-12-01"))
        .assert_sent(|request| request.url().contains("end_date=2026-12-05"));
}

#[laravel::test]
async fn resolves_roxwood_staff_and_discards_foreign_or_conflicting_attendance(
    _app: Application,
) -> laravel::Result<()> {
    laravel::db::query!("CREATE TABLE user_rh (id BIGINT NOT NULL PRIMARY KEY, full_name VARCHAR(100) NOT NULL, citizen_id VARCHAR(30), position VARCHAR(50), unit_code VARCHAR(20))")
        .update().await?;
    laravel::db::query!("INSERT INTO user_rh (id, full_name, citizen_id, position, unit_code) VALUES (1, 'Alice Medis', 'RH-01', 'Paramedic', 'roxwood'), (2, 'Jane Doe', 'RH-02', 'Dokter Umum', 'roxwood'), (3, 'Foreign Unit', 'RH-03', 'Paramedic', 'alta'), (4, 'Non Medic', 'RH-04', 'Finance', 'roxwood'), (5, 'Conflict Person', 'RH-05', 'Paramedic', 'roxwood')")
        .update().await?;
    let payload = json!({
        "success": true,
        "period": "custom_range",
        "date_range": {"from": "2026-12-01", "to": "2026-12-05"},
        "summary": {"total_records": 6},
        "data": [
            {"name":"Remote Alice", "hospital":"roxwood", "citizen_id":"RH-01", "staff_id":"OTHER", "role_name":"unknown", "role":"paramedic", "total_seconds":90, "total_sessions":2},
            {"name":"Jane Doe, S.Ked.", "hospital":"ROXWOOD", "citizen_id":"", "staff_id":"", "role_name":"unknown", "total_seconds":80, "total_sessions":1},
            {"name":"Conflicted", "hospital":"roxwood", "citizen_id":"RH-01", "staff_id":"RH-05", "role_name":"general_practitioner", "total_seconds":70, "total_sessions":1},
            {"name":"Foreign unit", "hospital":"alta", "citizen_id":"RH-01", "role_name":"paramedic", "total_seconds":60, "total_sessions":1},
            {"name":"Unregistered Doctor", "hospital":"roxwood", "role_name":"general_practitioner", "total_seconds":50, "total_sessions":1},
            {"name":"Non Medic", "hospital":"roxwood", "citizen_id":"RH-04", "role_name":"finance", "total_seconds":40, "total_sessions":1}
        ]
    });
    let http = client::fake()
        .with("medicalcenterime.my.id/api/duty-hours*", payload)
        .prevent_stray_requests();
    let report = fetch_with_config(
        &config(Some("synthetic-api-key")),
        "custom_range",
        "2026-12-01",
        "2026-12-05",
    )
    .await?;
    assert_eq!(report.rows.len(), 3);
    assert_eq!(report.rows[0].registered_staff.as_ref().unwrap().id, 1);
    assert_eq!(report.rows[1].registered_staff.as_ref().unwrap().id, 2);
    assert_eq!(
        report.rows[2].registered_staff.as_ref().unwrap().full_name,
        "Unregistered Doctor"
    );
    assert!(serde_json::to_value(&report.rows[0])?.get("staff_id").is_none());
    http.assert_sent_count(1)
        .assert_sent(|request| request.header("X-API-Key") == Some("synthetic-api-key"));
    Ok(())
}

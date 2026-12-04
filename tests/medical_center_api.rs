use laravel::time::ExactDuration;
use laravel::{Application, http::client};
use serde_json::json;
use std::time::Duration;

use app::integrations::medical_center::{MedicalCenterApiConfig, fetch_all};

fn config(max_pages: u32) -> MedicalCenterApiConfig {
    MedicalCenterApiConfig {
        url: "https://medicalcenterime.my.id/api/rekam-medis?hospital=roxwood".to_owned(),
        key: Some("synthetic-api-key".to_owned()),
        timeout: ExactDuration::from(Duration::from_secs(3)),
        max_pages,
    }
}

#[laravel::test]
async fn fetches_pages_with_api_key_and_filters_duplicate_or_other_hospital_rows(_app: Application) {
    let http = client::fake()
        .with(
            "medicalcenterime.my.id/api/rekam-medis*",
            client::sequence()
                .push(json!({
                    "success": true,
                    "meta": {"last_page": 2},
                    "data": [
                        {"id": 1, "hospital": "roxwood"},
                        {"id": "foreign", "hospital": "alta"},
                        {"id": "shared", "hospital": "ROXWOOD"}
                    ]
                }))
                .push(json!({
                    "success": true,
                    "meta": {"last_page": 2},
                    "data": [
                        {"id": "shared", "hospital": "roxwood"},
                        {"id": "2", "hospital": "roxwood"}
                    ]
                })),
        )
        .prevent_stray_requests();

    let result = fetch_all(&config(100)).await.unwrap();
    assert_eq!(result.pages, 2);
    assert_eq!(result.last_page, 2);
    assert_eq!(
        result
            .records
            .iter()
            .map(|record| record["id"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| record["id"].to_string()))
            .collect::<Vec<_>>(),
        ["1", "shared", "2"]
    );
    http.assert_sent_count(2)
        .assert_sent(|request| request.header("X-API-Key") == Some("synthetic-api-key"))
        .assert_sent(|request| request.url().contains("page=2"));
}

#[laravel::test]
async fn refuses_to_continue_when_page_limit_would_truncate_a_pull(_app: Application) {
    let http = client::fake()
        .with(
            "medicalcenterime.my.id/api/rekam-medis*",
            json!({"success": true, "meta": {"last_page": 2}, "data": []}),
        )
        .prevent_stray_requests();

    let error = fetch_all(&config(1)).await.unwrap_err();
    assert_eq!(error.status(), 502);
    http.assert_sent_count(1);
}

#[laravel::test]
async fn rejects_a_missing_key_before_sending_any_request(_app: Application) {
    let http = client::fake().prevent_stray_requests();
    let mut config = config(100);
    config.key = None;

    assert_eq!(fetch_all(&config).await.unwrap_err().status(), 502);
    http.assert_nothing_sent();
}

use app::models::User;
use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;

fn test_app() -> Application {
    let database_url = std::env::var("EMS2_AI_USAGE_TEST_DATABASE_URL")
        .expect("EMS2_AI_USAGE_TEST_DATABASE_URL must point to an isolated synthetic fixture");
    assert!(
        database_url.starts_with("mysql://")
            && (database_url.contains("@127.0.0.1:") || database_url.contains("@localhost:"))
            && database_url.ends_with("/ems2_ai_usage_test"),
        "AI usage fixtures may only use loopback ems2_ai_usage_test"
    );
    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing".to_owned()),
            ("APP_DEBUG", "true".to_owned()),
            ("CACHE_STORE", "memory".to_owned()),
            ("SESSION_DRIVER", "memory".to_owned()),
            ("DB_CONNECTION", "mysql".to_owned()),
            ("DATABASE_URL", database_url),
        ])
        .create()
}

fn user(id: i64, full_name: &str) -> User {
    User {
        id,
        full_name: full_name.to_owned(),
        pin: PasswordHash::from("synthetic-hash"),
        role: "Staff".to_owned(),
        division: Some("General Affair".to_owned()),
        unit_code: Some("alta".to_owned()),
        can_view_all_units: Some(false),
        position: Some("Interviewer".to_owned()),
        is_verified: true,
        is_active: true,
        remember_token: None,
    }
}

async fn create_tables() -> laravel::Result<()> {
    laravel::db::query!("DROP TABLE IF EXISTS system_ai_request_logs")
        .update()
        .await?;
    laravel::db::query!("DROP TABLE IF EXISTS user_rh").update().await?;
    laravel::db::query!("CREATE TABLE user_rh (id INT NOT NULL PRIMARY KEY, full_name VARCHAR(150) NULL)")
        .update()
        .await?;
    laravel::db::query!(
        "INSERT INTO user_rh (id, full_name) VALUES (42, 'Synthetic AI Reviewer'), (43, 'Synthetic User')"
    )
    .insert()
    .await?;
    laravel::db::query!("CREATE TABLE system_ai_request_logs (id BIGINT NOT NULL PRIMARY KEY, feature_key VARCHAR(100) NOT NULL, provider VARCHAR(50) NOT NULL, model_name VARCHAR(100) NOT NULL, prompt_tokens INT NULL, response_tokens INT NULL, total_tokens INT NULL, usage_estimated TINYINT(1) NOT NULL DEFAULT 0, success_flag TINYINT(1) NOT NULL DEFAULT 0, created_by INT NULL, created_at DATETIME NOT NULL, request_payload MEDIUMTEXT NULL, response_payload MEDIUMTEXT NULL)")
        .update()
        .await?;
    let request_payload = r#"{"messages":[{"role":"user","content":"Synthetic hidden prompt"}]}"#;
    let response_payload = r#"{"usage":{"prompt_tokens":7,"completion_tokens":4,"total_tokens":11},"choices":[{"message":{"content":"Synthetic hidden response"}}]}"#;
    laravel::db::query!(
        "INSERT INTO system_ai_request_logs (id, feature_key, provider, model_name, prompt_tokens, response_tokens, total_tokens, usage_estimated, success_flag, created_by, created_at, request_payload, response_payload) VALUES (100, 'clinical_medical_record_validation', 'gemini', 'synthetic-model', NULL, NULL, NULL, 0, 1, 42, '2026-12-05 10:00:00', {request_payload}, {response_payload})"
    )
    .insert()
    .await?;
    let estimated_request = r#"{"messages":[{"role":"user","content":"Synthetic prompt without provider counts"}]}"#;
    let estimated_response =
        "data: {\"choices\":[{\"delta\":{\"content\":\"Synthetic estimated answer\"}}]}\ndata: [DONE]";
    laravel::db::query!(
        "INSERT INTO system_ai_request_logs (id, feature_key, provider, model_name, prompt_tokens, response_tokens, total_tokens, usage_estimated, success_flag, created_by, created_at, request_payload, response_payload) VALUES (101, 'custom_new_feature', 'openai_compatible', 'synthetic-model-2', NULL, NULL, NULL, 0, 0, 43, '2026-12-05 11:00:00', {estimated_request}, {estimated_response})"
    )
    .insert()
    .await?;
    Ok(())
}

#[laravel::test(app = test_app)]
async fn ai_usage_history_is_restricted_and_redacts_raw_payloads(app: Application) -> laravel::Result<()> {
    create_tables().await?;

    app.get("/ajax/ai_usage_monitoring.php").await.assert_status(401);
    app.get("/ajax/ai_usage_monitoring.php")
        .acting_as(&user(43, "Synthetic User"))
        .await
        .assert_status(403);

    let response = app
        .get("/ajax/ai_usage_monitoring.php")
        .acting_as(&user(42, "Dr. Programmer Roxwood"))
        .await;
    response.assert_ok();
    assert_eq!(
        response.header("cache-control"),
        Some("private, no-store, max-age=0, must-revalidate")
    );
    assert_eq!(response.header("pragma"), Some("no-cache"));
    let body = response.json();
    assert_eq!(body["available"], true);
    assert_eq!(body["request_count"], 2);
    assert_eq!(body["total_tokens"], 28);
    assert_eq!(body["latest"]["id"], 101);
    assert_eq!(body["latest"]["purpose_label"], "Custom New Feature");
    assert_eq!(body["logs"][1]["purpose_label"], "Audit rekam medis");
    assert_eq!(body["logs"][1]["prompt_tokens"], 7);
    assert_eq!(body["logs"][1]["response_tokens"], 4);
    assert_eq!(body["logs"][1]["total_tokens"], 11);
    assert_eq!(body["logs"][1]["success"], true);
    assert_eq!(body["logs"][0]["prompt_tokens_estimated"], true);
    assert_eq!(body["logs"][0]["response_tokens_estimated"], true);
    assert_eq!(body["logs"][0]["success"], false);
    assert!(!body.to_string().contains("Synthetic hidden prompt"));
    assert!(!body.to_string().contains("Synthetic hidden response"));
    assert!(!body.to_string().contains("Synthetic estimated answer"));

    laravel::db::query!("ALTER TABLE system_ai_request_logs DROP COLUMN usage_estimated")
        .update()
        .await?;
    let without_flag = app
        .get("/ajax/ai_usage_monitoring.php")
        .acting_as(&user(42, "Dr. Programmer Roxwood"))
        .await
        .assert_ok()
        .json();
    assert_eq!(without_flag["request_count"], 2);
    assert_eq!(without_flag["logs"][0]["prompt_tokens_estimated"], true);

    laravel::db::query!("DROP TABLE system_ai_request_logs")
        .update()
        .await?;
    let missing_schema = app
        .get("/ajax/ai_usage_monitoring.php")
        .acting_as(&user(42, "Dr. Programmer Roxwood"))
        .await
        .assert_ok()
        .json();
    assert_eq!(missing_schema["available"], false);
    assert_eq!(missing_schema["logs"], serde_json::json!([]));

    Ok(())
}

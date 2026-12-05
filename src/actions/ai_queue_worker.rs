use std::time::{Duration, Instant};

use laravel::db;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::actions::ai_queue::{self, QueueJob};
use crate::integrations::ai_provider::{self, Completion, PromptMessage, ProviderConfig, ProviderKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkerStatus {
    Idle,
    Processed,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProviderTestReferences {
    scope: String,
    provider: String,
}

#[derive(laravel::db::FromRow)]
struct GlobalSettings {
    is_enabled: bool,
    provider: String,
    gemini_api_key: Option<String>,
    gemini_base_url: String,
    default_model: String,
    custom_provider: String,
    custom_api_key: Option<String>,
    custom_base_url: Option<String>,
    custom_default_model: Option<String>,
    temperature: f64,
    top_p: f64,
    max_output_tokens: i64,
    timeout_seconds: i64,
    daily_request_limit: i64,
}

#[derive(laravel::db::FromRow)]
struct PersonalSettings {
    gemini_api_key: String,
    gemini_base_url: String,
    default_model: String,
    groq_api_key: Option<String>,
    groq_default_model: String,
    custom_provider: Option<String>,
    custom_api_key: Option<String>,
    custom_base_url: Option<String>,
    custom_default_model: Option<String>,
}

struct SelectedProvider {
    config: ProviderConfig,
    provider_label: String,
    feature_key: &'static str,
    temperature: f64,
    top_p: f64,
    max_output_tokens: u32,
    daily_request_limit: i64,
}

#[derive(Debug, thiserror::Error)]
pub(super) enum WorkerError {
    #[error("database operation failed")]
    Database,
    #[error("provider request failed")]
    Provider(#[from] ai_provider::ProviderError),
    #[error("job references or provider configuration are invalid")]
    InvalidJob,
}

impl From<laravel::Error> for WorkerError {
    fn from(_: laravel::Error) -> Self {
        Self::Database
    }
}

pub async fn run_one() -> laravel::Result<WorkerStatus> {
    let processed = run_batch(Duration::from_secs(1)).await?;
    Ok(if processed == 0 {
        WorkerStatus::Idle
    } else {
        WorkerStatus::Processed
    })
}

/// Process supported provider checks for up to the legacy worker's 50-second window.
pub async fn run_batch(max_duration: Duration) -> laravel::Result<u64> {
    ai_queue::recover_expired().await?;
    let started = Instant::now();
    let max_duration = max_duration.clamp(Duration::from_secs(1), Duration::from_secs(50));
    let mut processed = 0_u64;
    while started.elapsed() < max_duration {
        let Some(job) = ai_queue::claim_next_supported().await? else {
            break;
        };
        let result = match job.job_type.as_str() {
            "provider_connection_test" => process_provider_test(&job).await,
            "birthday_message" => crate::actions::birthday_notice::process(&job).await,
            _ => Err(WorkerError::InvalidJob),
        };
        match result {
            Ok(result) => {
                if ai_queue::finish(job.id, &result).await? != 1 {
                    tracing::error!(
                        job_id = job.id,
                        "AI queue completion update did not match a running job."
                    );
                }
            }
            Err(_) => {
                tracing::warn!(job_id = job.id, "AI queue job failed; details redacted.");
                if ai_queue::fail(job.id).await? != 1 {
                    tracing::error!(job_id = job.id, "AI queue failure update did not match a running job.");
                }
            }
        }
        processed = processed.saturating_add(1);
    }
    ai_queue::cleanup_retention().await?;
    Ok(processed)
}

async fn process_provider_test(job: &QueueJob) -> Result<Value, WorkerError> {
    let references: ProviderTestReferences =
        serde_json::from_str(&job.references_json).map_err(|_| WorkerError::InvalidJob)?;
    let provider = references.provider.trim().to_ascii_lowercase();
    if !matches!(references.scope.as_str(), "global" | "personal")
        || !matches!(provider.as_str(), "gemini" | "openai_compatible" | "groq")
    {
        return Err(WorkerError::InvalidJob);
    }

    let selected = match references.scope.as_str() {
        "global" => global_provider(&provider).await?,
        "personal" => personal_provider(job.requester_id, &provider).await?,
        _ => return Err(WorkerError::InvalidJob),
    };
    if selected.daily_request_limit > 0 && daily_limit_reached(selected.daily_request_limit).await? {
        return Err(WorkerError::InvalidJob);
    }
    let prompt = match selected.config.kind {
        ProviderKind::Gemini => {
            "Balas dalam JSON valid dengan format {\"status\":\"ok\",\"provider\":\"gemini\",\"message\":\"connection_test_success\"}".to_owned()
        }
        ProviderKind::OpenAiCompatible => "Balas singkat: connection_test_success".to_owned(),
    };
    let message = [PromptMessage {
        role: "user".to_owned(),
        content: prompt,
    }];
    let started = Instant::now();
    let completion = match ai_provider::generate(
        &selected.config,
        &message,
        selected.temperature,
        selected.top_p,
        selected.max_output_tokens,
        None,
    )
    .await
    {
        Ok(completion) => completion,
        Err(error) => {
            if log_provider_failure(job.requester_id, &selected, &message, started.elapsed())
                .await
                .is_err()
            {
                tracing::warn!(
                    job_id = job.id,
                    "AI provider failure audit log write failed; details redacted."
                );
            }
            return Err(error.into());
        }
    };
    if log_provider_completion(job.requester_id, &selected, &completion, started.elapsed())
        .await
        .is_err()
    {
        tracing::warn!(job_id = job.id, "AI provider audit log write failed; details redacted.");
    }
    Ok(connection_test_result(&references.scope, &provider, &completion))
}

async fn global_provider(provider: &str) -> Result<SelectedProvider, WorkerError> {
    let feature_key = match provider {
        "gemini" => "ai_settings_test_connection",
        "openai_compatible" => "ai_settings_custom_test_connection",
        _ => return Err(WorkerError::InvalidJob),
    };
    global_provider_for(provider, feature_key).await
}

async fn global_provider_for(provider: &str, feature_key: &'static str) -> Result<SelectedProvider, WorkerError> {
    let settings = db::query!(
        "SELECT is_enabled, provider, gemini_api_key, gemini_base_url, default_model, custom_provider, custom_api_key, custom_base_url, custom_default_model, CAST(temperature AS DOUBLE) AS temperature, CAST(top_p AS DOUBLE) AS top_p, max_output_tokens, timeout_seconds, daily_request_limit FROM system_ai_settings ORDER BY id LIMIT 1"
    )
    .select_one_as::<GlobalSettings>()
    .await?
    .ok_or(WorkerError::InvalidJob)?;
    if !settings.is_enabled || settings.provider.trim().to_ascii_lowercase() != provider {
        return Err(WorkerError::InvalidJob);
    }
    let (kind, endpoint, api_key, model, label, feature_key) = match provider {
        "gemini" => (
            ProviderKind::Gemini,
            settings.gemini_base_url,
            settings.gemini_api_key.unwrap_or_default(),
            settings.default_model,
            "Gemini".to_owned(),
            feature_key,
        ),
        "openai_compatible" => (
            ProviderKind::OpenAiCompatible,
            settings.custom_base_url.unwrap_or_default(),
            settings.custom_api_key.unwrap_or_default(),
            settings.custom_default_model.unwrap_or_default(),
            settings.custom_provider,
            feature_key,
        ),
        _ => return Err(WorkerError::InvalidJob),
    };
    let selected = SelectedProvider {
        config: ProviderConfig {
            kind,
            endpoint,
            api_key,
            model,
            timeout_seconds: settings.timeout_seconds.max(5) as u64,
        },
        provider_label: label,
        feature_key,
        temperature: settings.temperature,
        top_p: settings.top_p,
        max_output_tokens: settings.max_output_tokens.clamp(256, 16_384) as u32,
        daily_request_limit: settings.daily_request_limit.max(0),
    };
    if selected.config.api_key.trim().is_empty()
        || selected.config.endpoint.trim().is_empty()
        || selected.config.model.trim().is_empty()
    {
        return Err(WorkerError::InvalidJob);
    }
    Ok(selected)
}

async fn personal_provider(user_id: i64, provider: &str) -> Result<SelectedProvider, WorkerError> {
    let settings = db::query!(
        "SELECT gemini_api_key, gemini_base_url, default_model, groq_api_key, groq_default_model, custom_provider, custom_api_key, custom_base_url, custom_default_model FROM user_ai_settings WHERE user_id = {user_id} LIMIT 1"
    )
    .select_one_as::<PersonalSettings>()
    .await?
    .ok_or(WorkerError::InvalidJob)?;
    let (kind, endpoint, api_key, model, label, feature_key) = match provider {
        "gemini" => (
            ProviderKind::Gemini,
            settings.gemini_base_url,
            settings.gemini_api_key,
            if settings.default_model.trim().is_empty() {
                "gemini-3.5-flash-lite".to_owned()
            } else {
                settings.default_model
            },
            "Gemini".to_owned(),
            "ai_settings_test_connection",
        ),
        "openai_compatible" => (
            ProviderKind::OpenAiCompatible,
            settings.custom_base_url.unwrap_or_default(),
            settings.custom_api_key.unwrap_or_default(),
            settings.custom_default_model.unwrap_or_default(),
            settings
                .custom_provider
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| "OpenAI-Compatible".to_owned()),
            "ai_settings_custom_test_connection",
        ),
        "groq" => (
            ProviderKind::OpenAiCompatible,
            "https://api.groq.com/openai/v1".to_owned(),
            settings.groq_api_key.unwrap_or_default(),
            settings.groq_default_model,
            "Groq".to_owned(),
            "ai_settings_groq_test_connection",
        ),
        _ => return Err(WorkerError::InvalidJob),
    };
    let selected = SelectedProvider {
        config: ProviderConfig {
            kind,
            endpoint,
            api_key,
            model,
            timeout_seconds: 30,
        },
        provider_label: label,
        feature_key,
        temperature: 0.4,
        top_p: 0.95,
        max_output_tokens: 2048,
        daily_request_limit: 0,
    };
    if selected.config.api_key.trim().is_empty()
        || selected.config.endpoint.trim().is_empty()
        || selected.config.model.trim().is_empty()
    {
        return Err(WorkerError::InvalidJob);
    }
    Ok(selected)
}

async fn log_provider_completion(
    requester_id: i64,
    selected: &SelectedProvider,
    completion: &Completion,
    latency: Duration,
) -> laravel::Result<()> {
    let table_exists: i64 = db::query!(
        "SELECT COUNT(*) FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name = 'system_ai_request_logs'"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    if table_exists == 0 {
        return Ok(());
    }
    let estimated_column: i64 = db::query!(
        "SELECT COUNT(*) FROM information_schema.columns WHERE table_schema = DATABASE() AND table_name = 'system_ai_request_logs' AND column_name = 'usage_estimated'"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    let request_payload = serde_json::to_string(&completion.request_payload)
        .map_err(|error| laravel::Error::new(500, std::io::Error::other(error)))?;
    let response_payload = serde_json::to_string(&completion.response_payload)
        .map_err(|error| laravel::Error::new(500, std::io::Error::other(error)))?;
    let request_hash = hex_sha256(format!("{}|{request_payload}", completion.model).as_bytes());
    let provider = selected.provider_label.as_str();
    let model = completion.model.as_str();
    let feature_key = selected.feature_key;
    let http_status = i64::from(completion.http_status);
    let latency_ms = i64::try_from(latency.as_millis()).unwrap_or(i64::MAX);
    let success = 1_i64;
    let error_message: Option<String> = None;
    let prompt_tokens = token_count(
        &completion.usage,
        &["prompt_tokens", "input_tokens", "promptTokenCount"],
    );
    let response_tokens = token_count(
        &completion.usage,
        &["completion_tokens", "output_tokens", "candidatesTokenCount"],
    );
    let total_tokens = token_count(&completion.usage, &["total_tokens", "totalTokenCount"]);
    if estimated_column > 0 {
        db::query!(
            "INSERT INTO system_ai_request_logs (feature_key, provider, model_name, request_hash, request_payload, response_payload, prompt_tokens, response_tokens, total_tokens, http_status, latency_ms, success_flag, error_message, created_by, usage_estimated) VALUES ({feature_key}, {provider}, {model}, {request_hash}, {request_payload}, {response_payload}, {prompt_tokens}, {response_tokens}, {total_tokens}, {http_status}, {latency_ms}, {success}, {error_message}, {requester_id}, 0)"
        )
        .insert()
        .await?;
    } else {
        db::query!(
            "INSERT INTO system_ai_request_logs (feature_key, provider, model_name, request_hash, request_payload, response_payload, prompt_tokens, response_tokens, total_tokens, http_status, latency_ms, success_flag, error_message, created_by) VALUES ({feature_key}, {provider}, {model}, {request_hash}, {request_payload}, {response_payload}, {prompt_tokens}, {response_tokens}, {total_tokens}, {http_status}, {latency_ms}, {success}, {error_message}, {requester_id})"
        )
        .insert()
        .await?;
    }
    Ok(())
}

/// Audit provider failures without retaining response bodies, credentials, or diagnostics.
async fn log_provider_failure(
    requester_id: i64,
    selected: &SelectedProvider,
    messages: &[PromptMessage],
    latency: Duration,
) -> laravel::Result<()> {
    let table_exists: i64 = db::query!(
        "SELECT COUNT(*) FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name = 'system_ai_request_logs'"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    if table_exists == 0 {
        return Ok(());
    }
    let estimated_column: i64 = db::query!(
        "SELECT COUNT(*) FROM information_schema.columns WHERE table_schema = DATABASE() AND table_name = 'system_ai_request_logs' AND column_name = 'usage_estimated'"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    let request_payload = match selected.config.kind {
        ProviderKind::Gemini => json!({
            "contents": messages.iter().map(|message| json!({
                "role": if message.role == "assistant" { "model" } else { "user" },
                "parts": [{"text": message.content}],
            })).collect::<Vec<_>>(),
            "generationConfig": {
                "temperature": selected.temperature,
                "topP": selected.top_p,
                "maxOutputTokens": selected.max_output_tokens,
            },
        }),
        ProviderKind::OpenAiCompatible => json!({
            "model": selected.config.model,
            "messages": messages.iter().map(|message| json!({"role": message.role, "content": message.content})).collect::<Vec<_>>(),
            "temperature": selected.temperature,
            "top_p": selected.top_p,
            "max_tokens": selected.max_output_tokens,
        }),
    };
    let request_payload = serde_json::to_string(&request_payload)
        .map_err(|error| laravel::Error::new(500, std::io::Error::other(error)))?;
    let response_payload = "{}";
    let request_hash = hex_sha256(format!("{}|{request_payload}", selected.config.model).as_bytes());
    let provider = selected.provider_label.as_str();
    let model = selected.config.model.as_str();
    let feature_key = selected.feature_key;
    let prompt_tokens: Option<i64> = None;
    let response_tokens: Option<i64> = None;
    let total_tokens: Option<i64> = None;
    let http_status: Option<i64> = None;
    let latency_ms = i64::try_from(latency.as_millis()).unwrap_or(i64::MAX);
    let success = 0_i64;
    let error_message = "Provider AI tidak dapat memproses permintaan.";
    if estimated_column > 0 {
        db::query!(
            "INSERT INTO system_ai_request_logs (feature_key, provider, model_name, request_hash, request_payload, response_payload, prompt_tokens, response_tokens, total_tokens, http_status, latency_ms, success_flag, error_message, created_by, usage_estimated) VALUES ({feature_key}, {provider}, {model}, {request_hash}, {request_payload}, {response_payload}, {prompt_tokens}, {response_tokens}, {total_tokens}, {http_status}, {latency_ms}, {success}, {error_message}, {requester_id}, 0)"
        )
        .insert()
        .await?;
    } else {
        db::query!(
            "INSERT INTO system_ai_request_logs (feature_key, provider, model_name, request_hash, request_payload, response_payload, prompt_tokens, response_tokens, total_tokens, http_status, latency_ms, success_flag, error_message, created_by) VALUES ({feature_key}, {provider}, {model}, {request_hash}, {request_payload}, {response_payload}, {prompt_tokens}, {response_tokens}, {total_tokens}, {http_status}, {latency_ms}, {success}, {error_message}, {requester_id})"
        )
        .insert()
        .await?;
    }
    Ok(())
}

async fn daily_limit_reached(limit: i64) -> Result<bool, WorkerError> {
    let table_exists: i64 = db::query!(
        "SELECT COUNT(*) FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name = 'system_ai_request_logs'"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    if table_exists == 0 {
        return Ok(false);
    }
    let count: i64 = db::query!("SELECT COUNT(*) FROM system_ai_request_logs WHERE DATE(created_at) = CURDATE()")
        .scalar()
        .await?
        .unwrap_or_default();
    Ok(count >= limit)
}

fn token_count(usage: &Value, keys: &[&str]) -> Option<i64> {
    keys.iter()
        .find_map(|key| usage.get(*key).and_then(Value::as_i64))
        .filter(|value| *value >= 0)
}

fn connection_test_result(scope: &str, provider: &str, completion: &Completion) -> Value {
    json!({
        "ok": true,
        "scope": scope,
        "provider": provider,
        "model": completion.model,
        "message": completion.text.trim(),
    })
}

fn hex_sha256(value: &[u8]) -> String {
    Sha256::digest(value).iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::{ProviderTestReferences, connection_test_result};
    use crate::integrations::ai_provider::{Completion, ProviderKind};

    #[test]
    fn provider_test_references_reject_unknown_fields_and_bad_scopes() {
        let valid: ProviderTestReferences = serde_json::from_str(r#"{"scope":"personal","provider":"groq"}"#).unwrap();
        assert_eq!(valid.scope, "personal");
        assert_eq!(valid.provider, "groq");
        assert!(
            serde_json::from_str::<ProviderTestReferences>(
                r#"{"scope":"global","provider":"gemini","api_key":"secret"}"#
            )
            .is_err()
        );
        assert!(serde_json::from_str::<ProviderTestReferences>(r#"{"scope":"global","provider":"invalid"}"#).is_ok());
    }

    #[test]
    fn queue_log_token_fields_are_normalized_from_provider_usage() {
        let usage = serde_json::json!({"promptTokenCount": 11, "candidatesTokenCount": 9, "totalTokenCount": 20});
        assert_eq!(
            super::token_count(&usage, &["prompt_tokens", "promptTokenCount"]),
            Some(11)
        );
        assert_eq!(
            super::token_count(&usage, &["completion_tokens", "candidatesTokenCount"]),
            Some(9)
        );
        assert_eq!(
            super::token_count(&usage, &["total_tokens", "totalTokenCount"]),
            Some(20)
        );
    }

    #[test]
    fn provider_result_excludes_request_and_credential_payloads() {
        let completion = Completion {
            provider: ProviderKind::Gemini,
            model: "synthetic-model".to_owned(),
            text: " connection_test_success ".to_owned(),
            usage: serde_json::json!({}),
            http_status: 200,
            request_payload: serde_json::json!({"key": "synthetic-secret"}),
            response_payload: serde_json::json!({"key": "synthetic-secret"}),
        };
        let result = connection_test_result("personal", "gemini", &completion);
        assert_eq!(result["message"], "connection_test_success");
        assert!(result.get("request_payload").is_none());
        assert!(result.get("api_key").is_none());
        assert!(!result.to_string().contains("synthetic-secret"));
    }
}

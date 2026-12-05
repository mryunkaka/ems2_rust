use laravel::auth::Auth;
use laravel::db;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::time::Duration;

use crate::models::User;

#[derive(laravel::db::FromRow)]
struct RawUsageLog {
    id: i64,
    feature_key: String,
    provider: String,
    model_name: String,
    prompt_tokens: Option<i64>,
    response_tokens: Option<i64>,
    total_tokens: Option<i64>,
    usage_estimated: Option<i64>,
    success_flag: i64,
    created_by: Option<i64>,
    created_at: String,
    request_payload: Option<String>,
    response_payload: Option<String>,
    user_name: Option<String>,
}

#[derive(Clone, Serialize)]
struct UsageLog {
    id: i64,
    feature_key: String,
    purpose_label: String,
    provider: String,
    model_name: String,
    prompt_tokens: Option<i64>,
    response_tokens: Option<i64>,
    total_tokens: Option<i64>,
    prompt_tokens_estimated: bool,
    response_tokens_estimated: bool,
    total_tokens_estimated: bool,
    success: bool,
    created_by: Option<i64>,
    user_name: String,
    created_at: String,
}

#[derive(Serialize)]
struct UsageHistory {
    available: bool,
    request_count: i64,
    total_tokens: i64,
    latest: Option<UsageLog>,
    logs: Vec<UsageLog>,
}

pub async fn index(auth: Auth<User>, request: Request) -> Response {
    let Some(user) = (match auth.user().await {
        Ok(user) => user,
        Err(_) => {
            tracing::error!("AI usage monitor authentication lookup failed");
            return error_response(500);
        }
    }) else {
        return error_response(401);
    };
    if !crate::authorization::is_programmer_roxwood(Some(&user.full_name)) {
        return error_response(403);
    }

    let key = format!("ems2:ai-usage-monitor:user:{}:ip:{}", user.id, request.ip());
    match rate_limit::attempt(&key, Limit::per(30, Duration::from_secs(60))).await {
        Ok(Ok(_)) => {}
        Ok(Err(blocked)) => {
            let retry_after: Duration = blocked.retry_after().into();
            let retry_after = retry_after.as_secs().max(1);
            return Json(json!({
                "ok": false,
                "error": "Riwayat penggunaan AI dipanggil terlalu sering.",
                "retry_after": retry_after,
            }))
            .into_response()
            .with_status(429)
            .with_header("retry-after", retry_after.to_string())
            .with_header("cache-control", "no-store, no-cache, must-revalidate, max-age=0");
        }
        Err(_) => {
            tracing::error!("AI usage monitor rate-limit check failed");
            return error_response(503);
        }
    }

    let table_count: i64 = match db::query!("SELECT COUNT(*) FROM information_schema.TABLES WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'system_ai_request_logs'")
        .scalar()
        .await
    {
        Ok(count) => count.unwrap_or_default(),
        Err(_) => {
            tracing::error!("AI usage monitor schema lookup failed");
            return error_response(500);
        }
    };
    if table_count == 0 {
        return history_response(UsageHistory {
            available: false,
            request_count: 0,
            total_tokens: 0,
            latest: None,
            logs: Vec::new(),
        });
    }

    let has_estimated_column: i64 = match db::query!("SELECT COUNT(*) FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'system_ai_request_logs' AND COLUMN_NAME = 'usage_estimated'")
        .scalar()
        .await
    {
        Ok(count) => count.unwrap_or_default(),
        Err(_) => {
            tracing::error!("AI usage monitor column lookup failed");
            return error_response(500);
        }
    };
    let rows: laravel::Result<Vec<RawUsageLog>> = if has_estimated_column > 0 {
        db::query!("SELECT l.id, l.feature_key, l.provider, l.model_name, l.prompt_tokens, l.response_tokens, l.total_tokens, l.usage_estimated, l.success_flag, l.created_by, DATE_FORMAT(l.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, l.request_payload, l.response_payload, u.full_name AS user_name FROM system_ai_request_logs l LEFT JOIN user_rh u ON u.id = l.created_by ORDER BY l.created_at DESC, l.id DESC")
            .select_as()
            .await
    } else {
        db::query!("SELECT l.id, l.feature_key, l.provider, l.model_name, l.prompt_tokens, l.response_tokens, l.total_tokens, 0 AS usage_estimated, l.success_flag, l.created_by, DATE_FORMAT(l.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, l.request_payload, l.response_payload, u.full_name AS user_name FROM system_ai_request_logs l LEFT JOIN user_rh u ON u.id = l.created_by ORDER BY l.created_at DESC, l.id DESC")
            .select_as()
            .await
    };
    let rows = match rows {
        Ok(rows) => rows,
        Err(_) => {
            tracing::error!("AI usage monitor log query failed");
            return error_response(503);
        }
    };
    let logs = rows
        .into_iter()
        .map(|row| resolve_log(row, has_estimated_column > 0))
        .collect::<Vec<_>>();
    let request_count = i64::try_from(logs.len()).unwrap_or(i64::MAX);
    let total_tokens = logs
        .iter()
        .filter_map(|log| log.total_tokens)
        .fold(0_i64, i64::saturating_add);
    let latest = logs.first().cloned();
    history_response(UsageHistory {
        available: true,
        request_count,
        total_tokens,
        latest,
        logs,
    })
}

fn resolve_log(row: RawUsageLog, has_estimated_column: bool) -> UsageLog {
    let mut prompt_tokens = row.prompt_tokens.filter(|value| *value >= 0);
    let mut response_tokens = row.response_tokens.filter(|value| *value >= 0);
    let mut total_tokens = row.total_tokens.filter(|value| *value >= 0);
    let mut prompt_estimated = has_estimated_column && row.usage_estimated.unwrap_or_default() != 0;
    let mut response_estimated = prompt_estimated;
    let (request_usage, parsed_request_text, _) = read_payload(row.request_payload.as_deref());
    let (response_usage, parsed_response_request_text, parsed_response_text) =
        read_payload(row.response_payload.as_deref());
    let usage = if request_usage.is_empty() {
        response_usage
    } else {
        request_usage
    };
    let request_text = if !parsed_request_text.is_empty() {
        parsed_request_text
    } else {
        parsed_response_request_text
    };
    let response_text = parsed_response_text;

    let provider_usage_available = !usage.is_empty();
    if !has_estimated_column
        && !provider_usage_available
        && (row.provider.to_ascii_lowercase().contains("9router")
            || row.provider.to_ascii_lowercase().contains("custom")
            || row.provider.to_ascii_lowercase().contains("compatible"))
    {
        prompt_estimated |= prompt_tokens.is_some();
        response_estimated |= response_tokens.is_some();
    }

    if prompt_tokens.is_none() || response_tokens.is_none() {
        prompt_tokens = prompt_tokens.or_else(|| {
            token_value(
                &usage,
                &["prompt_tokens", "input_tokens", "promptTokenCount", "inputTokenCount"],
            )
        });
        response_tokens = response_tokens.or_else(|| {
            token_value(
                &usage,
                &[
                    "completion_tokens",
                    "output_tokens",
                    "candidatesTokenCount",
                    "completionTokenCount",
                ],
            )
        });
        total_tokens = total_tokens.or_else(|| token_value(&usage, &["total_tokens", "totalTokenCount"]));
        if prompt_tokens.is_none() {
            prompt_tokens = estimate_tokens(&request_text);
            prompt_estimated = prompt_tokens.is_some();
        }
        if response_tokens.is_none() {
            response_tokens = estimate_tokens(&response_text);
            if response_tokens.is_none() {
                let raw_response = row.response_payload.as_deref().unwrap_or_default();
                let lower = raw_response.to_ascii_lowercase();
                let looks_like_completion = raw_response.to_ascii_lowercase().contains("\"choices\"")
                    || raw_response
                        .lines()
                        .any(|line| line.trim_start().starts_with("data: {\"choices\""));
                if looks_like_completion && !lower.contains("\"error\"") {
                    response_tokens = estimate_tokens(raw_response);
                }
            }
            response_estimated = response_tokens.is_some();
        }
    }
    if total_tokens.is_none() {
        total_tokens = prompt_tokens
            .zip(response_tokens)
            .map(|(input, output)| input.saturating_add(output));
    }

    let created_by = row.created_by;
    let user_name = row
        .user_name
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| format!("User #{}", created_by.unwrap_or_default()));
    UsageLog {
        id: row.id,
        purpose_label: purpose_label(&row.feature_key),
        feature_key: row.feature_key,
        provider: row.provider,
        model_name: row.model_name,
        prompt_tokens,
        response_tokens,
        total_tokens,
        prompt_tokens_estimated: prompt_estimated,
        response_tokens_estimated: response_estimated,
        total_tokens_estimated: prompt_estimated || response_estimated,
        success: row.success_flag == 1,
        created_by,
        user_name,
        created_at: row.created_at,
    }
}

fn read_payload(raw: Option<&str>) -> (Map<String, Value>, String, String) {
    let Some(raw) = raw.filter(|raw| !raw.trim().is_empty()) else {
        return (Map::new(), String::new(), String::new());
    };
    let decoded = serde_json::from_str::<Value>(raw).or_else(|_| {
        let cleaned = raw.trim().strip_suffix("data: [DONE]").unwrap_or(raw.trim()).trim();
        serde_json::from_str::<Value>(cleaned)
    });
    if let Ok(value) = decoded {
        return extract_payload(&value);
    }

    let mut usage = Map::new();
    let mut response_text = String::new();
    for line in raw.lines().map(str::trim) {
        let Some(event) = line.strip_prefix("data:") else {
            continue;
        };
        if let Ok(value) = serde_json::from_str::<Value>(event.trim()) {
            if let Some(event_usage) = value.get("usage").and_then(Value::as_object) {
                usage = event_usage.clone();
            }
            let (_, _, event_text) = extract_payload(&value);
            response_text.push_str(&event_text);
        }
    }
    (usage, String::new(), response_text)
}

fn extract_payload(value: &Value) -> (Map<String, Value>, String, String) {
    let usage = value
        .get("usage")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let request_text = value.get("messages").map(extract_text).unwrap_or_default();
    let response_text = value
        .get("choices")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|choice| {
            choice
                .pointer("/message/content")
                .or_else(|| choice.pointer("/delta/content"))
                .map(extract_text)
                .unwrap_or_default()
        })
        .collect::<String>();
    (usage, request_text, response_text)
}

fn extract_text(value: &Value) -> String {
    if let Some(text) = value.as_str() {
        return text.to_owned();
    }
    let mut text = String::new();
    if let Some(object) = value.as_object() {
        for key in ["content", "text", "parts", "messages", "message", "choices", "delta"] {
            if let Some(value) = object.get(key) {
                text.push_str(&extract_text(value));
            }
        }
    }
    if let Some(items) = value.as_array() {
        for item in items {
            text.push_str(&extract_text(item));
        }
    }
    text
}

fn token_value(usage: &Map<String, Value>, keys: &[&str]) -> Option<i64> {
    keys.iter().find_map(|key| {
        let value = usage.get(*key)?;
        let count = value.as_i64().or_else(|| value.as_str()?.parse::<i64>().ok())?;
        Some(count.max(0))
    })
}

fn estimate_tokens(text: &str) -> Option<i64> {
    let characters = text.trim().chars().count();
    (characters > 0).then(|| i64::try_from(characters.div_ceil(4).max(1)).unwrap_or(i64::MAX))
}

fn purpose_label(feature_key: &str) -> String {
    let key = feature_key.trim().to_ascii_lowercase();
    match key.as_str() {
        "roxy_chat" => return "Chat Roxy".to_owned(),
        "roxy_chat_deep_research" => return "Riset mendalam Roxy".to_owned(),
        "work_anniversary_greeting" => return "Ucapan masa kerja".to_owned(),
        "work_anniversary_image" => return "Gambar ucapan masa kerja".to_owned(),
        "training_group_identity_generator" => return "Pembuatan identitas kelompok training".to_owned(),
        "interview_question_pack" => return "Pembuatan pertanyaan interview".to_owned(),
        "clinical_medical_record_validation" => return "Audit rekam medis".to_owned(),
        "clinical_medical_record_validation_dummy" => return "Uji dummy audit rekam medis".to_owned(),
        _ => {}
    }
    if key.starts_with("candidate_summary_") {
        return if key.contains("assistant_manager") {
            "Ringkasan kandidat assistant manager".to_owned()
        } else {
            "Ringkasan kandidat medis".to_owned()
        };
    }
    if key.contains("assessment_audit") {
        return if key.contains("assistant_manager") {
            "Audit assessment assistant manager".to_owned()
        } else {
            "Audit assessment kandidat medis".to_owned()
        };
    }
    if key.contains("interview") {
        return "Keperluan interview kandidat".to_owned();
    }
    key.replace(['_', '-'], " ")
        .split_whitespace()
        .map(|word| {
            let mut chars = word.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().collect::<String>() + chars.as_str())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn history_response(history: UsageHistory) -> Response {
    Json(json!({
        "ok": true,
        "available": history.available,
        "request_count": history.request_count,
        "total_tokens": history.total_tokens,
        "latest": history.latest,
        "logs": history.logs,
    }))
    .into_response()
    .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
    .with_header("pragma", "no-cache")
}

fn error_response(status: u16) -> Response {
    Json(json!({ "ok": false, "error": "Riwayat penggunaan AI belum dapat dimuat." }))
        .into_response()
        .with_status(status)
        .with_header("cache-control", "no-store, no-cache, must-revalidate, max-age=0")
}

#[cfg(test)]
mod tests {
    use super::{RawUsageLog, estimate_tokens, extract_text, purpose_label, read_payload, resolve_log};
    use serde_json::json;

    fn raw_log(request: Option<String>, response: Option<String>) -> RawUsageLog {
        RawUsageLog {
            id: 1,
            feature_key: "clinical_medical_record_validation".to_owned(),
            provider: "gemini".to_owned(),
            model_name: "synthetic-model".to_owned(),
            prompt_tokens: None,
            response_tokens: None,
            total_tokens: None,
            usage_estimated: Some(0),
            success_flag: 1,
            created_by: Some(8),
            created_at: "2026-12-05 10:00:00".to_owned(),
            request_payload: request,
            response_payload: response,
            user_name: Some("Synthetic User".to_owned()),
        }
    }

    #[test]
    fn extracts_provider_usage_and_never_projects_prompt_or_response_payloads() {
        let row = raw_log(
            Some(r#"{"messages":[{"role":"user","content":"synthetic prompt text"}]}"#.to_owned()),
            Some(r#"{"usage":{"prompt_tokens":7,"completion_tokens":4,"total_tokens":11},"choices":[{"message":{"content":"synthetic response"}}]}"#.to_owned()),
        );
        let log = resolve_log(row, true);
        assert_eq!(log.prompt_tokens, Some(7));
        assert_eq!(log.response_tokens, Some(4));
        assert_eq!(log.total_tokens, Some(11));
        assert_eq!(log.purpose_label, "Audit rekam medis");
        assert!(!serde_json::to_string(&log).unwrap().contains("synthetic prompt"));
        assert!(!serde_json::to_string(&log).unwrap().contains("synthetic response"));
    }

    #[test]
    fn estimates_missing_counts_from_unicode_text_and_sse_responses() {
        let (usage, prompt, response) = read_payload(Some(
            "data: {\"choices\":[{\"delta\":{\"content\":\"hasil\"}}]}\ndata: [DONE]",
        ));
        assert!(usage.is_empty());
        assert!(prompt.is_empty());
        assert_eq!(response, "hasil");
        assert_eq!(estimate_tokens("ééééé"), Some(2));
        assert_eq!(extract_text(&json!({"messages":[{"content":"empat"}]})), "empat");
    }

    #[test]
    fn preserves_known_usage_labels_and_labels_unmapped_features() {
        assert_eq!(
            purpose_label("candidate_summary_assistant_manager"),
            "Ringkasan kandidat assistant manager"
        );
        assert_eq!(purpose_label("new_feature-key"), "New Feature Key");
    }
}

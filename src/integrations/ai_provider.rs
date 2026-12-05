use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use serde_json::{Value, json};
use url::{Host, Url};

const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
const MAX_REQUEST_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderKind {
    Gemini,
    OpenAiCompatible,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderConfig {
    pub kind: ProviderKind,
    pub endpoint: String,
    pub api_key: String,
    pub model: String,
    pub timeout_seconds: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Completion {
    pub provider: ProviderKind,
    pub model: String,
    pub text: String,
    pub usage: Value,
    pub http_status: u16,
    pub request_payload: Value,
    pub response_payload: Value,
}

#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    #[error("Konfigurasi provider AI tidak valid.")]
    InvalidConfiguration,
    #[error("Endpoint provider harus menggunakan HTTPS publik.")]
    UnsafeEndpoint,
    #[error("Provider AI tidak dapat dijangkau.")]
    Transport,
    #[error("Provider AI mengembalikan respons yang terlalu besar.")]
    ResponseTooLarge,
    #[error("Provider AI menolak atau gagal memproses permintaan.")]
    ProviderRejected,
    #[error("Provider AI tidak mengembalikan teks jawaban yang lengkap.")]
    IncompleteResponse,
}

pub async fn generate(
    config: &ProviderConfig,
    messages: &[PromptMessage],
    temperature: f64,
    top_p: f64,
    max_output_tokens: u32,
    response_schema: Option<&Value>,
) -> Result<Completion, ProviderError> {
    validate_config(config, messages)?;
    let endpoint = endpoint_url(config)?;
    let resolution = resolve_public_endpoint(&endpoint).await?;
    let host = endpoint.host_str().ok_or(ProviderError::UnsafeEndpoint)?;
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(config.timeout_seconds.clamp(5, 120)))
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .resolve_to_addrs(host, &resolution)
        .build()
        .map_err(|_| ProviderError::Transport)?;

    let payload = request_payload(config, messages, temperature, top_p, max_output_tokens, response_schema);
    let body = serde_json::to_vec(&payload).map_err(|_| ProviderError::InvalidConfiguration)?;
    if body.len() > MAX_REQUEST_BYTES {
        return Err(ProviderError::InvalidConfiguration);
    }
    let mut request = client
        .post(endpoint)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .body(body);
    let api_key = config.api_key.trim();
    if !api_key.is_empty() {
        request = match config.kind {
            ProviderKind::Gemini => request.header("x-goog-api-key", api_key),
            ProviderKind::OpenAiCompatible => request.bearer_auth(api_key),
        };
    }
    let mut response = request.send().await.map_err(|_| ProviderError::Transport)?;
    if response
        .content_length()
        .is_some_and(|length| length > MAX_RESPONSE_BYTES as u64)
    {
        return Err(ProviderError::ResponseTooLarge);
    }
    let status = response.status();
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| ProviderError::Transport)? {
        if body.len().saturating_add(chunk.len()) > MAX_RESPONSE_BYTES {
            return Err(ProviderError::ResponseTooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    if !status.is_success() {
        return Err(ProviderError::ProviderRejected);
    }
    let text_body = std::str::from_utf8(&body).map_err(|_| ProviderError::IncompleteResponse)?;
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    let (mut text, usage, mut response_payload, complete) = parse_response(config.kind, text_body, content_type)?;
    if !complete || text.trim().is_empty() {
        return Err(ProviderError::IncompleteResponse);
    }
    if !api_key.is_empty() {
        text = text.replace(api_key, "[REDACTED]");
        redact_json(&mut response_payload, api_key);
    }
    Ok(Completion {
        provider: config.kind,
        model: config.model.clone(),
        text,
        usage,
        http_status: status.as_u16(),
        request_payload: payload,
        response_payload,
    })
}

fn validate_config(config: &ProviderConfig, messages: &[PromptMessage]) -> Result<(), ProviderError> {
    let model_characters_valid = config.model.chars().all(|character| {
        character.is_ascii_alphanumeric()
            || matches!(character, '.' | '_' | '-')
            || (config.kind == ProviderKind::OpenAiCompatible && character == '/')
    });
    let model_valid = !config.model.trim().is_empty() && config.model.len() <= 100 && model_characters_valid;
    if !model_valid || messages.is_empty() || messages.iter().all(|message| message.content.trim().is_empty()) {
        return Err(ProviderError::InvalidConfiguration);
    }
    Ok(())
}

fn endpoint_url(config: &ProviderConfig) -> Result<Url, ProviderError> {
    let mut endpoint = Url::parse(config.endpoint.trim()).map_err(|_| ProviderError::UnsafeEndpoint)?;
    if endpoint.scheme() != "https"
        || endpoint.username() != ""
        || endpoint.password().is_some()
        || endpoint.query().is_some()
        || endpoint.fragment().is_some()
    {
        return Err(ProviderError::UnsafeEndpoint);
    }
    if let Some(Host::Domain(host)) = endpoint.host() {
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        if ["localhost", "local", "internal", "test", "invalid", "example"]
            .iter()
            .any(|suffix| host == *suffix || host.ends_with(&format!(".{suffix}")))
        {
            return Err(ProviderError::UnsafeEndpoint);
        }
    }
    let mut path = endpoint.path().trim_end_matches('/').to_owned();
    match config.kind {
        ProviderKind::Gemini => {
            path.push_str("/models/");
            path.push_str(&config.model);
            path.push_str(":generateContent");
        }
        ProviderKind::OpenAiCompatible => {
            if !path.to_ascii_lowercase().ends_with("/chat/completions") {
                path.push_str("/chat/completions");
            }
        }
    }
    endpoint.set_path(&path);
    Ok(endpoint)
}

async fn resolve_public_endpoint(endpoint: &Url) -> Result<Vec<SocketAddr>, ProviderError> {
    let port = endpoint.port_or_known_default().ok_or(ProviderError::UnsafeEndpoint)?;
    let addresses = match endpoint.host().ok_or(ProviderError::UnsafeEndpoint)? {
        Host::Ipv4(address) => vec![SocketAddr::new(IpAddr::V4(address), port)],
        Host::Ipv6(address) => vec![SocketAddr::new(IpAddr::V6(address), port)],
        Host::Domain(domain) => tokio::net::lookup_host((domain, port))
            .await
            .map_err(|_| ProviderError::UnsafeEndpoint)?
            .collect(),
    };
    if addresses.is_empty() || addresses.iter().any(|address| !is_public_ip(address.ip())) {
        return Err(ProviderError::UnsafeEndpoint);
    }
    Ok(addresses)
}

fn is_public_ip(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => {
            let [a, b, c, _] = address.octets();
            !address.is_private()
                && !address.is_loopback()
                && !address.is_link_local()
                && !address.is_broadcast()
                && !address.is_unspecified()
                && !address.is_multicast()
                && a != 0
                && !(a == 100 && (64..=127).contains(&b))
                && !(a == 192 && b == 0 && c == 0)
                && !(a == 192 && b == 0 && c == 2)
                && !(a == 192 && b == 88 && c == 99)
                && !(a == 198 && (b == 18 || b == 19))
                && !(a == 198 && b == 51 && c == 100)
                && !(a == 203 && b == 0 && c == 113)
                && a < 224
        }
        IpAddr::V6(address) => {
            let octets = address.octets();
            let global_unicast = octets[0] & 0xe0 == 0x20;
            let protocol_assignment = octets[0] == 0x20 && octets[1] == 0x01 && octets[2] == 0x00 && octets[3] <= 0x01;
            let six_to_four = octets[0] == 0x20 && octets[1] == 0x02;
            global_unicast
                && !address.is_loopback()
                && !address.is_unspecified()
                && !address.is_multicast()
                && !(octets[0] == 0x20 && octets[1] == 0x01 && octets[2] == 0x0d && octets[3] == 0xb8)
                && !protocol_assignment
                && !six_to_four
        }
    }
}

fn request_payload(
    config: &ProviderConfig,
    messages: &[PromptMessage],
    temperature: f64,
    top_p: f64,
    max_output_tokens: u32,
    response_schema: Option<&Value>,
) -> Value {
    let temperature = temperature.clamp(0.0, 2.0);
    let top_p = top_p.clamp(0.0, 1.0);
    let max_output_tokens = max_output_tokens.clamp(256, 16_384);
    match config.kind {
        ProviderKind::Gemini => {
            let contents = messages
                .iter()
                .map(|message| {
                    let role = if message.role.eq_ignore_ascii_case("assistant")
                        || message.role.eq_ignore_ascii_case("model")
                    {
                        "model"
                    } else {
                        "user"
                    };
                    json!({"role": role, "parts": [{"text": message.content}]})
                })
                .collect::<Vec<_>>();
            let mut generation = json!({
                "temperature": temperature,
                "topP": top_p,
                "topK": 40,
                "maxOutputTokens": max_output_tokens,
                "responseMimeType": "application/json",
            });
            if let Some(schema) = response_schema {
                generation["responseSchema"] = schema.clone();
            }
            json!({"contents": contents, "generationConfig": generation})
        }
        ProviderKind::OpenAiCompatible => {
            let messages = messages
                .iter()
                .map(|message| {
                    let role = match message.role.to_ascii_lowercase().as_str() {
                        "system" | "assistant" => message.role.to_ascii_lowercase(),
                        _ => "user".to_owned(),
                    };
                    json!({"role": role, "content": message.content})
                })
                .collect::<Vec<_>>();
            json!({
                "model": config.model,
                "messages": messages,
                "temperature": temperature,
                "top_p": top_p,
                "max_tokens": max_output_tokens,
                "response_format": {"type": "json_object"},
            })
        }
    }
}

fn parse_response(
    kind: ProviderKind,
    body: &str,
    content_type: &str,
) -> Result<(String, Value, Value, bool), ProviderError> {
    match kind {
        ProviderKind::Gemini => {
            let response: Value = serde_json::from_str(body).map_err(|_| ProviderError::IncompleteResponse)?;
            let text = response
                .pointer("/candidates/0/content/parts")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|part| part.get("text").and_then(Value::as_str))
                .collect::<String>();
            let usage = response.get("usageMetadata").cloned().unwrap_or_else(|| json!({}));
            let finish_reason = response
                .pointer("/candidates/0/finishReason")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let complete = !finish_reason.eq_ignore_ascii_case("MAX_TOKENS");
            Ok((text, usage, response, complete))
        }
        ProviderKind::OpenAiCompatible => parse_openai_response(body, content_type),
    }
}

fn parse_openai_response(body: &str, content_type: &str) -> Result<(String, Value, Value, bool), ProviderError> {
    if let Ok(response) = serde_json::from_str::<Value>(body) {
        let text = completion_text(response.pointer("/choices/0/message/content"));
        let finish_reason = response
            .pointer("/choices/0/finish_reason")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let usage = response.get("usage").cloned().unwrap_or_else(|| json!({}));
        let complete = !finish_reason.eq_ignore_ascii_case("length") && !text.trim().is_empty();
        return Ok((text, usage, response, complete));
    }
    if !content_type.to_ascii_lowercase().contains("text/event-stream") && !body.trim_start().starts_with("data:") {
        return Err(ProviderError::IncompleteResponse);
    }
    let mut chunks = Vec::new();
    let mut usage = json!({});
    let mut finished = false;
    for line in body.lines().map(str::trim) {
        let Some(data) = line.strip_prefix("data:").map(str::trim) else {
            continue;
        };
        if data.is_empty() || data == "[DONE]" {
            continue;
        }
        let Ok(event) = serde_json::from_str::<Value>(data) else {
            continue;
        };
        if let Some(event_usage) = event.get("usage") {
            usage = event_usage.clone();
        }
        if let Some(choices) = event.get("choices").and_then(Value::as_array) {
            for choice in choices {
                let content = choice
                    .pointer("/delta/content")
                    .or_else(|| choice.pointer("/message/content"));
                let text = completion_text(content);
                if !text.is_empty() {
                    chunks.push(text);
                }
                if choice
                    .get("finish_reason")
                    .and_then(Value::as_str)
                    .is_some_and(|reason| !reason.is_empty())
                {
                    finished = true;
                }
            }
        }
    }
    let text = chunks.concat();
    Ok((text.clone(), usage, json!({"stream_text": text}), finished))
}

fn completion_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|part| part.get("text").and_then(Value::as_str))
            .collect::<String>(),
        _ => String::new(),
    }
}

fn redact_json(value: &mut Value, secret: &str) {
    match value {
        Value::String(text) => *text = text.replace(secret, "[REDACTED]"),
        Value::Array(values) => values.iter_mut().for_each(|value| redact_json(value, secret)),
        Value::Object(values) => values.values_mut().for_each(|value| redact_json(value, secret)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{
        PromptMessage, ProviderConfig, ProviderError, ProviderKind, endpoint_url, is_public_ip, parse_response,
        redact_json, request_payload, validate_config,
    };

    fn config(kind: ProviderKind, endpoint: &str) -> ProviderConfig {
        ProviderConfig {
            kind,
            endpoint: endpoint.to_owned(),
            api_key: "synthetic-secret".to_owned(),
            model: "synthetic-model".to_owned(),
            timeout_seconds: 30,
        }
    }

    #[test]
    fn endpoint_is_https_and_credentials_or_query_are_rejected() {
        assert!(matches!(
            endpoint_url(&config(ProviderKind::OpenAiCompatible, "http://example.com/v1")),
            Err(ProviderError::UnsafeEndpoint)
        ));
        assert!(matches!(
            endpoint_url(&config(
                ProviderKind::OpenAiCompatible,
                "https://user:pass@example.com/v1"
            )),
            Err(ProviderError::UnsafeEndpoint)
        ));
        assert!(matches!(
            endpoint_url(&config(
                ProviderKind::OpenAiCompatible,
                "https://example.com/v1?token=secret"
            )),
            Err(ProviderError::UnsafeEndpoint)
        ));
        assert_eq!(
            endpoint_url(&config(ProviderKind::OpenAiCompatible, "https://api.example.com/v1"))
                .unwrap()
                .path(),
            "/v1/chat/completions"
        );
        assert!(matches!(
            endpoint_url(&config(ProviderKind::OpenAiCompatible, "https://api.localhost/v1")),
            Err(ProviderError::UnsafeEndpoint)
        ));
    }

    #[test]
    fn private_and_special_ip_ranges_are_rejected() {
        for address in [
            "127.0.0.1",
            "10.0.0.1",
            "172.20.0.1",
            "192.168.1.2",
            "100.64.0.1",
            "203.0.113.9",
            "::1",
            "fc00::1",
            "fe80::1",
            "2001:db8::1",
        ] {
            assert!(!is_public_ip(address.parse().unwrap()), "{address} must not be public");
        }
        for address in ["8.8.8.8", "1.1.1.1", "2606:4700:4700::1111"] {
            assert!(is_public_ip(address.parse().unwrap()), "{address} must be public");
        }
    }

    #[test]
    fn gemini_request_maps_roles_and_attaches_structured_output_schema() {
        let messages = [
            PromptMessage {
                role: "system".to_owned(),
                content: "synthetic system".to_owned(),
            },
            PromptMessage {
                role: "assistant".to_owned(),
                content: "synthetic assistant".to_owned(),
            },
        ];
        let schema = json!({"type": "OBJECT", "properties": {"ok": {"type": "BOOLEAN"}}});
        let payload = request_payload(
            &config(ProviderKind::Gemini, "https://example.com/v1beta"),
            &messages,
            3.0,
            -1.0,
            20000,
            Some(&schema),
        );
        assert_eq!(payload["contents"][0]["role"], "user");
        assert_eq!(payload["contents"][1]["role"], "model");
        assert_eq!(payload["generationConfig"]["temperature"], 2.0);
        assert_eq!(payload["generationConfig"]["topP"], 0.0);
        assert_eq!(payload["generationConfig"]["maxOutputTokens"], 16384);
        assert_eq!(payload["generationConfig"]["responseSchema"], schema);
    }

    #[test]
    fn compatible_provider_extracts_json_and_sse_text_and_usage() {
        let json_body = r#"{"choices":[{"message":{"content":"{\"ok\":true}"},"finish_reason":"stop"}],"usage":{"prompt_tokens":4,"completion_tokens":3,"total_tokens":7}}"#;
        let (text, usage, _, complete) =
            parse_response(ProviderKind::OpenAiCompatible, json_body, "application/json").unwrap();
        assert_eq!(text, r#"{"ok":true}"#);
        assert_eq!(usage["total_tokens"], 7);
        assert!(complete);

        let stream = "data: {\"choices\":[{\"delta\":{\"content\":\"{\\\"ok\\\":\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"true}\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n";
        let (text, _, _, complete) =
            parse_response(ProviderKind::OpenAiCompatible, stream, "text/event-stream").unwrap();
        assert_eq!(text, r#"{"ok":true}"#);
        assert!(complete);
    }

    #[test]
    fn incomplete_sse_and_truncated_json_are_not_successful_completions() {
        let stream = "data: {\"choices\":[{\"delta\":{\"content\":\"partial\"}}]}\n";
        let (_, _, _, complete) = parse_response(ProviderKind::OpenAiCompatible, stream, "text/event-stream").unwrap();
        assert!(!complete);
        let truncated = r#"{"choices":[{"message":{"content":"partial"},"finish_reason":"length"}]}"#;
        let (_, _, _, complete) =
            parse_response(ProviderKind::OpenAiCompatible, truncated, "application/json").unwrap();
        assert!(!complete);
    }

    #[test]
    fn gemini_max_token_responses_are_marked_incomplete() {
        let response = r#"{"candidates":[{"content":{"parts":[{"text":"partial"}]},"finishReason":"MAX_TOKENS"}]}"#;
        let (_, _, _, complete) = parse_response(ProviderKind::Gemini, response, "application/json").unwrap();
        assert!(!complete);
    }

    #[test]
    fn blank_prompts_and_unsafe_model_names_are_rejected() {
        let mut cfg = config(ProviderKind::Gemini, "https://example.com/v1beta");
        let messages = [PromptMessage {
            role: "user".to_owned(),
            content: " ".to_owned(),
        }];
        assert!(matches!(
            validate_config(&cfg, &messages),
            Err(ProviderError::InvalidConfiguration)
        ));
        cfg.model = "model/../../secret".to_owned();
        let messages = [PromptMessage {
            role: "user".to_owned(),
            content: "synthetic prompt".to_owned(),
        }];
        assert!(matches!(
            validate_config(&cfg, &messages),
            Err(ProviderError::InvalidConfiguration)
        ));
    }

    #[test]
    fn provider_secret_is_redacted_from_response_payloads() {
        let mut response = json!({"message": "key=synthetic-secret", "nested": ["synthetic-secret"]});
        redact_json(&mut response, "synthetic-secret");
        assert_eq!(response, json!({"message": "key=[REDACTED]", "nested": ["[REDACTED]"]}));
    }
}

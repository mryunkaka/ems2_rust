use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use laravel::auth::Authenticated;
use laravel::db;
use laravel::http::UploadedFile;
use laravel::http::client::{self, Attachment};
use laravel::prelude::*;
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::models::UserRh;

const OCR_ENDPOINT: &str = "https://api.ocr.space/parse/image";
const OCR_AAD: &[u8] = b"ems-ocr-api-key-v1";

#[laravel::input]
#[validate(authenticated)]
pub struct ScanIdentity {
    #[validate(required, image, max_kilobytes(8192))]
    pub(crate) identity_image: UploadedFile,
}

#[derive(Serialize)]
pub struct IdentityOcrResult {
    citizen_id: Option<String>,
    name: Option<String>,
    first_name: Option<String>,
    last_name: Option<String>,
    dob: Option<String>,
    sex: Option<String>,
    nationality: Option<String>,
    raw_text: String,
    message: String,
}

#[derive(Deserialize, Serialize)]
struct OcrEnvelope {
    v: u8,
    iv: String,
    tag: String,
    data: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ProviderResponse {
    is_errored_on_processing: Option<bool>,
    error_message: Option<serde_json::Value>,
    error_details: Option<serde_json::Value>,
    parsed_results: Option<Vec<ParsedResult>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ParsedResult {
    parsed_text: Option<String>,
    error_message: Option<serde_json::Value>,
}

pub async fn store(
    Authenticated(_user): Authenticated<UserRh>,
    Valid(form): Valid<ScanIdentity>,
) -> laravel::Result<Json<IdentityOcrResult>> {
    scan(form).await
}

pub(crate) async fn scan(form: ScanIdentity) -> laravel::Result<Json<IdentityOcrResult>> {
    if !enabled().await? {
        laravel::abort!(503);
    }

    let secret = std::env::var("EMS_OCR_KEYS_ENCRYPTION_KEY").unwrap_or_default();
    if secret.len() < 32 {
        tracing::error!("OCR encryption secret is missing or invalid");
        laravel::abort!(503);
    }
    let image_bytes = match form.identity_image.bytes().await {
        Ok(bytes) => bytes,
        Err(_) => laravel::abort!(422),
    };
    let jpeg = match compress_identity_image(&image_bytes) {
        Ok(jpeg) => jpeg,
        Err(_) => laravel::abort!(422),
    };
    let ordered = db::transaction(async |tx| {
        db::query!(
            tx,
            "INSERT INTO ocr_api_key_rotation (id, next_key_id) VALUES (1, NULL) ON CONFLICT (id) DO NOTHING"
        )
        .statement()
        .await?;
        let cursor = db::query!(tx, "SELECT next_key_id FROM ocr_api_key_rotation WHERE id=1 FOR UPDATE")
            .select_one()
            .await?
            .or_abort(500)?
            .try_get::<Option<i64>>("next_key_id")?;
        let rows = db::query!(
            tx,
            "SELECT id, encrypted_key FROM ocr_api_keys WHERE enabled=1 ORDER BY id"
        )
        .select()
        .await?;
        let mut keys = rows
            .into_iter()
            .map(|row| -> laravel::Result<(i64, String)> { Ok((row.try_get("id")?, row.try_get("encrypted_key")?)) })
            .collect::<laravel::Result<Vec<_>>>()?;
        let start = cursor
            .and_then(|next| keys.iter().position(|(id, _)| *id >= next))
            .unwrap_or(0);
        keys.rotate_left(start);
        if let Some((next_id, _)) = keys.get(1).or_else(|| keys.first()) {
            db::query!(tx, "UPDATE ocr_api_key_rotation SET next_key_id={next_id} WHERE id=1")
                .statement()
                .await?;
        }
        Ok(keys)
    })
    .await?;

    let mut candidates = Vec::<(Option<i64>, String)>::new();
    for (key_id, encrypted) in ordered {
        let key = match decrypt_key(&encrypted, &secret) {
            Ok(key) => key,
            Err(()) => {
                tracing::warn!(
                    key_id,
                    "Stored OCR key could not be decrypted; trying the configured EMS2 key fallback"
                );
                continue;
            }
        };
        candidates.push((Some(key_id), key));
    }
    let legacy_key = std::env::var("EMS_OCR_API_KEY").unwrap_or_default().trim().to_owned();
    if !legacy_key.is_empty() && !candidates.iter().any(|(_, key)| key == &legacy_key) {
        candidates.push((None, legacy_key));
    }
    if candidates.is_empty() {
        laravel::abort!(503);
    }

    let mut last_error = None;
    for (key_id, key) in candidates {
        if let Some(key_id) = key_id {
            db::query!(r#"UPDATE ocr_api_keys SET last_used_at = CURRENT_TIMESTAMP WHERE id = {key_id}"#)
                .statement()
                .await?;
        }

        let response = client::post(OCR_ENDPOINT)
            .header("apikey", &key)
            .header("accept", "application/json")
            .timeout(45.seconds())
            .attach(
                "file",
                Attachment::from_data(jpeg.clone(), "identity.jpg").mime("image/jpeg"),
            )
            .form([
                ("language", "eng"),
                ("OCREngine", "2"),
                ("scale", "true"),
                ("isTable", "true"),
                ("detectOrientation", "true"),
                ("isOverlayRequired", "false"),
            ])
            .await;

        let response = match response {
            Ok(response) => response,
            Err(error) => {
                if let Some(key_id) = key_id {
                    record_attempt(key_id, false, Some("transport_error")).await?;
                    tracing::warn!(key_id, error = %error, "OCR provider request failed");
                } else {
                    tracing::warn!(error = %error, "OCR provider request using the configured EMS2 fallback failed");
                }
                laravel::abort!(502);
            }
        };

        let status = response.status();
        let parsed = response.json::<ProviderResponse>();
        let failure_text = parsed.as_ref().ok().map(provider_errors).unwrap_or_default();
        let category = classify_failure(status.as_u16(), &failure_text);
        if let Some(category) = category {
            if let Some(key_id) = key_id {
                record_attempt(key_id, false, Some(category)).await?;
            }
            last_error = Some(category);
            continue;
        }

        if !status.is_success() {
            if let Some(key_id) = key_id {
                record_attempt(key_id, false, Some("provider_error")).await?;
                tracing::warn!(key_id, status = status.as_u16(), "OCR provider returned an error");
            }
            laravel::abort!(502);
        }

        let provider = match parsed {
            Ok(provider) => provider,
            Err(_) => {
                if let Some(key_id) = key_id {
                    record_attempt(key_id, false, Some("provider_error")).await?;
                }
                laravel::abort!(502);
            }
        };
        let text = provider
            .parsed_results
            .as_ref()
            .and_then(|results| results.first())
            .and_then(|result| result.parsed_text.as_deref())
            .unwrap_or_default()
            .trim()
            .chars()
            .take(5000)
            .collect::<String>();
        let provider_error = provider.is_errored_on_processing.unwrap_or(false)
            || !failure_text.is_empty()
            || provider
                .parsed_results
                .as_ref()
                .and_then(|results| results.first())
                .and_then(|result| result.error_message.as_ref())
                .is_some_and(|value| !value.is_null() && value_to_text(value).trim().len() > 0);
        if provider_error || text.is_empty() {
            if let Some(key_id) = key_id {
                record_attempt(key_id, false, Some("document_error")).await?;
                tracing::info!(key_id, "OCR provider could not read the uploaded identity image");
            }
            laravel::abort!(422);
        }

        if let Some(key_id) = key_id {
            record_attempt(key_id, true, None).await?;
        }
        let citizen_id = extract_citizen_id(&text);
        let (first_name, last_name) = extract_name_parts(&text);
        let name = [first_name.as_deref(), last_name.as_deref()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ");
        let name = (!name.is_empty()).then_some(name);
        let message = if citizen_id.is_some() {
            "Citizen ID terbaca. Periksa hasil sebelum melanjutkan transaksi.".to_owned()
        } else {
            "Citizen ID belum terdeteksi. Pastikan foto jelas, lalu isi Citizen ID secara manual.".to_owned()
        };
        let dob = extract_dob(&text);
        let sex = extract_sex(&text);
        let nationality = extract_nationality(&text);
        return Ok(Json(IdentityOcrResult {
            citizen_id,
            name,
            first_name,
            last_name,
            dob,
            sex,
            nationality,
            raw_text: text,
            message,
        }));
    }

    tracing::warn!(failure = ?last_error, "OCR keys exhausted after authentication, quota, or rate limit failures");
    laravel::abort!(503);
}

async fn enabled() -> laravel::Result<bool> {
    let row = db::query!(
        r#"SELECT COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key = 'all_external_apis'), 1) = 1
                  AND COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key = 'ocr'), 1) = 1 AS enabled"#
    )
    .select_one()
    .await?
    .or_abort(500)?;
    Ok(row.try_get("enabled")?)
}

pub(crate) async fn preflight(session: &Session) -> laravel::Result<Response> {
    if !enabled().await? {
        return Ok(preflight_unavailable(
            "Integrasi OCR sedang dinonaktifkan administrator.",
        ));
    }
    let now = laravel::now().timestamp().as_second();
    if session
        .get::<i64>("identity_ocr_checked_at")
        .is_some_and(|at| (0..60).contains(&(now - at)))
    {
        return Ok((
            StatusCode::OK,
            Json(serde_json::json!({"ok":true,"message":"Layanan OCR siap digunakan.","cached":true})),
        )
            .into_response());
    }
    let Some(secret) = super::ocr_api_status::secret() else {
        return Ok(preflight_unavailable("Konfigurasi layanan OCR belum tersedia."));
    };
    let rows = db::query!("SELECT id FROM ocr_api_keys WHERE enabled=1 ORDER BY id")
        .select()
        .await?;
    let mut failure = None;
    for row in rows {
        let id: i64 = row.try_get("id")?;
        failure = super::ocr_api_status::probe_key(id, &secret).await?;
        if failure.is_none() {
            session.put("identity_ocr_checked_at", now);
            return Ok((
                StatusCode::OK,
                Json(serde_json::json!({"ok":true,"message":"Layanan OCR siap digunakan.","cached":false})),
            )
                .into_response());
        }
    }
    let key = std::env::var("EMS_OCR_API_KEY").unwrap_or_default();
    if !key.trim().is_empty() {
        let response = client::post(OCR_ENDPOINT)
            .header("apikey", key.trim())
            .timeout(12.seconds())
            .attach(
                "file",
                Attachment::from_data(
                    include_bytes!("../../../resources/test-fixtures/ocr-service-test.png").to_vec(),
                    "test.png",
                )
                .mime("image/png"),
            )
            .form([("language", "eng"), ("OCREngine", "2")])
            .await;
        match response {
            Ok(response)
                if response.status().as_u16() == 200
                    && response
                        .json::<serde_json::Value>()
                        .ok()
                        .is_some_and(|v| v.get("IsErroredOnProcessing").and_then(|x| x.as_bool()) == Some(false)) =>
            {
                session.put("identity_ocr_checked_at", now);
                return Ok((
                    StatusCode::OK,
                    Json(serde_json::json!({"ok":true,"message":"Layanan OCR siap digunakan.","cached":false})),
                )
                    .into_response());
            }
            Err(_) => failure = Some("transport_error"),
            Ok(_) => failure = Some("provider_error"),
        }
    }
    let message = match failure {
        Some("transport_error") => "Layanan OCR tidak dapat dihubungi. Periksa koneksi server lalu coba lagi.",
        Some("decrypt_error") => "Konfigurasi kunci OCR tidak dapat dibaca. Hubungi administrator.",
        Some(_) => "Layanan OCR menolak permintaan atau sedang bermasalah. Foto belum dapat diproses.",
        None => "Konfigurasi layanan OCR belum tersedia.",
    };
    Ok(preflight_unavailable(message))
}

fn preflight_unavailable(message: &str) -> Response {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(serde_json::json!({"ok":false,"message":message,"cached":false})),
    )
        .into_response()
}

pub(super) async fn record_attempt(key_id: i64, success: bool, category: Option<&str>) -> laravel::Result<()> {
    let status = if success { "success" } else { "error" };
    db::query!(
        r#"UPDATE ocr_api_keys
           SET last_tested_at = CURRENT_TIMESTAMP,
               last_test_status = {status},
               last_error_category = CASE WHEN {success} THEN NULL WHEN {category}::varchar IS NULL THEN last_error_category ELSE {category} END,
               last_error_at = CASE WHEN {category}::varchar IS NULL THEN last_error_at ELSE CURRENT_TIMESTAMP END,
               last_success_at = CASE WHEN {success} THEN CURRENT_TIMESTAMP ELSE last_success_at END
           WHERE id = {key_id}"#
    )
    .statement()
    .await?;
    Ok(())
}

pub(super) fn encrypt_key(key: &str, secret: &str) -> Result<String, ()> {
    let mut nonce = [0u8; 12];
    getrandom::fill(&mut nonce).map_err(|_| ())?;
    let digest = Sha256::digest(secret.as_bytes());
    let cipher = Aes256Gcm::new_from_slice(&digest).map_err(|_| ())?;
    let mut ciphertext = cipher
        .encrypt(
            (&nonce).into(),
            Payload {
                msg: key.as_bytes(),
                aad: OCR_AAD,
            },
        )
        .map_err(|_| ())?;
    if ciphertext.len() < 16 {
        return Err(());
    }
    let tag = ciphertext.split_off(ciphertext.len() - 16);
    let encode = base64::engine::general_purpose::STANDARD;
    let envelope = OcrEnvelope {
        v: 1,
        iv: encode.encode(nonce),
        tag: encode.encode(tag),
        data: encode.encode(ciphertext),
    };
    Ok(encode.encode(serde_json::to_vec(&envelope).map_err(|_| ())?))
}

pub(super) fn decrypt_key(encrypted: &str, secret: &str) -> Result<String, ()> {
    let encoded = base64::engine::general_purpose::STANDARD
        .decode(encrypted)
        .map_err(|_| ())?;
    let envelope: OcrEnvelope = serde_json::from_slice(&encoded).map_err(|_| ())?;
    if envelope.v != 1 {
        return Err(());
    }
    let nonce = base64::engine::general_purpose::STANDARD
        .decode(envelope.iv)
        .map_err(|_| ())?;
    let tag = base64::engine::general_purpose::STANDARD
        .decode(envelope.tag)
        .map_err(|_| ())?;
    let mut ciphertext = base64::engine::general_purpose::STANDARD
        .decode(envelope.data)
        .map_err(|_| ())?;
    if nonce.len() != 12 || tag.len() != 16 {
        return Err(());
    }
    ciphertext.extend_from_slice(&tag);
    let digest = Sha256::digest(secret.as_bytes());
    let cipher = Aes256Gcm::new_from_slice(&digest).map_err(|_| ())?;
    let nonce: &Nonce<aes_gcm::aead::consts::U12> = nonce.as_slice().try_into().map_err(|_| ())?;
    let plaintext = cipher
        .decrypt(
            nonce,
            Payload {
                msg: &ciphertext,
                aad: OCR_AAD,
            },
        )
        .map_err(|_| ())?;
    String::from_utf8(plaintext).map_err(|_| ())
}

pub(crate) fn compress_identity_image(bytes: &[u8]) -> Result<Vec<u8>, image::ImageError> {
    let mut image = image::load_from_memory(bytes)?;
    if image.width() > 1200 {
        let height = ((image.height() as u64 * 1200) / image.width() as u64).max(1) as u32;
        image = image.resize_exact(1200, height, FilterType::Lanczos3);
    }
    let mut output = Vec::new();
    for quality in (70..=90).rev().step_by(5) {
        output.clear();
        JpegEncoder::new_with_quality(&mut output, quality).encode_image(&image)?;
        if output.len() <= 300 * 1024 || quality == 70 {
            break;
        }
    }
    Ok(output)
}

fn provider_errors(response: &ProviderResponse) -> String {
    let mut errors = Vec::new();
    for value in [response.error_message.as_ref(), response.error_details.as_ref()]
        .into_iter()
        .flatten()
    {
        let value = value_to_text(value);
        if !value.is_empty() {
            errors.push(value);
        }
    }
    if let Some(value) = response
        .parsed_results
        .as_ref()
        .and_then(|results| results.first())
        .and_then(|result| result.error_message.as_ref())
    {
        let value = value_to_text(value);
        if !value.is_empty() {
            errors.push(value);
        }
    }
    errors.join(" ")
}

fn value_to_text(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(text) => text.clone(),
        serde_json::Value::Array(values) => values.iter().map(value_to_text).collect::<Vec<_>>().join(" "),
        serde_json::Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn classify_failure(status: u16, errors: &str) -> Option<&'static str> {
    if status == 401 {
        return Some("auth");
    }
    if status == 429 {
        return Some("rate_limit");
    }
    let text = errors.to_ascii_lowercase();
    if Regex::new(r"invalid\s+(api\s*)?key|api\s*key\s*(is\s*)?(invalid|rejected)|unauthori[sz]ed|api\s*key.{0,30}access denied").unwrap().is_match(&text) {
        Some("auth")
    } else if Regex::new(r"rate\s*limit|too\s+many\s+requests|request\s+limit\s+exceeded").unwrap().is_match(&text) {
        Some("rate_limit")
    } else if Regex::new(r"quota.{0,30}(exceeded|exhausted|reached)|monthly\s+(limit|quota)|daily\s+(limit|quota)|maximum.{0,60}(request|conversion|api\s*call).{0,40}(reached|exceeded)|(?:request|conversion).{0,40}(quota|limit).{0,30}(reached|exceeded)").unwrap().is_match(&text) {
        Some("quota")
    } else {
        None
    }
}

fn extract_citizen_id(text: &str) -> Option<String> {
    let lines = text.lines().collect::<Vec<_>>();
    let mut awaiting_value = false;
    for line in &lines {
        let upper = line.to_ascii_uppercase();
        let label = ["CITIZEN ID", "CITIZENID", "CITIZEN", "ID NUMBER", "ID NO", "ID"]
            .iter()
            .find(|label| upper.contains(**label));
        if let Some(label) = label {
            let offset = upper.find(*label)? + label.len();
            if let Some(candidate) = candidate_from(&line[offset..]) {
                return Some(candidate);
            }
            awaiting_value = true;
            continue;
        }
        if awaiting_value {
            if let Some(candidate) = candidate_from(line) {
                return Some(candidate);
            }
            if !line.trim().is_empty() {
                awaiting_value = false;
            }
        }
    }
    text.split(|character: char| !character.is_ascii_alphanumeric())
        .filter_map(normalize_candidate)
        .find(|candidate| (6..=10).contains(&candidate.len()))
}

fn candidate_from(text: &str) -> Option<String> {
    text.split(|character: char| !character.is_ascii_alphanumeric())
        .filter_map(normalize_candidate)
        .find(|candidate| (6..=20).contains(&candidate.len()))
}

fn normalize_candidate(value: &str) -> Option<String> {
    let candidate = value.to_ascii_uppercase();
    let has_letter = candidate.bytes().any(|byte| byte.is_ascii_alphabetic());
    let has_digit = candidate.bytes().any(|byte| byte.is_ascii_digit());
    (has_letter && has_digit && (6..=20).contains(&candidate.len())).then_some(candidate)
}

fn extract_dob(text: &str) -> Option<String> {
    let date = Regex::new(
        r"(?i)(?:DOB|DATE\s*OF\s*BIRTH|BIRTH)[:\s]+([\d\-/]+)|\b(\d{4}-\d{2}-\d{2}|\d{2}[-/]\d{2}[-/]\d{4})\b",
    )
    .unwrap();
    let captures = date.captures(text)?;
    let value = captures.get(1).or_else(|| captures.get(2))?.as_str();
    if value.contains('/') {
        let parts = value.split('/').collect::<Vec<_>>();
        if parts.len() == 3 && parts[2].len() == 4 {
            return Some(format!("{}-{}-{}", parts[2], parts[1], parts[0]));
        }
    }
    if value.len() == 10 && value.as_bytes().get(4) == Some(&b'-') {
        return Some(value.to_owned());
    }
    if value.len() == 10 && value.as_bytes().get(2) == Some(&b'-') {
        let parts = value.split('-').collect::<Vec<_>>();
        if parts.len() == 3 && parts[2].len() == 4 {
            return Some(format!("{}-{}-{}", parts[2], parts[1], parts[0]));
        }
    }
    Some(value.to_owned())
}

fn extract_sex(text: &str) -> Option<String> {
    let sex = Regex::new(r"(?i)(?:SEX|GENDER)[:\s]+([MF])|\b(MALE|FEMALE)\b").unwrap();
    let captures = sex.captures(text)?;
    let value = captures.get(1).or_else(|| captures.get(2))?.as_str();
    match value.to_ascii_uppercase().as_str() {
        "M" | "MALE" => Some("M".to_owned()),
        "F" | "FEMALE" => Some("F".to_owned()),
        _ => None,
    }
}

fn extract_nationality(text: &str) -> Option<String> {
    let value_pattern = Regex::new(r"^[\s:]+([A-Z]+)").unwrap();
    for line in text.lines() {
        let upper = line.to_ascii_uppercase();
        if let Some(position) = upper.find("NATIONALITY") {
            return value_pattern
                .captures(&upper[position + "NATIONALITY".len()..])
                .and_then(|captures| captures.get(1))
                .map(|value| value.as_str().to_owned());
        }
        if upper.contains("CITIZEN ID") || upper.contains("CITIZENID") {
            continue;
        }
        if let Some(position) = upper.find("CITIZEN") {
            return value_pattern
                .captures(&upper[position + "CITIZEN".len()..])
                .and_then(|captures| captures.get(1))
                .map(|value| value.as_str().to_owned());
        }
    }
    None
}

fn extract_name_parts(text: &str) -> (Option<String>, Option<String>) {
    let mut first_name = None;
    let mut last_name = None;
    for line in text.lines() {
        let upper = line.to_ascii_uppercase();
        for label in ["FIRST NAME", "FIRSTNAME", "FIRST"] {
            if let Some(position) = upper.find(label) {
                let remainder = line[position + label.len()..].trim_start_matches([' ', ':', '-', '_']);
                let name = remainder.split_whitespace().collect::<Vec<_>>().join(" ");
                if !name.is_empty() && name.chars().any(char::is_alphabetic) {
                    first_name = Some(name);
                }
                break;
            }
        }
        for label in ["LAST NAME", "LASTNAME", "SURNAME", "LAST"] {
            if let Some(position) = upper.find(label) {
                let remainder = line[position + label.len()..].trim_start_matches([' ', ':', '-', '_']);
                let name = remainder.split_whitespace().collect::<Vec<_>>().join(" ");
                if !name.is_empty() && name.chars().any(char::is_alphabetic) {
                    last_name = Some(name);
                }
                break;
            }
        }
    }
    if first_name.is_none() && last_name.is_none() {
        let mut awaiting_value = false;
        for line in text.lines() {
            let upper = line.to_ascii_uppercase();
            if let Some(position) = upper.find("NAME") {
                let value = line[position + 4..].trim_start_matches([' ', ':', '-', '_']);
                if !value.is_empty() {
                    first_name = Some(value.split_whitespace().collect::<Vec<_>>().join(" "));
                    break;
                }
                awaiting_value = true;
            } else if awaiting_value && !line.trim().is_empty() {
                first_name = Some(line.split_whitespace().collect::<Vec<_>>().join(" "));
                break;
            }
        }
    }
    (first_name, last_name)
}

#[cfg(test)]
mod encryption_tests {
    use super::{decrypt_key, encrypt_key};

    #[test]
    fn encrypted_keys_round_trip_with_random_nonces() {
        let secret = "a test secret with at least 32 characters";
        let first = encrypt_key("test-api-key", secret).unwrap();
        let second = encrypt_key("test-api-key", secret).unwrap();
        assert_ne!(first, second);
        assert_eq!(decrypt_key(&first, secret).unwrap(), "test-api-key");
        assert!(decrypt_key(&first, "wrong secret").is_err());
    }
}

pub async fn test_page(Authenticated(_): Authenticated<UserRh>) -> laravel::Result<laravel::inertia::Page> {
    let row = db::query!(
        "SELECT COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='all_external_apis'),1)=1 AND COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='ocr'),1)=1 AS enabled"
    ).select_one().await?.or_abort(500)?;
    let enabled: bool = row.try_get("enabled")?;
    Ok(laravel::inertia::render(
        "OcrTest",
        laravel::inertia::props! { enabled },
    ))
}

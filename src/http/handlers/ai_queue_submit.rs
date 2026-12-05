use laravel::auth::Auth;
use laravel::db;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct SubmitAiQueueRequest {
    job_type: Option<String>,
    references: Option<Value>,
    return_to: Option<String>,
}

#[derive(laravel::db::FromRow)]
struct CandidateQueueData {
    status: String,
    recruitment_type: Option<String>,
}

#[derive(laravel::db::FromRow)]
struct ExistingJob {
    id: i64,
    status: String,
}

#[derive(laravel::db::FromRow)]
struct QueueSettings {
    is_enabled: i32,
    ai_max_queue_size: i64,
}

#[derive(laravel::db::FromRow)]
struct QueueId {
    id: i64,
}

#[derive(Debug, Clone, Copy)]
enum QueueFailure {
    Full,
    Disabled,
}

struct PreparedJob {
    job_type: &'static str,
    feature_label: &'static str,
    references: Value,
    dedupe_key: String,
}

pub async fn store(auth: Auth<User>, session: Session, input: ValidRequest<SubmitAiQueueRequest>) -> Response {
    let Some(user) = (match auth.user().await {
        Ok(user) => user,
        Err(_) => return error_response(500, "Permintaan AI tidak dapat dimasukkan ke antrean."),
    }) else {
        return error_response(401, "Sesi login telah berakhir.");
    };
    let (input, _) = input.into_parts();
    let references = input.references.unwrap_or_else(|| json!({}));
    if !references.is_object() {
        return error_response(400, "Referensi pekerjaan tidak valid.");
    }
    let Ok(encoded_references) = serde_json::to_string(&references) else {
        return error_response(400, "Referensi pekerjaan tidak valid.");
    };
    if encoded_references.len() > 32_768 {
        return error_response(400, "Referensi pekerjaan tidak valid.");
    }
    let job_type = input.job_type.unwrap_or_default().trim().to_owned();
    let prepared = match prepare_job(
        &job_type,
        user.id,
        user.full_name.as_str(),
        user.division.as_deref(),
        &references,
    )
    .await
    {
        Ok(prepared) => prepared,
        Err(PrepareFailure::Invalid(message)) => return error_response(400, message),
        Err(PrepareFailure::Unavailable) => {
            return error_response(500, "Permintaan AI tidak dapat dimasukkan ke antrean.");
        }
    };
    let Ok(references_json) = serde_json::to_string(&prepared.references) else {
        return error_response(400, "Referensi pekerjaan tidak valid.");
    };
    let key_hash = Sha256::digest(prepared.dedupe_key.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let connection = match db::default_connection() {
        Ok(connection) => connection,
        Err(_) => return error_response(500, "Permintaan AI tidak dapat dimasukkan ke antrean."),
    };
    let job_type = prepared.job_type;
    let feature_label = prepared.feature_label;
    let enqueue_result = connection
        .transaction(async |tx| {
            let existing: Option<ExistingJob> = db::query!(
                tx,
                "SELECT id, status FROM system_ai_request_queue WHERE active_dedupe_key = {key_hash} LIMIT 1 FOR UPDATE"
            )
            .select_one_as()
            .await?;
            if let Some(existing) = existing {
                return Ok(Ok((
                    ExistingJob {
                        id: existing.id,
                        status: existing.status,
                    },
                    true,
                )));
            }

            let settings: Option<QueueSettings> = db::query!(
                tx,
                "SELECT is_enabled, ai_max_queue_size FROM system_ai_settings ORDER BY id LIMIT 1 FOR UPDATE"
            )
            .select_one_as()
            .await?;
            let Some(settings) = settings.filter(|settings| settings.is_enabled != 0) else {
                return Ok(Err(QueueFailure::Disabled));
            };

            let queued: Vec<QueueId> = db::query!(
                tx,
                "SELECT id FROM system_ai_request_queue WHERE status = 'queued' FOR UPDATE"
            )
            .select_as()
            .await?;
            let max_queue_size = settings.ai_max_queue_size.clamp(10, 200);
            let queued_count = queued.iter().filter(|queued_job| queued_job.id > 0).count() as i64;
            if queued_count >= max_queue_size {
                return Ok(Err(QueueFailure::Full));
            }

            db::query!(
                tx,
                "INSERT INTO system_ai_request_queue (job_type, requester_id, feature_label, references_json, status, dedupe_key, active_dedupe_key) VALUES ({job_type}, {user.id}, {feature_label}, {references_json}, 'queued', {key_hash}, {key_hash})"
            )
            .insert()
            .await?;
            let id: Option<i64> = db::query!(tx, "SELECT LAST_INSERT_ID() AS id")
                .scalar()
                .await?;
            Ok(Ok((
                ExistingJob {
                    id: id.unwrap_or_default(),
                    status: "queued".to_owned(),
                },
                false,
            )))
        })
        .await;

    let (job, reused) = match enqueue_result {
        Ok(Ok((job, reused))) => (job, reused),
        Ok(Err(QueueFailure::Full)) => {
            return error_response(429, "Antrean AI penuh. Silakan coba lagi beberapa saat.");
        }
        Ok(Err(QueueFailure::Disabled)) => {
            return error_response(500, "Permintaan AI tidak dapat dimasukkan ke antrean.");
        }
        Err(_) => {
            if let Some(existing) = find_existing_job(&key_hash).await {
                (existing, true)
            } else {
                return error_response(500, "Permintaan AI tidak dapat dimasukkan ke antrean.");
            }
        }
    };
    let session_key = format!("ai_queue_return_{}", job.id);
    session.put(
        &session_key,
        safe_return_path(input.return_to.as_deref().unwrap_or_default()),
    );
    Json(json!({
        "ok": true,
        "job_id": job.id,
        "status": job.status,
        "reused": reused,
        "wait_url": format!("/dashboard/ai_queue_wait.php?job_id={}", job.id),
    }))
    .with_header("cache-control", "no-store, no-cache, must-revalidate, max-age=0")
    .into_response()
}

enum PrepareFailure {
    Invalid(&'static str),
    Unavailable,
}

async fn prepare_job(
    job_type: &str,
    requester_id: i64,
    full_name: &str,
    division: Option<&str>,
    references: &Value,
) -> Result<PreparedJob, PrepareFailure> {
    match job_type {
        "candidate_interview_prepare" => {
            let applicant_id = reference_id(references.get("applicant_id"));
            let Some(applicant_id) = applicant_id.filter(|id| *id > 0) else {
                return Err(PrepareFailure::Invalid("Rujukan kandidat tidak valid."));
            };
            if reference_id(references.get("hr_id")) != Some(requester_id) {
                return Err(PrepareFailure::Invalid("Rujukan kandidat tidak valid."));
            }
            let candidate: Option<CandidateQueueData> =
                db::query!("SELECT status, recruitment_type FROM medical_applicants WHERE id = {applicant_id} LIMIT 1")
                    .select_one_as()
                    .await
                    .map_err(|_| PrepareFailure::Unavailable)?;
            let Some(candidate) =
                candidate.filter(|candidate| matches!(candidate.status.as_str(), "ai_completed" | "interview"))
            else {
                return Err(PrepareFailure::Invalid("Kandidat tidak tersedia untuk interview."));
            };
            let recruitment_type = normalize_recruitment_type(candidate.recruitment_type.as_deref());
            let dedupe_key = format!("candidate_interview:{applicant_id}:{requester_id}:{recruitment_type}");
            Ok(PreparedJob {
                job_type: "candidate_interview_prepare",
                feature_label: "Persiapan interview kandidat",
                references: json!({
                    "applicant_id": applicant_id,
                    "hr_id": requester_id,
                    "recruitment_type": recruitment_type,
                }),
                dedupe_key,
            })
        }
        "medical_record_validation" => {
            let record_id = reference_id(references.get("record_id"));
            if reference_id(references.get("requester_id")) != Some(requester_id) || record_id.is_none_or(|id| id <= 0)
            {
                return Err(PrepareFailure::Invalid("Rekam medis tidak valid."));
            }
            if !crate::authorization::can_access_medical_affair(Some(full_name), division) {
                return Err(PrepareFailure::Invalid("Akses pemeriksaan medis tidak diizinkan."));
            }
            let record_id = record_id.unwrap_or_default();
            let available: Option<i64> = db::query!(
                "SELECT id FROM medical_records WHERE id = {record_id} AND created_at >= DATE_SUB(CURDATE(), INTERVAL 7 DAY) AND COALESCE(visibility_scope, 'standard') = 'standard' LIMIT 1"
            )
            .scalar()
            .await
            .map_err(|_| PrepareFailure::Unavailable)?;
            if available.is_none() {
                return Err(PrepareFailure::Invalid("Rekam medis tidak tersedia."));
            }
            Ok(PreparedJob {
                job_type: "medical_record_validation",
                feature_label: "Validasi awal rekam medis",
                references: json!({ "record_id": record_id, "requester_id": requester_id }),
                dedupe_key: format!("medical-record-validation-v2:{record_id}"),
            })
        }
        _ => Err(PrepareFailure::Invalid("Jenis pekerjaan AI tidak diizinkan.")),
    }
}

fn reference_id(value: Option<&Value>) -> Option<i64> {
    value.and_then(|value| value.as_i64().or_else(|| value.as_str()?.trim().parse().ok()))
}

fn normalize_recruitment_type(value: Option<&str>) -> &'static str {
    match value.unwrap_or_default().trim().to_ascii_lowercase().as_str() {
        "assistant_manager" | "assistant-manager" | "assistant manager" | "assisten_manager" | "assisten manager" => {
            "assistant_manager"
        }
        _ => "medical_candidate",
    }
}

fn safe_return_path(value: &str) -> String {
    let value = value.trim();
    if value.is_empty()
        || value.starts_with("//")
        || value.contains('\\')
        || value.chars().any(|character| character.is_control())
    {
        return String::new();
    }
    let (path, query) = value.split_once('?').unwrap_or((value, ""));
    let decoded_path = percent_decode_path(path);
    if !decoded_path.starts_with("/dashboard/")
        || !decoded_path.ends_with(".php")
        || decoded_path.split('/').any(|segment| segment == "." || segment == "..")
        || !decoded_path
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"/_-.".contains(&byte))
    {
        return String::new();
    }
    if query
        .chars()
        .any(|character| character.is_control() || character == '\\')
    {
        return String::new();
    }
    if query.is_empty() {
        decoded_path
    } else {
        format!("{decoded_path}?{query}")
    }
}

fn percent_decode_path(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if index + 2 >= bytes.len() {
                return String::new();
            }
            let Ok(hex) = u8::from_str_radix(&path[index + 1..index + 3], 16) else {
                return String::new();
            };
            decoded.push(hex);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).unwrap_or_default()
}

async fn find_existing_job(key_hash: &str) -> Option<ExistingJob> {
    db::query!("SELECT id, status FROM system_ai_request_queue WHERE active_dedupe_key = {key_hash} LIMIT 1")
        .select_one_as()
        .await
        .ok()
        .flatten()
}

fn error_response(status: u16, message: &'static str) -> Response {
    Json(json!({ "ok": false, "error": message }))
        .with_status(status)
        .with_header("cache-control", "no-store, no-cache, must-revalidate, max-age=0")
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::{normalize_recruitment_type, safe_return_path};

    #[test]
    fn normalizes_only_the_legacy_assistant_manager_aliases() {
        assert_eq!(
            normalize_recruitment_type(Some("assistant-manager")),
            "assistant_manager"
        );
        assert_eq!(
            normalize_recruitment_type(Some("Assisten Manager")),
            "assistant_manager"
        );
        assert_eq!(normalize_recruitment_type(Some("unknown")), "medical_candidate");
        assert_eq!(normalize_recruitment_type(None), "medical_candidate");
    }

    #[test]
    fn return_path_is_local_and_rejects_encoded_traversal() {
        assert_eq!(
            safe_return_path(" /dashboard/candidates.php?tab=review "),
            "/dashboard/candidates.php?tab=review"
        );
        assert_eq!(safe_return_path("https://example.test/dashboard/candidates.php"), "");
        assert_eq!(safe_return_path("//example.test/dashboard/candidates.php"), "");
        assert_eq!(safe_return_path("/dashboard/%2e%2e/private.php"), "");
        assert_eq!(safe_return_path("/dashboard\\private.php"), "");
        assert_eq!(safe_return_path("/login"), "");
    }
}

use laravel::console::{Console, command};
use laravel::db;

#[derive(laravel::db::FromRow)]
struct QueueSettings {
    is_enabled: bool,
    provider: Option<String>,
    gemini_api_key: Option<String>,
    custom_api_key: Option<String>,
    custom_base_url: Option<String>,
    custom_default_model: Option<String>,
    ai_max_queue_size: Option<i64>,
}

#[derive(laravel::db::FromRow)]
struct Requester {
    id: i64,
}

#[derive(laravel::db::FromRow)]
struct MedicalRecord {
    id: i64,
}

#[command("ai-queue:enqueue-medical-audits")]
async fn enqueue_medical_audits(console: &mut Console) -> laravel::Result<()> {
    match enqueue_recent_medical_audits().await {
        Ok(enqueued) => console.line(format!("AI queue: {enqueued} medical audit jobs enqueued.")),
        Err(_) => {
            console.error("AI queue medical audit enqueue failed; details redacted.");
            return Err(laravel::Error::new(
                500,
                std::io::Error::other("AI queue medical audit enqueue failed; details redacted."),
            ));
        }
    }
    Ok(())
}

async fn enqueue_recent_medical_audits() -> laravel::Result<u64> {
    let connection = db::default_connection()?;
    connection
        .transaction(async |tx| {
            let required_tables: i64 = db::query!(
                tx,
                "SELECT COUNT(*) AS total FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name IN ('medical_records', 'medical_record_validation_findings', 'system_ai_request_queue', 'system_ai_settings', 'user_rh')"
            )
            .scalar()
            .await?
            .unwrap_or_default();
            if required_tables != 5 {
                return Ok(0);
            }

            let has_severity: i64 = db::query!(
                tx,
                "SELECT COUNT(*) AS total FROM information_schema.columns WHERE table_schema = DATABASE() AND table_name = 'medical_record_validation_findings' AND column_name = 'severity'"
            )
            .scalar()
            .await?
            .unwrap_or_default();
            if has_severity == 0 {
                return Ok(0);
            }

            let settings = db::query!(
                tx,
                "SELECT is_enabled, provider, gemini_api_key, custom_api_key, custom_base_url, custom_default_model, ai_max_queue_size FROM system_ai_settings ORDER BY id LIMIT 1 FOR UPDATE"
            )
            .select_one_as::<QueueSettings>()
            .await?;
            let Some(settings) = settings.filter(|settings| settings.is_enabled && provider_ready(settings)) else {
                return Ok(0);
            };

            let requester = db::query!(
                tx,
                "SELECT id FROM user_rh WHERE is_active = 1 AND LOWER(REPLACE(division, ' ', '')) = 'medicalaffair' ORDER BY id LIMIT 1"
            )
            .select_one_as::<Requester>()
            .await?;
            let Some(requester) = requester.filter(|requester| requester.id > 0) else {
                return Ok(0);
            };

            let queued: i64 = db::query!(
                tx,
                "SELECT COUNT(*) AS total FROM system_ai_request_queue WHERE status = 'queued' FOR UPDATE"
            )
            .scalar()
            .await?
            .unwrap_or_default();
            let max_queue_size = settings.ai_max_queue_size.unwrap_or(50).clamp(10, 200);
            let available = (max_queue_size - queued).clamp(0, 100);
            if available == 0 {
                return Ok(0);
            }

            let has_visibility_scope: i64 = db::query!(
                tx,
                "SELECT COUNT(*) AS total FROM information_schema.columns WHERE table_schema = DATABASE() AND table_name = 'medical_records' AND column_name = 'visibility_scope'"
            )
            .scalar()
            .await?
            .unwrap_or_default();
            let records = if has_visibility_scope > 0 {
                db::query!(
                    tx,
                    "SELECT r.id FROM medical_records r WHERE r.created_at >= DATE_SUB(CURDATE(), INTERVAL 7 DAY) AND COALESCE(r.visibility_scope, 'standard') = 'standard' AND NOT EXISTS (SELECT 1 FROM medical_record_validation_findings f WHERE f.medical_record_id = r.id AND f.source = 'ai' AND f.rule_key LIKE 'ai_v2_%') AND (SELECT COUNT(*) FROM system_ai_request_queue q WHERE q.job_type = 'medical_record_validation' AND q.dedupe_key = SHA2(CONCAT('medical-record-validation-v2:', r.id), 256)) < 2 ORDER BY r.created_at DESC LIMIT {available}"
                )
                .select_as::<MedicalRecord>()
                .await?
            } else {
                db::query!(
                    tx,
                    "SELECT r.id FROM medical_records r WHERE r.created_at >= DATE_SUB(CURDATE(), INTERVAL 7 DAY) AND NOT EXISTS (SELECT 1 FROM medical_record_validation_findings f WHERE f.medical_record_id = r.id AND f.source = 'ai' AND f.rule_key LIKE 'ai_v2_%') AND (SELECT COUNT(*) FROM system_ai_request_queue q WHERE q.job_type = 'medical_record_validation' AND q.dedupe_key = SHA2(CONCAT('medical-record-validation-v2:', r.id), 256)) < 2 ORDER BY r.created_at DESC LIMIT {available}"
                )
                .select_as::<MedicalRecord>()
                .await?
            };

            let job_type = "medical_record_validation";
            let feature_label = "Validasi awal rekam medis";
            let mut inserted = 0;
            for record in records {
                let dedupe_source = format!("medical-record-validation-v2:{}", record.id);
                let dedupe_key = hex_sha256(dedupe_source.as_bytes());
                let references = serde_json::json!({
                    "requester_id": requester.id,
                    "record_id": record.id,
                })
                .to_string();
                inserted += db::query!(
                    tx,
                    "INSERT IGNORE INTO system_ai_request_queue (job_type, requester_id, feature_label, references_json, status, dedupe_key, active_dedupe_key) VALUES ({job_type}, {requester.id}, {feature_label}, {references}, 'queued', {dedupe_key}, {dedupe_key})"
                )
                .insert()
                .await?
                .rows_affected();
            }
            Ok(inserted)
        })
        .await
}

fn provider_ready(settings: &QueueSettings) -> bool {
    match settings
        .provider
        .as_deref()
        .unwrap_or("gemini")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "openai_compatible" => [
            settings.custom_api_key.as_deref(),
            settings.custom_base_url.as_deref(),
            settings.custom_default_model.as_deref(),
        ]
        .into_iter()
        .all(|value| value.is_some_and(|value| !value.trim().is_empty())),
        "gemini" => settings
            .gemini_api_key
            .as_deref()
            .is_some_and(|key| !key.trim().is_empty()),
        _ => false,
    }
}

fn hex_sha256(value: &[u8]) -> String {
    use sha2::{Digest, Sha256};

    Sha256::digest(value).iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::{QueueSettings, provider_ready};

    fn settings(provider: &str) -> QueueSettings {
        QueueSettings {
            is_enabled: true,
            provider: Some(provider.to_owned()),
            gemini_api_key: None,
            custom_api_key: None,
            custom_base_url: None,
            custom_default_model: None,
            ai_max_queue_size: Some(50),
        }
    }

    #[test]
    fn provider_readiness_requires_only_the_selected_provider_configuration() {
        let mut gemini = settings("gemini");
        assert!(!provider_ready(&gemini));
        gemini.gemini_api_key = Some("synthetic-key".to_owned());
        assert!(provider_ready(&gemini));

        let mut compatible = settings("openai_compatible");
        compatible.custom_api_key = Some("synthetic-key".to_owned());
        compatible.custom_base_url = Some("https://provider.invalid/v1".to_owned());
        assert!(!provider_ready(&compatible));
        compatible.custom_default_model = Some("synthetic-model".to_owned());
        assert!(provider_ready(&compatible));
        assert!(!provider_ready(&settings("groq")));
    }
}

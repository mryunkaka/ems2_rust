use laravel::console::{Console, command};
use laravel::db;
use sha2::{Digest, Sha256};

#[derive(laravel::db::FromRow)]
struct Settings {
    ai_max_queue_size: Option<i64>,
}

#[derive(laravel::db::FromRow)]
struct Celebrant {
    id: i64,
}

#[derive(laravel::db::FromRow)]
struct ProviderReadiness {
    is_enabled: bool,
    provider: String,
    gemini_api_key: Option<String>,
}

#[derive(laravel::db::FromRow)]
struct CustomProviderReadiness {
    is_enabled: bool,
    custom_api_key: Option<String>,
    custom_base_url: Option<String>,
    custom_default_model: Option<String>,
}

#[command("ai-queue:enqueue-birthday-notices")]
async fn enqueue_birthday_notices(console: &mut Console) -> laravel::Result<()> {
    match enqueue_evening_birthdays().await {
        Ok(count) => console.line(format!("Birthday notices scheduled: {count}.")),
        Err(_) => {
            console.error("Birthday notice processing failed; details redacted.");
            return Err(laravel::Error::new(
                500,
                std::io::Error::other("Birthday notice processing failed; details redacted."),
            ));
        }
    }
    Ok(())
}

async fn enqueue_evening_birthdays() -> laravel::Result<u64> {
    if !base_schema_ready().await? {
        return Ok(0);
    }
    if !global_provider_ready().await? || !queue_schema_ready().await? {
        return send_local_evening_birthdays().await;
    }

    let connection = db::default_connection()?;
    connection
        .transaction(async |tx| {
            let settings = db::query!(
                tx,
                "SELECT ai_max_queue_size FROM system_ai_settings ORDER BY id LIMIT 1 FOR UPDATE"
            )
            .select_one_as::<Settings>()
            .await?;
            let Some(settings) = settings else {
                return Ok(0);
            };
            let queued: i64 = db::query!(
                tx,
                "SELECT COUNT(*) FROM system_ai_request_queue WHERE status = 'queued' FOR UPDATE"
            )
            .scalar()
            .await?
            .unwrap_or_default();
            let available = (settings.ai_max_queue_size.unwrap_or(50).clamp(10, 200) - queued)
                .clamp(0, 100);
            if available == 0 {
                return Ok(0);
            }

            let date_key: String = db::query!(tx, "SELECT DATE_FORMAT(CURDATE(), '%Y-%m-%d')")
                .scalar()
                .await?
                .unwrap_or_default();
            let celebrants = db::query!(
                tx,
                "SELECT u.id FROM user_rh u WHERE u.is_active = 1 AND u.tanggal_lahir_ic IS NOT NULL AND DATE_FORMAT(u.tanggal_lahir_ic, '%m-%d') = DATE_FORMAT(CURDATE(), '%m-%d') AND NOT EXISTS (SELECT 1 FROM user_inbox i WHERE i.user_id = u.id AND i.type = 'birthday_evening' AND DATE(i.created_at) = CURDATE()) AND (SELECT COUNT(*) FROM system_ai_request_queue q WHERE q.dedupe_key = SHA2(CONCAT('birthday:', u.id, ':', {date_key}), 256) AND q.status IN ('queued', 'running', 'completed', 'failed')) < 2 ORDER BY u.id LIMIT {available}"
            )
            .select_as::<Celebrant>()
            .await?;

            let job_type = "birthday_message";
            let feature_label = "Ucapan ulang tahun";
            let mut inserted = 0_u64;
            for celebrant in celebrants {
                let references = serde_json::json!({ "user_id": celebrant.id, "date_key": date_key }).to_string();
                let dedupe_key = sha256(format!("birthday:{}:{date_key}", celebrant.id).as_bytes());
                inserted += db::query!(
                    tx,
                    "INSERT IGNORE INTO system_ai_request_queue (job_type, requester_id, feature_label, references_json, status, dedupe_key, active_dedupe_key) VALUES ({job_type}, {celebrant.id}, {feature_label}, {references}, 'queued', {dedupe_key}, {dedupe_key})"
                )
                .insert()
                .await?
                .rows_affected();
            }
            Ok(inserted)
        })
        .await
}

async fn base_schema_ready() -> laravel::Result<bool> {
    let ready: i64 = db::query!(
        "SELECT COUNT(*) FROM information_schema.columns WHERE table_schema = DATABASE() AND ((table_name = 'user_rh' AND column_name IN ('id', 'full_name', 'tanggal_lahir_ic', 'is_active')) OR (table_name = 'user_inbox' AND column_name IN ('user_id', 'title', 'message', 'type', 'created_at')) )"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    Ok(ready == 9)
}

async fn global_provider_ready() -> laravel::Result<bool> {
    let basic_columns: i64 = db::query!(
        "SELECT COUNT(*) FROM information_schema.columns WHERE table_schema = DATABASE() AND table_name = 'system_ai_settings' AND column_name IN ('is_enabled', 'provider', 'gemini_api_key')"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    if basic_columns != 3 {
        return Ok(false);
    }
    let settings =
        db::query!("SELECT is_enabled, provider, gemini_api_key FROM system_ai_settings ORDER BY id LIMIT 1")
            .select_one_as::<ProviderReadiness>()
            .await?;
    let Some(settings) = settings else {
        return Ok(false);
    };
    if !settings.is_enabled {
        return Ok(false);
    }
    match settings.provider.trim().to_ascii_lowercase().as_str() {
        "gemini" => Ok(settings
            .gemini_api_key
            .as_deref()
            .is_some_and(|key| !key.trim().is_empty())),
        "openai_compatible" => {
            let custom_columns: i64 = db::query!(
                "SELECT COUNT(*) FROM information_schema.columns WHERE table_schema = DATABASE() AND table_name = 'system_ai_settings' AND column_name IN ('custom_api_key', 'custom_base_url', 'custom_default_model')"
            )
            .scalar()
            .await?
            .unwrap_or_default();
            if custom_columns != 3 {
                return Ok(false);
            }
            let custom = db::query!(
                "SELECT is_enabled, custom_api_key, custom_base_url, custom_default_model FROM system_ai_settings ORDER BY id LIMIT 1"
            )
            .select_one_as::<CustomProviderReadiness>()
            .await?;
            Ok(custom.is_some_and(|row| {
                row.is_enabled
                    && row
                        .custom_api_key
                        .as_deref()
                        .is_some_and(|value| !value.trim().is_empty())
                    && row
                        .custom_base_url
                        .as_deref()
                        .is_some_and(|value| !value.trim().is_empty())
                    && row
                        .custom_default_model
                        .as_deref()
                        .is_some_and(|value| !value.trim().is_empty())
            }))
        }
        _ => Ok(false),
    }
}

async fn queue_schema_ready() -> laravel::Result<bool> {
    let ready: i64 = db::query!(
        "SELECT COUNT(*) FROM information_schema.columns WHERE table_schema = DATABASE() AND ((table_name = 'system_ai_request_queue' AND column_name IN ('job_type', 'requester_id', 'feature_label', 'references_json', 'status', 'dedupe_key', 'active_dedupe_key')) OR (table_name = 'system_ai_settings' AND column_name = 'ai_max_queue_size'))"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    Ok(ready == 8)
}

async fn send_local_evening_birthdays() -> laravel::Result<u64> {
    let date_key: String = db::query!("SELECT DATE_FORMAT(CURDATE(), '%Y-%m-%d')")
        .scalar()
        .await?
        .unwrap_or_default();
    let celebrants = db::query!(
        "SELECT u.id FROM user_rh u WHERE u.is_active = 1 AND u.tanggal_lahir_ic IS NOT NULL AND DATE_FORMAT(u.tanggal_lahir_ic, '%m-%d') = DATE_FORMAT(CURDATE(), '%m-%d') AND NOT EXISTS (SELECT 1 FROM user_inbox i WHERE i.user_id = u.id AND i.type = 'birthday_evening' AND DATE(i.created_at) = CURDATE()) ORDER BY u.id"
    )
    .select_as::<Celebrant>()
    .await?;
    let mut sent = 0_u64;
    for celebrant in celebrants {
        let result = crate::actions::birthday_notice::process_local(celebrant.id, &date_key).await?;
        if result
            .get("sent")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or_default()
        {
            sent += 1;
        }
    }
    Ok(sent)
}

fn sha256(value: &[u8]) -> String {
    Sha256::digest(value).iter().map(|byte| format!("{byte:02x}")).collect()
}

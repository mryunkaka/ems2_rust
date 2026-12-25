use std::time::{Duration, Instant};

use laravel::db;
use laravel::http::client;
use laravel::queue::{Queueable, job};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::http::handlers::roxy_chat::{allowed_url, key_value};
use crate::models::UserRh;

#[derive(Queueable)]
pub struct TestAiConnection {
    pub request_id: i64,
}

#[job(name = "ai.test-connection", retry_for = 1.days(), max_errors = 3)]
impl TestAiConnection {
    fn middleware(&self) -> impl laravel::queue::IntoMiddleware {
        crate::jobs::ai_queue::wait_for_turn(self.request_id)
    }
    pub async fn handle(self) -> laravel::Result<()> {
        let id = self.request_id;
        let row = crate::actions::ai_queue::claim(id, "ai_connection_test", 180, None, None).await?;
        let Some(row) = row else {
            return Ok(());
        };
        let actor = row.requester_id;
        let refs = row.references;
        let result = self.check(actor, &refs).await;
        let (status, error) = match result {
            Ok(()) => ("completed", None),
            Err(_) => (
                "failed",
                Some("Koneksi provider gagal atau konfigurasi berubah. Periksa pengaturan dan coba lagi."),
            ),
        };
        db::query!("UPDATE system_ai_request_queue SET status={status},error_message={error},completed_at=CURRENT_TIMESTAMP,active_dedupe_key=NULL,lease_expires_at=NULL WHERE id={id} AND status='running'")
            .statement().await?;
        Ok(())
    }
}

impl TestAiConnection {
    async fn check(&self, actor: i32, refs: &str) -> laravel::Result<()> {
        let refs: Value = serde_json::from_str(refs).unwrap_or_default();
        let expected = refs["provider"].as_str().unwrap_or_default();
        let user = db::query!("SELECT full_name FROM user_rh WHERE id={actor} AND is_active=1 AND is_verified=1")
            .select_one()
            .await?;
        let name = user
            .map(|r| r.try_get::<String>("full_name"))
            .transpose()?
            .unwrap_or_default();
        if !UserRh::is_programmer_name(&name) {
            laravel::validation::invalid!(message => "Akses tidak diizinkan.");
        }
        let row = db::query!("SELECT s.provider,s.is_enabled,s.gemini_api_key,s.custom_api_key,s.custom_base_url,s.default_model,s.custom_default_model,s.timeout_seconds FROM system_ai_settings s WHERE COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='all_external_apis'),1)=1 AND COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='ai_providers'),1)=1 ORDER BY s.id LIMIT 1")
            .select_one().await?;
        let Some(row) = row else {
            laravel::validation::invalid!(message => "Pengaturan tidak tersedia.");
        };
        let provider: String = row.try_get("provider")?;
        if row.try_get::<i16>("is_enabled")? != 1
            || provider != expected
            || !matches!(provider.as_str(), "gemini" | "openai_compatible")
        {
            laravel::validation::invalid!(message => "Provider tidak aktif.");
        }
        let gemini = provider == "gemini";
        let key = key_value(row.try_get(if gemini { "gemini_api_key" } else { "custom_api_key" })?);
        let model: Option<String> = row.try_get(if gemini {
            "default_model"
        } else {
            "custom_default_model"
        })?;
        let (Some(key), Some(model)) = (key, model) else {
            laravel::validation::invalid!(message => "Kredensial belum tersedia.");
        };
        if !crate::http::handlers::roxy_chat::valid_provider_model(&model) || (gemini && model.contains('/')) {
            laravel::validation::invalid!(message => "Model tidak valid.");
        }
        let timeout = Duration::from_secs(row.try_get::<i32>("timeout_seconds")?.clamp(5, 120) as u64);
        let started = Instant::now();
        let response = if gemini {
            client::post(&format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
            ))
            .header("x-goog-api-key", &key)
            .timeout(timeout)
            .json(json!({"contents":[{"parts":[{"text":"Reply OK"}]}],"generationConfig":{"maxOutputTokens":16}}))
            .await
        } else {
            let raw: Option<String> = row.try_get("custom_base_url")?;
            let Some(mut base) = raw.as_deref().and_then(allowed_url) else {
                laravel::validation::invalid!(message => "Alamat provider tidak diizinkan.");
            };
            if url::Url::parse(&base).is_ok_and(|u| u.path() == "/") {
                base.push_str("/v1");
            }
            client::post(&format!("{base}/chat/completions"))
                .token(&key)
                .timeout(timeout)
                .json(json!({"model":model,"messages":[{"role":"user","content":"Reply OK"}],"max_tokens":16}))
                .await
        };
        let elapsed = started.elapsed().as_millis().min(i32::MAX as u128) as i32;
        let (status, body) = match response {
            Ok(r) => (r.status().as_u16() as i32, r.json::<Value>().ok().unwrap_or_default()),
            Err(_) => (0, Value::Null),
        };
        let answer = body
            .pointer(if gemini {
                "/candidates/0/content/parts/0/text"
            } else {
                "/choices/0/message/content"
            })
            .and_then(Value::as_str);
        let success: i16 = if (200..300).contains(&status) && answer.is_some_and(|s| !s.trim().is_empty()) {
            1
        } else {
            0
        };
        let hash = Sha256::digest(b"ai_connection_test")
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        db::query!("INSERT INTO system_ai_request_logs (feature_key,provider,model_name,request_hash,http_status,latency_ms,success_flag,created_by) VALUES ('ai_connection_test',{provider},{model},{hash},{status},{elapsed},{success},{actor})").statement().await?;
        if success != 1 {
            laravel::validation::invalid!(message => "Provider tidak merespons.");
        }
        Ok(())
    }
}

pub async fn recover_queue() -> laravel::Result<usize> {
    db::query!("UPDATE system_ai_request_queue SET status='failed',active_dedupe_key=NULL,completed_at=CURRENT_TIMESTAMP,lease_expires_at=NULL,error_message='Uji koneksi melewati batas waktu.' WHERE job_type='ai_connection_test' AND status='running' AND lease_expires_at<CURRENT_TIMESTAMP").statement().await?;
    let rows = db::query!(r#"WITH candidates AS (
        SELECT q.id FROM system_ai_request_queue q WHERE q.job_type='ai_connection_test' AND q.status='queued'
        AND COALESCE((q.references_json::jsonb->>'last_dispatch_at')::timestamptz,q.queued_at)<CURRENT_TIMESTAMP - INTERVAL '2 minutes'
        AND NOT EXISTS (SELECT 1 FROM jobs j WHERE j.payload::jsonb->>'job'='ai.test-connection' AND j.payload::jsonb->'data'->>'request_id'=q.id::text)
        ORDER BY q.queued_at,q.id LIMIT 10 FOR UPDATE OF q SKIP LOCKED
    ) UPDATE system_ai_request_queue q SET references_json=jsonb_set(q.references_json::jsonb,ARRAY['last_dispatch_at'],to_jsonb(CURRENT_TIMESTAMP::text))::text
      FROM candidates c WHERE q.id=c.id AND q.status='queued' RETURNING q.id"#).select().await?;
    let mut count = 0;
    for row in rows {
        let request_id: i64 = row.try_get("id")?;
        if (TestAiConnection { request_id })
            .dispatch()
            .on_queue("interviews")
            .await
            .is_ok()
        {
            count += 1;
        }
    }
    Ok(count)
}

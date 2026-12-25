use std::time::{Duration, Instant};

use laravel::db;
use laravel::http::client;
use laravel::queue::{Queueable, job};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::http::handlers::{roxy_chat, training_groups::DEVICE_CATALOG};

#[derive(Queueable)]
pub struct GenerateGroupIdentities {
    pub request_id: i64,
    pub actor: i32,
    pub unit: String,
    pub batch: i32,
    pub groups: Vec<i32>,
}

pub async fn recover_queue() -> laravel::Result<usize> {
    db::query!("UPDATE system_ai_request_queue SET status='failed',active_dedupe_key=NULL,completed_at=CURRENT_TIMESTAMP,lease_expires_at=NULL,error_message='Identitas kelompok melewati batas waktu. Identitas katalog dipertahankan.' WHERE job_type='training_group_identity' AND status='running' AND lease_expires_at<CURRENT_TIMESTAMP")
        .statement().await?;
    let rows = db::query!(r#"WITH candidates AS (
        SELECT q.id FROM system_ai_request_queue q WHERE q.job_type='training_group_identity' AND q.status='queued'
        AND COALESCE((q.references_json::jsonb->>'last_dispatch_at')::timestamptz,q.queued_at)<CURRENT_TIMESTAMP - INTERVAL '2 minutes'
        AND NOT EXISTS (SELECT 1 FROM jobs j WHERE j.payload::jsonb->>'job' LIKE '%GenerateGroupIdentities'
            AND j.payload::jsonb->'data'->>'request_id'=q.id::text)
        ORDER BY q.queued_at,q.id LIMIT 10 FOR UPDATE OF q SKIP LOCKED
    ) UPDATE system_ai_request_queue q SET references_json=jsonb_set(q.references_json::jsonb,ARRAY['last_dispatch_at'],to_jsonb(CURRENT_TIMESTAMP::text))::text
      FROM candidates c WHERE q.id=c.id AND q.status='queued' RETURNING q.id,q.requester_id,q.references_json"#)
        .select().await?;
    let mut count = 0;
    for row in rows {
        let request_id: i64 = row.try_get("id")?;
        let actor: i32 = row.try_get("requester_id")?;
        let raw: String = row.try_get("references_json")?;
        let refs: Value = serde_json::from_str(&raw).unwrap_or_default();
        let unit = refs["unit"].as_str().filter(|unit| matches!(*unit, "roxwood" | "alta"));
        let batch = refs["batch"]
            .as_i64()
            .and_then(|n| i32::try_from(n).ok())
            .filter(|n| (1..=26).contains(n));
        let groups = refs["groups"]
            .as_array()
            .and_then(|items| {
                items
                    .iter()
                    .map(|item| item.as_i64().and_then(|n| i32::try_from(n).ok()).filter(|n| *n > 0))
                    .collect::<Option<Vec<_>>>()
            })
            .filter(|groups| !groups.is_empty());
        let (Some(unit), Some(batch), Some(groups)) = (unit, batch, groups) else {
            db::query!("UPDATE system_ai_request_queue SET status='failed',active_dedupe_key=NULL,completed_at=CURRENT_TIMESTAMP,error_message='Referensi kelompok tidak valid.' WHERE id={request_id} AND status='queued'")
                .statement().await?;
            continue;
        };
        if (GenerateGroupIdentities {
            request_id,
            actor,
            unit: unit.to_owned(),
            batch,
            groups,
        })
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

#[derive(Deserialize)]
struct Identities {
    groups: Vec<Value>,
}

struct Identity {
    name: Option<String>,
    philosophy: Option<String>,
    mentor_summary: Option<String>,
}

fn group_identities(raw: &str, count: usize) -> Option<Vec<Identity>> {
    let cleaned = raw
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();
    let parsed: Identities = serde_json::from_str(cleaned).ok()?;
    if parsed.groups.len() != count || parsed.groups.iter().any(|group| !group.is_object()) {
        return None;
    }
    Some(
        parsed
            .groups
            .iter()
            .map(|group| {
                let field = |key: &str, limit: usize| {
                    group[key]
                        .as_str()
                        .map(str::trim)
                        .filter(|value| !value.is_empty() && value.chars().count() <= limit)
                        .map(str::to_owned)
                };
                Identity {
                    name: field("name", 150),
                    philosophy: field("philosophy", 1000),
                    mentor_summary: field("mentor_summary", 1000),
                }
            })
            .collect(),
    )
}

#[job(retry_for = 1.days(), max_errors = 3)]
impl GenerateGroupIdentities {
    fn middleware(&self) -> impl laravel::queue::IntoMiddleware {
        crate::jobs::ai_queue::wait_for_turn(self.request_id)
    }
    pub async fn handle(self) -> laravel::Result<()> {
        let request_id = self.request_id;
        let claimed = crate::actions::ai_queue::claim(request_id, "training_group_identity", 120, None, None).await?;
        if claimed.is_none() {
            return Ok(());
        }
        let result = self.generate().await;
        if matches!(result, Ok(true)) {
            db::query!("UPDATE system_ai_request_queue SET status='completed',completed_at=CURRENT_TIMESTAMP,active_dedupe_key=NULL,lease_expires_at=NULL WHERE id={request_id} AND status='running'").statement().await?;
        } else {
            db::query!("UPDATE system_ai_request_queue SET status='failed',completed_at=CURRENT_TIMESTAMP,active_dedupe_key=NULL,lease_expires_at=NULL,error_message='Identitas AI tidak tersedia. Identitas katalog tetap digunakan.' WHERE id={request_id} AND status='running'").statement().await?;
        }
        Ok(())
    }
}

impl GenerateGroupIdentities {
    async fn generate(&self) -> laravel::Result<bool> {
        let request_id = self.request_id;
        let actor = self.actor;
        let unit = self.unit.as_str();
        let batch = self.batch;
        let allowed = db::query!("SELECT id FROM user_rh WHERE id={actor} AND is_active=1 AND is_verified=1 AND lower(trim(role))<>'staff' AND (lower(coalesce(unit_code,'roxwood'))=lower({unit}) OR can_view_all_units=1)")
            .select_one().await?.is_some();
        let enabled = db::query!("SELECT coalesce((SELECT is_enabled FROM system_api_controls WHERE control_key='all_external_apis'),1)=1 AND coalesce((SELECT is_enabled FROM system_api_controls WHERE control_key='ai_providers'),1)=1 AS enabled")
            .select_one().await?.unwrap().try_get::<bool>("enabled")?;
        if !allowed || !enabled || self.groups.is_empty() {
            return Ok(false);
        }
        let settings = db::query!("SELECT provider,is_enabled,gemini_api_key,custom_api_key,custom_base_url,default_model,custom_default_model,timeout_seconds,max_output_tokens FROM system_ai_settings ORDER BY id LIMIT 1")
            .select_one().await?;
        let Some(settings) = settings else {
            return Ok(false);
        };
        if settings.try_get::<i16>("is_enabled")? != 1 {
            return Ok(false);
        }
        let provider: String = settings.try_get("provider")?;
        let gemini = provider == "gemini";
        if !gemini && provider != "openai_compatible" {
            return Ok(false);
        }
        let Some(key) =
            roxy_chat::key_value(settings.try_get(if gemini { "gemini_api_key" } else { "custom_api_key" })?)
        else {
            return Ok(false);
        };
        let model = settings
            .try_get::<Option<String>>(if gemini {
                "default_model"
            } else {
                "custom_default_model"
            })?
            .unwrap_or_default();
        if !roxy_chat::valid_provider_model(&model) || (gemini && model.contains('/')) {
            return Ok(false);
        }
        let base = if gemini {
            "https://generativelanguage.googleapis.com/v1beta".to_owned()
        } else {
            let raw: Option<String> = settings.try_get("custom_base_url")?;
            let Some(base) = raw.as_deref().and_then(roxy_chat::allowed_url) else {
                return Ok(false);
            };
            if url::Url::parse(&base).is_ok_and(|u| u.path() == "/") {
                format!("{base}/v1")
            } else {
                base
            }
        };
        let mut payload = Vec::new();
        for (index, group) in self.groups.iter().enumerate() {
            let group = *group;
            if db::query!("SELECT id FROM training_groups WHERE id={group} AND unit_code={unit} AND batch={batch} AND status='active'")
                .select_one().await?.is_none() { return Ok(false); }
            let members = db::query!("SELECT u.full_name,m.member_role FROM training_group_members m JOIN user_rh u ON u.id=m.user_id WHERE m.group_id={group} AND m.is_active=1 ORDER BY m.member_role,u.full_name")
                .select().await?;
            let mut trainees = Vec::new();
            let mut mentors = Vec::new();
            for member in members {
                let name: String = member.try_get("full_name")?;
                if member.try_get::<String>("member_role")? == "mentor" {
                    mentors.push(name);
                } else {
                    trainees.push(name);
                }
            }
            payload.push(json!({"group_number":index+1,"batch":batch,"trainees":trainees,"mentors":mentors}));
        }
        let catalog: Vec<_> = DEVICE_CATALOG.iter().map(|(name, _)| *name).collect();
        let prompt = format!(
            "Buat JSON valid {{\"groups\":[{{\"group_number\":1,\"name\":\"Kelompok ...\",\"philosophy\":\"...\",\"mentor_summary\":\"...\"}}]}}. Gunakan nama alat medis konkret yang berbeda untuk setiap kelompok dari daftar {:?}. Filosofi harus singkat, relevan dengan alat medis, dan terkait dinamika kelompok trainee serta mentor. Data kelompok: {}",
            catalog,
            json!(payload)
        );
        let timeout = Duration::from_secs(settings.try_get::<i32>("timeout_seconds")?.clamp(5, 120) as u64);
        let max = settings.try_get::<i32>("max_output_tokens")?.clamp(128, 8192);
        let started = Instant::now();
        let response = if gemini {
            client::post(&format!("{base}/models/{model}:generateContent")).header("x-goog-api-key",&key)
                .timeout(timeout).json(json!({"contents":[{"parts":[{"text":prompt}]}],"generationConfig":{"maxOutputTokens":max,"responseMimeType":"application/json"}})).await
        } else {
            client::post(&format!("{base}/chat/completions"))
                .token(&key)
                .timeout(timeout)
                .json(json!({"model":model,"messages":[{"role":"user","content":prompt}],"max_tokens":max}))
                .await
        };
        let (status, body) = match response {
            Ok(r) => (r.status().as_u16() as i32, r.json::<Value>().ok()),
            Err(_) => (0, None),
        };
        let body = body.unwrap_or(Value::Null);
        let identities = body
            .pointer(if gemini {
                "/candidates/0/content/parts/0/text"
            } else {
                "/choices/0/message/content"
            })
            .and_then(Value::as_str)
            .and_then(|raw| group_identities(raw, self.groups.len()));
        let success: i16 = if (200..300).contains(&status) && identities.is_some() {
            1
        } else {
            0
        };
        let hash = Sha256::digest(prompt.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let elapsed = started.elapsed().as_millis().min(i32::MAX as u128) as i32;
        db::query!("INSERT INTO system_ai_request_logs (feature_key,provider,model_name,request_hash,http_status,latency_ms,success_flag,created_by) VALUES ('training_group_identity',{provider},{model},{hash},{status},{elapsed},{success},{actor})").statement().await?;
        let Some(identities) = identities.filter(|_| success == 1) else {
            return Ok(false);
        };
        let applied = db::transaction(async |tx| {
            let active = db::query!(tx, "SELECT id FROM system_ai_request_queue WHERE id={request_id} AND status='running' AND lease_expires_at>=CURRENT_TIMESTAMP FOR UPDATE")
                .select_one().await?.is_some();
            if !active {
                return Ok(false);
            }
            for (group, identity) in self.groups.iter().zip(identities) {
                let group = *group;
                let summary = identity.mentor_summary.as_deref().map(str::trim).filter(|v| !v.is_empty());
                db::query!(tx,"UPDATE training_groups SET group_name=coalesce({identity.name},group_name),group_philosophy=coalesce({identity.philosophy},group_philosophy),mentor_summary=coalesce({summary},mentor_summary),updated_at=CURRENT_TIMESTAMP WHERE id={group} AND unit_code={unit} AND batch={batch} AND status='active'").statement().await?;
            }
            Ok(true)
        }).await?;
        Ok(applied)
    }
}

#[derive(Queueable)]
pub struct GenerateTrainingGroups {
    pub request_id: i64,
}

pub async fn recover_generation() -> laravel::Result<usize> {
    db::query!("UPDATE system_ai_request_queue SET status='failed',active_dedupe_key=NULL,completed_at=CURRENT_TIMESTAMP,lease_expires_at=NULL,error_message='Pembuatan kelompok melewati batas waktu. Periksa kelompok aktif sebelum mencoba lagi.' WHERE job_type='training_group_generate' AND status='running' AND lease_expires_at<CURRENT_TIMESTAMP")
        .statement().await?;
    let rows = db::query!(r#"WITH candidates AS (
        SELECT q.id FROM system_ai_request_queue q WHERE q.job_type='training_group_generate' AND q.status='queued'
        AND COALESCE((q.references_json::jsonb->>'last_dispatch_at')::timestamptz,q.queued_at)<CURRENT_TIMESTAMP - INTERVAL '2 minutes'
        AND NOT EXISTS (SELECT 1 FROM jobs j WHERE j.payload::jsonb->>'job'='training.generate-groups'
          AND j.payload::jsonb->'data'->>'request_id'=q.id::text)
        ORDER BY q.queued_at,q.id LIMIT 10 FOR UPDATE OF q SKIP LOCKED
    ) UPDATE system_ai_request_queue q SET references_json=jsonb_set(q.references_json::jsonb,ARRAY['last_dispatch_at'],to_jsonb(CURRENT_TIMESTAMP::text))::text
      FROM candidates c WHERE q.id=c.id AND q.status='queued' RETURNING q.id"#).select().await?;
    let mut count = 0;
    for row in rows {
        let request_id: i64 = row.try_get("id")?;
        if (GenerateTrainingGroups { request_id })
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

#[job(name = "training.generate-groups", retry_for = 1.days(), max_errors = 3)]
impl GenerateTrainingGroups {
    fn middleware(&self) -> impl laravel::queue::IntoMiddleware {
        crate::jobs::ai_queue::wait_for_turn(self.request_id)
    }
    pub async fn handle(self) -> laravel::Result<()> {
        let id = self.request_id;
        let claimed = crate::actions::ai_queue::claim(id, "training_group_generate", 180, None, None).await?;
        let Some(row) = claimed else {
            return Ok(());
        };
        let actor = row.requester_id;
        let raw = row.references;
        let refs: Value = serde_json::from_str(&raw).unwrap_or_default();
        let result = self.process(actor, &refs).await;
        match result {
            Ok(Some(summary)) => {
                let result = summary.to_string();
                db::query!("UPDATE system_ai_request_queue SET status='completed',result_json={result},completed_at=CURRENT_TIMESTAMP,active_dedupe_key=NULL,lease_expires_at=NULL WHERE id={id} AND status='running'").statement().await?;
            }
            _ => {
                db::query!("UPDATE system_ai_request_queue SET status='failed',error_message='Pembuatan kelompok gagal. Periksa akses, anggota online, dan pilihan mentor.',completed_at=CURRENT_TIMESTAMP,active_dedupe_key=NULL,lease_expires_at=NULL WHERE id={id} AND status='running'").statement().await?;
            }
        }
        Ok(())
    }

    async fn process(&self, actor: i32, refs: &Value) -> laravel::Result<Option<Value>> {
        let unit = refs["unit"].as_str().filter(|u| matches!(*u, "roxwood" | "alta"));
        let number = |key: &str| refs[key].as_i64().and_then(|n| i32::try_from(n).ok());
        let (Some(unit), Some(batch), Some(size)) = (unit, number("batch"), number("group_size")) else {
            return Ok(None);
        };
        if !(1..=26).contains(&batch) || !(1..=20).contains(&size) {
            return Ok(None);
        }
        let mentors: Option<Vec<i32>> = refs["mentor_ids"].as_array().and_then(|ids| {
            ids.iter()
                .map(|v| v.as_i64().and_then(|n| i32::try_from(n).ok()).filter(|n| *n > 0))
                .collect()
        });
        let Some(mentors) = mentors.filter(|v| v.len() <= 100) else {
            return Ok(None);
        };
        let allowed = db::query!("SELECT id FROM user_rh WHERE id={actor} AND is_active=1 AND is_verified=1 AND lower(trim(role))<>'staff' AND (lower(coalesce(unit_code,'roxwood'))=lower({unit}) OR can_view_all_units=1)")
            .select_one().await?.is_some();
        if !allowed {
            return Ok(None);
        }
        let (outcome, groups, trainees, managers) =
            crate::http::handlers::training_groups::generate_groups(actor, unit, batch, size, &mentors).await?;
        if outcome != 0 {
            return Ok(None);
        }
        let group_count = groups.len();
        let _ = crate::http::handlers::training_groups::queue_identities(actor, unit, batch, groups).await;
        Ok(Some(
            json!({"batch":batch,"group_count":group_count,"trainee_count":trainees,"manager_count":managers}),
        ))
    }
}

#[cfg(test)]
mod identity_tests {
    use super::group_identities;

    #[test]
    fn partial_responses_preserve_fields_for_catalog_fallback() {
        let identities = group_identities(
            r#"```json
            {"groups":[{"name":"Kelompok USG","philosophy":"","mentor_summary":" Mentor QA "}]}
            ```"#,
            1,
        )
        .unwrap();
        assert_eq!(identities[0].name.as_deref(), Some("Kelompok USG"));
        assert!(identities[0].philosophy.is_none());
        assert_eq!(identities[0].mentor_summary.as_deref(), Some("Mentor QA"));
    }

    #[test]
    fn mismatched_group_count_and_invalid_objects_are_rejected() {
        assert!(group_identities(r#"{"groups":[{}]}"#, 2).is_none());
        assert!(group_identities(r#"{"groups":[null]}"#, 1).is_none());
        assert!(group_identities("invalid", 1).is_none());
    }
}

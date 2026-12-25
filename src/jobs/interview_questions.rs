use laravel::db;
use laravel::http::client;
use laravel::queue::{Queueable, job};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::time::Duration;

use crate::http::handlers::roxy_chat;

#[derive(Queueable)]
pub struct PrepareInterview {
    pub request_id: i64,
    pub applicant_id: i32,
    pub interviewer_id: i32,
}

pub async fn recover_queue() -> laravel::Result<usize> {
    db::query!("UPDATE system_ai_request_queue SET status='failed',active_dedupe_key=NULL,completed_at=CURRENT_TIMESTAMP,lease_expires_at=NULL,error_message='Persiapan melewati batas waktu. Silakan coba lagi.' WHERE job_type='candidate_interview_prepare' AND status='running' AND lease_expires_at<CURRENT_TIMESTAMP")
        .statement().await?;
    let rows = db::query!(r#"WITH candidates AS (
        SELECT q.id FROM system_ai_request_queue q WHERE q.job_type='candidate_interview_prepare' AND q.status='queued'
        AND COALESCE((q.references_json::jsonb->>'last_dispatch_at')::timestamptz,q.queued_at)<CURRENT_TIMESTAMP - INTERVAL '2 minutes'
        AND NOT EXISTS (SELECT 1 FROM jobs j WHERE j.payload::jsonb->>'job' LIKE '%::PrepareInterview'
            AND j.payload::jsonb->'data'->>'request_id'=q.id::text)
        ORDER BY q.queued_at,q.id LIMIT 10 FOR UPDATE OF q SKIP LOCKED
    ) UPDATE system_ai_request_queue q SET references_json=jsonb_set(q.references_json::jsonb,ARRAY['last_dispatch_at'],to_jsonb(CURRENT_TIMESTAMP::text))::text
      FROM candidates c WHERE q.id=c.id AND q.status='queued' RETURNING q.id,q.requester_id,q.references_json"#)
        .select().await?;
    let mut count = 0;
    for row in rows {
        let request_id: i64 = row.try_get("id")?;
        let interviewer_id: i32 = row.try_get("requester_id")?;
        let references: String = row.try_get("references_json")?;
        let refs: Value = serde_json::from_str(&references).unwrap_or_default();
        let Some(applicant_id) = refs["applicant_id"].as_i64().and_then(|n| i32::try_from(n).ok()) else {
            continue;
        };
        if (PrepareInterview {
            request_id,
            applicant_id,
            interviewer_id,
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

#[job(retry_for = 1.days(), max_errors = 3)]
impl PrepareInterview {
    fn middleware(&self) -> impl laravel::queue::IntoMiddleware {
        crate::jobs::ai_queue::wait_for_turn(self.request_id)
    }
    pub async fn handle(self) -> laravel::Result<()> {
        let request_id = self.request_id;
        let actor = self.interviewer_id;
        let applicant = self.applicant_id;
        let claimed = crate::actions::ai_queue::claim(
            request_id,
            "candidate_interview_prepare",
            240,
            Some(actor),
            Some(("applicant_id", applicant.to_string())),
        )
        .await?;
        let Some(claimed) = claimed else {
            return Ok(());
        };
        let references = claimed.references;
        let refs: Value = serde_json::from_str(&references).unwrap_or_default();
        let summary = if refs["audit_only"] == true || (refs["regenerate"] == true && refs["summary_only"] != true) {
            Ok(false)
        } else if refs["summary_only"] == true {
            if refs["detail"] == true {
                super::candidate_summary::generate_detail_with_options(applicant, actor, refs["regenerate"] == true)
                    .await
            } else {
                super::candidate_summary::generate_with_options(applicant, actor, refs["regenerate"] == true).await
            }
        } else {
            super::candidate_summary::generate(self.applicant_id, self.interviewer_id).await
        };
        let result = if refs["audit_only"] == true {
            if refs["detail"] == true {
                super::candidate_audit::generate_for_detail(applicant, actor, refs["regenerate"] == true).await
            } else {
                super::candidate_audit::generate(applicant, actor, refs["regenerate"] == true).await
            }
        } else if refs["summary_only"] == true {
            summary
        } else {
            self.generate().await
        };
        match result {
            Ok(true) => {
                db::query!("UPDATE system_ai_request_queue SET status='completed',completed_at=CURRENT_TIMESTAMP,active_dedupe_key=NULL WHERE id={request_id}").statement().await?;
            }
            Ok(false) | Err(_) => {
                db::query!("UPDATE system_ai_request_queue SET status='failed',completed_at=CURRENT_TIMESTAMP,active_dedupe_key=NULL,error_message='Persiapan gagal. Periksa konfigurasi AI dan status kandidat, lalu coba lagi.' WHERE id={request_id}").statement().await?;
            }
        }
        Ok(())
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Question {
    pub text: String,
    pub category: String,
    pub criterion_code: String,
    pub intent: String,
    pub good_answer: String,
    pub bad_answer: String,
}

#[derive(Deserialize, Serialize)]
pub struct QuestionPack {
    pub recruitment_type: String,
    pub medical_questions: Vec<Question>,
    pub personal_questions: Vec<Question>,
}

fn valid_questions(questions: &[Question], category: &str) -> bool {
    questions.len() == 10
        && questions.iter().all(|q| {
            q.category == category
                && !q.text.trim().is_empty()
                && q.text.len() <= 1500
                && !q.criterion_code.is_empty()
                && q.criterion_code.len() <= 100
                && q.good_answer.len() <= 2000
                && q.bad_answer.len() <= 2000
                && q.intent.len() <= 1000
        })
}

fn parse_pack(
    status: i32,
    body: Option<&Value>,
    gemini: bool,
    track: &str,
    criteria: &[Value],
) -> Option<QuestionPack> {
    if !(200..300).contains(&status) {
        return None;
    }
    let path = if gemini {
        "/candidates/0/content/parts/0/text"
    } else {
        "/choices/0/message/content"
    };
    let raw = body?
        .pointer(path)?
        .as_str()?
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();
    let pack: QuestionPack = serde_json::from_str(raw).ok()?;
    let mut seen = std::collections::HashSet::new();
    if pack.recruitment_type != track
        || !valid_questions(&pack.medical_questions, "medis_sop")
        || !valid_questions(&pack.personal_questions, "non_medis_kepribadian")
        || !pack.medical_questions.iter().chain(&pack.personal_questions).all(|q| {
            seen.insert(q.text.trim().to_lowercase())
                && criteria.iter().any(|c| c["code"] == q.criterion_code)
                && [&q.intent, &q.good_answer, &q.bad_answer]
                    .iter()
                    .all(|s| !s.trim().is_empty())
        })
    {
        return None;
    }
    Some(pack)
}

impl PrepareInterview {
    async fn generate(&self) -> laravel::Result<bool> {
        let id = self.applicant_id;
        let hr = self.interviewer_id;
        let row = db::query!(
            "SELECT a.recruitment_type FROM medical_applicants a JOIN user_rh u ON u.id={hr} WHERE a.id={id} AND a.status IN ('ai_completed','interview') AND u.is_active=1 AND u.is_verified=1 AND (u.role IN ('Staff Manager','Manager','Assisten Manager','Lead Manager','Head Manager','Vice Director','Director') OR (u.role='Interviewer & Trainer' AND u.division IN ('Human Resource','Human Capital'))) AND NOT EXISTS (SELECT 1 FROM applicant_interview_results r WHERE r.applicant_id=a.id AND r.is_locked=1)"
        ).select_one().await?;
        let Some(row) = row else {
            return Ok(false);
        };
        let track: String = row.try_get("recruitment_type")?;
        let criteria = db::query!(
            "SELECT code,label FROM interview_criteria WHERE recruitment_type IN ('all',{track}) AND is_active=1 ORDER BY id"
        )
        .select()
        .await?
        .into_iter()
        .map(|r| -> laravel::Result<Value> {
            Ok(json!({"code":r.try_get::<String>("code")?,"label":r.try_get::<String>("label")?}))
        })
        .collect::<laravel::Result<Vec<_>>>()?;
        if criteria.is_empty() {
            return Ok(false);
        }
        let settings = db::query!("SELECT provider,is_enabled,gemini_api_key,custom_api_key,custom_base_url,custom_default_model,interview_question_model FROM system_ai_settings ORDER BY id LIMIT 1")
            .select_one().await?;
        let Some(s) = settings else {
            return Ok(false);
        };
        let enabled: bool = db::query!("SELECT COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='all_external_apis'),1)=1 AND COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='ai_providers'),1)=1 AS enabled")
            .select_one().await?.unwrap().try_get("enabled")?;
        if !enabled || s.try_get::<i16>("is_enabled")? != 1 {
            return Ok(false);
        }
        let provider: String = s.try_get("provider")?;
        let gemini = provider == "gemini";
        if !gemini && provider != "openai_compatible" {
            return Ok(false);
        }
        let key = roxy_chat::key_value(s.try_get(if gemini { "gemini_api_key" } else { "custom_api_key" })?);
        let Some(key) = key else {
            return Ok(false);
        };
        let model: String = s.try_get("interview_question_model")?;
        if !roxy_chat::valid_provider_model(&model) || (gemini && model.contains('/')) {
            return Ok(false);
        }
        let base = if gemini {
            "https://generativelanguage.googleapis.com/v1beta".to_owned()
        } else {
            let raw: Option<String> = s.try_get("custom_base_url")?;
            let Some(base) = raw.as_deref().and_then(roxy_chat::allowed_url) else {
                return Ok(false);
            };
            if url::Url::parse(&base).is_ok_and(|u| u.path() == "/") {
                format!("{base}/v1")
            } else {
                base
            }
        };
        let prompt = format!(
            "Buat 20 pertanyaan unik dan lengkap untuk wawancara kerja dalam bahasa Indonesia untuk {track}. Gunakan kriteria {criteria}. Keluarkan JSON saja dengan recruitment_type, medical_questions (10 pertanyaan kategori medis_sop), personal_questions (10 pertanyaan kategori non_medis_kepribadian). Setiap objek berisi text, category, criterion_code, intent, good_answer, bad_answer. Gunakan kode kriteria yang diberikan. Jangan sertakan data pribadi.",
            criteria = json!(criteria)
        );
        // A complete 20-question pack exceeds the default chat budget.
        let timeout = Duration::from_secs(120);
        let max = 8192;
        let response = if gemini {
            client::post(&format!("{base}/models/{model}:generateContent")).header("x-goog-api-key",&key).timeout(timeout)
                .json(json!({"contents":[{"parts":[{"text":prompt}]}],"generationConfig":{"responseMimeType":"application/json","maxOutputTokens":max}})).await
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
        let hash = Sha256::digest(prompt.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let pack = parse_pack(status, body.as_ref(), gemini, &track, &criteria);
        let success = i16::from(pack.is_some());
        db::query!("INSERT INTO system_ai_request_logs (feature_key,provider,model_name,request_hash,http_status,success_flag,created_by) VALUES ('interview_questions',{provider},{model},{hash},{status},{success},{hr})").statement().await?;
        let Some(pack) = pack else {
            return Ok(false);
        };
        let payload = serde_json::to_string(&pack)?;
        let request_id = self.request_id;
        let saved = db::transaction(async |tx| {
            let candidate = db::query!(tx, "SELECT id FROM medical_applicants WHERE id={id} AND status IN ('ai_completed','interview') FOR UPDATE").select_one().await?;
            if candidate.is_none() { return Ok(false); }
            let locked = db::query!(tx, "SELECT id FROM applicant_interview_results WHERE applicant_id={id} AND is_locked=1 UNION ALL SELECT id FROM applicant_final_decisions WHERE applicant_id={id} LIMIT 1").select_one().await?;
            if locked.is_some() { return Ok(false); }
            let request = db::query!(tx, "SELECT references_json::jsonb->>'regenerate' AS regenerate FROM system_ai_request_queue WHERE id={request_id} AND requester_id={hr} AND job_type='candidate_interview_prepare' AND status='running'").select_one().await?;
            let Some(request) = request else { return Ok(false); };
            if request.try_get::<Option<String>>("regenerate")?.as_deref() == Some("true") {
                db::query!(tx, "DELETE FROM applicant_interview_question_responses WHERE applicant_id={id} AND hr_id={hr}").statement().await?;
                db::query!(tx, "DELETE FROM applicant_interview_scores WHERE applicant_id={id} AND hr_id={hr}").statement().await?;
                db::query!(tx, "DELETE FROM applicant_interview_question_packs WHERE applicant_id={id} AND hr_id={hr}").statement().await?;
                crate::http::handlers::candidate_interviews::refresh_interview_result(tx, id).await?;
            }
            db::query!(tx, "INSERT INTO applicant_interview_question_packs (applicant_id,hr_id,recruitment_type,provider,model_name,question_pack_json) VALUES ({id},{hr},{track},{provider},{model},{payload}) ON CONFLICT (applicant_id,hr_id) DO NOTHING").statement().await?;
            Ok(true)
        }).await?;
        Ok(saved)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_success_requires_a_complete_valid_pack() {
        let questions = |category: &str| {
            (0..10)
                .map(|i| {
                    json!({
                        "text":format!("{category} {i}"), "category":category, "criterion_code":"team",
                        "intent":"coordination","good_answer":"cooperate","bad_answer":"ignore"
                    })
                })
                .collect::<Vec<_>>()
        };
        let mut pack = json!({"recruitment_type":"assistant_manager","medical_questions":questions("medis_sop"),
            "personal_questions":questions("non_medis_kepribadian")});
        let valid = |status, raw: String| {
            parse_pack(
                status,
                Some(&json!({"choices":[{"message":{"content":raw}}]})),
                false,
                "assistant_manager",
                &[json!({"code":"team"})],
            )
            .is_some()
        };
        assert!(valid(200, pack.to_string()));
        assert!(!valid(500, pack.to_string()));
        assert!(!valid(200, "{".into()));
        for (key, value) in [
            ("text", "medis_sop 0"),
            ("intent", " "),
            ("criterion_code", "unknown"),
            ("category", "wrong"),
        ] {
            let mut bad = pack.clone();
            bad["personal_questions"][0][key] = json!(value);
            assert!(!valid(200, bad.to_string()));
        }
        pack["medical_questions"].as_array_mut().unwrap().pop();
        assert!(!valid(200, pack.to_string()));
    }
}

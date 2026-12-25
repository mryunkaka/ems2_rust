use std::time::Duration;

use laravel::{db, http::client};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::http::handlers::roxy_chat;
use crate::jobs::candidate_summary::trait_scores;

fn parse_audit(raw: &str) -> Option<Value> {
    let cleaned = raw
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();
    let value: Value = serde_json::from_str(cleaned).ok()?;
    let realistic = value["realistic"].as_bool()?;
    let penalty = value["penalty"].as_f64()?.round().clamp(0.0, 25.0) as i32;
    let note = value["note"].as_str()?.trim();
    if note.is_empty() || note.len() > 2000 {
        return None;
    }
    Some(json!({"realistic":realistic,"penalty":penalty,"note":note}))
}

pub async fn generate(applicant: i32, actor: i32, regenerate: bool) -> laravel::Result<bool> {
    generate_with_mode(applicant, actor, regenerate, false).await
}

pub async fn generate_for_detail(applicant: i32, actor: i32, regenerate: bool) -> laravel::Result<bool> {
    generate_with_mode(applicant, actor, regenerate, true).await
}

async fn generate_with_mode(applicant: i32, actor: i32, regenerate: bool, detail: bool) -> laravel::Result<bool> {
    let row = db::query!("SELECT a.recruitment_type,r.answers_json,r.duration_seconds,r.risk_flags FROM medical_applicants a JOIN ai_test_results r ON r.applicant_id=a.id WHERE a.id={applicant} AND EXISTS (SELECT 1 FROM user_rh u WHERE u.id={actor} AND u.is_active=1 AND u.is_verified=1 AND (({detail} AND btrim(u.role)<>'' AND lower(btrim(u.role))<>'staff') OR u.role IN ('Staff Manager','Manager','Assisten Manager','Lead Manager','Head Manager','Vice Director','Director') OR (u.role='Interviewer & Trainer' AND u.division IN ('Human Resource','Human Capital')))) ORDER BY r.id DESC LIMIT 1")
        .select_one().await?;
    let Some(row) = row else { return Ok(false) };
    let track: String = row.try_get("recruitment_type")?;
    let answers: Value = serde_json::from_str(&row.try_get::<String>("answers_json")?).unwrap_or_default();
    let flags: Value = row
        .try_get::<Option<String>>("risk_flags")?
        .as_deref()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_else(|| json!({}));
    if !flags.is_object()
        || !answers.is_object()
        || (!regenerate && flags.get("ai_audit").is_some_and(|v| !v.is_null()))
    {
        return Ok(false);
    }
    let settings = db::query!("SELECT provider,is_enabled,gemini_api_key,custom_api_key,custom_base_url,custom_default_model,criteria_scoring_model,timeout_seconds,max_output_tokens FROM system_ai_settings ORDER BY id LIMIT 1")
        .select_one().await?;
    let Some(settings) = settings else { return Ok(false) };
    let enabled: bool = db::query!("SELECT COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='all_external_apis'),1)=1 AND COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='ai_providers'),1)=1 AS enabled")
        .select_one().await?.unwrap().try_get("enabled")?;
    if !enabled || settings.try_get::<i16>("is_enabled")? != 1 {
        return Ok(false);
    }
    let provider: String = settings.try_get("provider")?;
    let gemini = provider == "gemini";
    if !gemini && provider != "openai_compatible" {
        return Ok(false);
    }
    let key = roxy_chat::key_value(settings.try_get(if gemini { "gemini_api_key" } else { "custom_api_key" })?);
    let model: Option<String> = settings.try_get(if gemini {
        "criteria_scoring_model"
    } else {
        "custom_default_model"
    })?;
    let (Some(key), Some(model)) = (key, model) else {
        return Ok(false);
    };
    if !roxy_chat::valid_provider_model(&model) || (gemini && model.contains('/')) {
        return Ok(false);
    }
    let base = if gemini {
        "https://generativelanguage.googleapis.com/v1beta".to_owned()
    } else {
        let raw: Option<String> = settings.try_get("custom_base_url")?;
        let Some(mut base) = raw.as_deref().and_then(roxy_chat::allowed_url) else {
            return Ok(false);
        };
        if url::Url::parse(&base).is_ok_and(|u| u.path() == "/") {
            base.push_str("/v1");
        }
        base
    };
    let scores = trait_scores(&track, &answers);
    let scores: serde_json::Map<String, Value> = scores
        .as_object()
        .into_iter()
        .flatten()
        .map(|(key, value)| (key.clone(), value["score"].clone()))
        .collect();
    let duration = row.try_get::<Option<i32>>("duration_seconds")?.unwrap_or(0).max(0);
    let count = |answer: &str| {
        answers
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(_, v)| v.as_str() == Some(answer))
            .count()
    };
    let payload = json!({"recruitment_type":track,"trait_scores_0_100":scores,
        "bias_flags_terdeteksi_sistem":flags.get("bias").cloned().unwrap_or_else(|| json!([])),
        "jumlah_jawaban_ya":count("ya"),"jumlah_jawaban_tidak":count("tidak"),
        "durasi_pengerjaan":format!("{:02}:{:02}:{:02}",duration/3600,duration%3600/60,duration%60)});
    let prompt = format!(
        "Tinjau kewajaran statistik pola jawaban assessment untuk pemeriksaan petugas. Jangan menilai kelayakan kerja atau identitas kandidat. Kembalikan JSON saja dengan realistic (boolean), penalty (angka 0–25), note (penjelasan singkat bahasa Indonesia). Data: {payload}"
    );
    let timeout = Duration::from_secs(settings.try_get::<i32>("timeout_seconds")?.clamp(5, 120) as u64);
    let max = settings.try_get::<i32>("max_output_tokens")?.clamp(128, 8192);
    let response = if gemini {
        client::post(&format!("{base}/models/{model}:generateContent")).header("x-goog-api-key",&key).timeout(timeout)
            .json(json!({"contents":[{"role":"user","parts":[{"text":prompt}]}],"generationConfig":{"responseMimeType":"application/json","maxOutputTokens":max}})).await
    } else {
        client::post(&format!("{base}/chat/completions"))
            .token(&key)
            .timeout(timeout)
            .json(json!({"model":model,"messages":[{"role":"user","content":prompt}],"max_tokens":max}))
            .await
    };
    let (status, body) = match response {
        Ok(r) => (r.status().as_u16() as i32, r.json::<Value>().ok().unwrap_or_default()),
        Err(_) => (0, Value::Null),
    };
    let audit = body
        .pointer(if gemini {
            "/candidates/0/content/parts/0/text"
        } else {
            "/choices/0/message/content"
        })
        .and_then(Value::as_str)
        .and_then(parse_audit)
        .filter(|_| (200..300).contains(&status));
    let hash: String = Sha256::digest(prompt.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let feature = format!("assessment_audit_{track}_applicant_{applicant}");
    let success: i16 = if audit.is_some() { 1 } else { 0 };
    db::query!("INSERT INTO system_ai_request_logs (feature_key,provider,model_name,request_hash,http_status,success_flag,created_by) VALUES ({feature},{provider},{model},{hash},{status},{success},{actor})").statement().await?;
    let Some(mut audit) = audit else { return Ok(false) };
    let timestamp: String =
        db::query!("SELECT to_char(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta','YYYY-MM-DD HH24:MI:SS') AS stamp")
            .select_one()
            .await?
            .unwrap()
            .try_get("stamp")?;
    audit["model"] = json!(model);
    audit["reviewed_at"] = json!(timestamp);
    let audit = audit.to_string();
    db::query!("UPDATE ai_test_results SET risk_flags=jsonb_set(coalesce(nullif(risk_flags,'')::jsonb,jsonb_build_object()),ARRAY['ai_audit'],{audit}::jsonb,true)::text WHERE id=(SELECT id FROM ai_test_results WHERE applicant_id={applicant} ORDER BY id DESC LIMIT 1) AND ({regenerate} OR coalesce(nullif(risk_flags,'')::jsonb->'ai_audit','null'::jsonb)='null'::jsonb)")
        .statement().await?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_requires_structured_response() {
        assert!(parse_audit(r#"{"realistic":true,"penalty":4,"note":"Pola bervariasi"}"#).is_some());
        assert!(parse_audit(r#"{"realistic":"true","penalty":4,"note":"x"}"#).is_none());
        assert!(parse_audit("provider unavailable").is_none());
        assert_eq!(
            parse_audit(r#"{"realistic":false,"penalty":99,"note":"Tinjau"}"#).unwrap()["penalty"],
            25
        );
    }
}

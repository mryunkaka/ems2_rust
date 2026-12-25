use std::time::Duration;

use laravel::db;
use laravel::http::client;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::http::handlers::{candidate_interviews::question_bank, roxy_chat};

pub(crate) fn trait_scores(track: &str, answers: &Value) -> Value {
    let definitions: Value =
        serde_json::from_str(include_str!("../data/candidate_trait_items.json")).unwrap_or_default();
    let mut result = serde_json::Map::new();
    if let Some(traits) = definitions[track].as_object() {
        for (name, items) in traits {
            let (mut raw, mut max, mut used) = (0.0, 0.0, 0);
            if let Some(items) = items.as_object() {
                for (id, config) in items {
                    let Some(answer) = answers[id].as_str() else {
                        continue;
                    };
                    let mut value = if answer == "ya" { 1.0 } else { 0.0 };
                    if config["direction"] == "reverse" {
                        value = 1.0 - value;
                    }
                    let weight = config["weight"].as_f64().unwrap_or(1.0);
                    raw += value * weight;
                    max += weight;
                    used += 1;
                }
            }
            let score = if max > 0.0 {
                (raw / max * 10000.0_f64).round() / 100.0
            } else {
                50.0
            };
            result.insert(name.clone(), json!({"score":score,"items_used":used,"reliability":if used >= 8 {"good"} else if used >= 5 {"acceptable"} else if used >= 3 {"questionable"} else {"poor"}}));
        }
    }
    Value::Object(result)
}

fn render_summary(raw: &str) -> Option<String> {
    let cleaned = raw
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();
    let decoded: Value = match serde_json::from_str(cleaned) {
        Ok(value) => value,
        Err(_) if !cleaned.is_empty() && !cleaned.starts_with('{') && !cleaned.starts_with('[') => {
            return Some(cleaned.to_owned());
        }
        Err(_) => return None,
    };
    let mut lines = Vec::new();
    for key in ["summary", "summary_short", "summary_full"] {
        if let Some(s) = decoded[key].as_str().map(str::trim).filter(|s| !s.is_empty()) {
            lines.push(s.to_owned());
        }
    }
    for (key, label) in [
        ("strengths", "Kekuatan utama"),
        ("risks", "Area risiko / verifikasi"),
        ("follow_up_points", "Poin pendalaman interview"),
    ] {
        let values = decoded[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .collect::<Vec<_>>();
        if !values.is_empty() {
            lines.push(format!("{label}: {}.", values.join(", ")));
        }
    }
    (!lines.is_empty()).then(|| lines.join("\n\n"))
}

pub async fn generate(applicant: i32, actor: i32) -> laravel::Result<bool> {
    generate_with_options(applicant, actor, false).await
}

pub async fn generate_with_options(applicant: i32, actor: i32, regenerate: bool) -> laravel::Result<bool> {
    generate_with_mode(applicant, actor, regenerate, false).await
}

pub async fn generate_for_detail(applicant: i32, actor: i32) -> laravel::Result<bool> {
    generate_with_mode(applicant, actor, false, true).await
}

pub async fn generate_detail_with_options(applicant: i32, actor: i32, regenerate: bool) -> laravel::Result<bool> {
    generate_with_mode(applicant, actor, regenerate, true).await
}

async fn generate_with_mode(applicant: i32, actor: i32, regenerate: bool, detail: bool) -> laravel::Result<bool> {
    let row = db::query!("SELECT to_jsonb(a)::text AS candidate,to_jsonb(r)::text AS assessment,r.id AS result_id FROM medical_applicants a JOIN ai_test_results r ON r.applicant_id=a.id WHERE a.id={applicant} AND ({regenerate} OR (({detail} OR a.status IN ('ai_completed','interview')) AND (r.personality_summary IS NULL OR btrim(r.personality_summary)=''))) AND EXISTS (SELECT 1 FROM user_rh u WHERE u.id={actor} AND u.is_active=1 AND u.is_verified=1 AND (({detail} AND btrim(u.role)<>'' AND lower(btrim(u.role))<>'staff') OR u.role IN ('Staff Manager','Manager','Assisten Manager','Lead Manager','Head Manager','Vice Director','Director') OR (u.role='Interviewer & Trainer' AND u.division IN ('Human Resource','Human Capital')))) ORDER BY r.id DESC LIMIT 1")
        .select_one().await?;
    let Some(row) = row else {
        return Ok(false);
    };
    let candidate: Value = serde_json::from_str(&row.try_get::<String>("candidate")?)?;
    let assessment: Value = serde_json::from_str(&row.try_get::<String>("assessment")?)?;
    let track = candidate["recruitment_type"].as_str().unwrap_or("medical_candidate");
    let feature = if track == "assistant_manager" {
        "candidate_summary_assistant_manager"
    } else {
        "candidate_summary_medical_candidate"
    };
    let log_key = format!("{feature}_applicant_{applicant}");
    let template = db::query!("SELECT system_prompt,user_prompt_template FROM system_ai_prompt_templates WHERE feature_key={feature} AND is_active=1 ORDER BY id DESC LIMIT 1").select_one().await?;
    let Some(template) = template else {
        return Ok(false);
    };
    let logged =
        db::query!("SELECT id FROM system_ai_request_logs WHERE feature_key={log_key} AND success_flag=1 LIMIT 1")
            .select_one()
            .await?;
    if logged.is_some() && !regenerate {
        return Ok(false);
    }
    let settings = db::query!("SELECT provider,is_enabled,gemini_api_key,custom_api_key,custom_base_url,summary_model,custom_default_model,timeout_seconds,max_output_tokens FROM system_ai_settings ORDER BY id LIMIT 1").select_one().await?;
    let Some(settings) = settings else {
        return Ok(false);
    };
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
        "summary_model"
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
    let answers: Value = assessment["answers_json"]
        .as_str()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or(Value::Null);
    let bank = question_bank(track);
    let mut questions = bank.iter().collect::<Vec<_>>();
    questions.sort_by_key(|(id, _)| id.parse::<u32>().unwrap_or(u32::MAX));
    let entries = questions
        .into_iter()
        .map(|(id, question)| json!({"question":question,"answer":answers.get(id).unwrap_or(&Value::Null)}))
        .collect::<Vec<_>>();
    let yes = answers
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, v)| *v == "ya")
        .count();
    let no = answers
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, v)| *v == "tidak")
        .count();
    let duration = assessment["duration_seconds"].as_i64().unwrap_or(0);
    let payload = json!({
        "candidate": {"recruitment_type":track,"city_duration":candidate["city_duration"],"online_schedule":candidate["online_schedule"],"medical_experience":candidate["medical_experience"],"other_city_responsibility":candidate["other_city_responsibility"],"motivation":candidate["motivation"],"work_principle":candidate["work_principle"],"academy_ready":candidate["academy_ready"],"rule_commitment":candidate["rule_commitment"],"duty_duration":candidate["duty_duration"]},
        "assessment":{"score_total":assessment["score_total"],"decision":assessment["decision"],"duration_seconds":duration,"duration_text":format!("{:02}:{:02}:{:02}",duration/3600,duration%3600/60,duration%60),"yes_count":yes,"no_count":no,"trait_scores":trait_scores(track,&answers),"risk_flags":assessment["risk_flags"].as_str().and_then(|s| serde_json::from_str::<Value>(s).ok())},
        "answers":entries
    }).to_string();
    let system: Option<String> = template.try_get("system_prompt")?;
    let user: Option<String> = template.try_get("user_prompt_template")?;
    let Some(user) = user else {
        return Ok(false);
    };
    let prompt = user.replace("{{candidate_payload}}", &payload);
    let timeout = Duration::from_secs(settings.try_get::<i32>("timeout_seconds")?.clamp(5, 120) as u64);
    let max = settings.try_get::<i32>("max_output_tokens")?.clamp(128, 8192);
    let response = if gemini {
        client::post(&format!("{base}/models/{model}:generateContent")).header("x-goog-api-key",&key).timeout(timeout)
            .json(json!({"contents":[{"role":"user","parts":[{"text":system.unwrap_or_default()},{"text":prompt}]}],"generationConfig":{"maxOutputTokens":max}})).await
    } else {
        client::post(&format!("{base}/chat/completions")).token(&key).timeout(timeout)
            .json(json!({"model":model,"messages":[{"role":"system","content":system.unwrap_or_default()},{"role":"user","content":prompt}],"max_tokens":max})).await
    };
    let (status, body) = match response {
        Ok(r) => (r.status().as_u16() as i32, r.json::<Value>().ok().unwrap_or_default()),
        Err(_) => (0, Value::Null),
    };
    let raw = body
        .pointer(if gemini {
            "/candidates/0/content/parts/0/text"
        } else {
            "/choices/0/message/content"
        })
        .and_then(Value::as_str)
        .unwrap_or_default();
    let summary = render_summary(raw);
    let success: i16 = if (200..300).contains(&status) && summary.is_some() {
        1
    } else {
        0
    };
    let hash = Sha256::digest(payload.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    db::query!("INSERT INTO system_ai_request_logs (feature_key,provider,model_name,request_hash,http_status,success_flag,created_by) VALUES ({log_key},{provider},{model},{hash},{status},{success},{actor})").statement().await?;
    if success == 1 {
        let result_id: i32 = row.try_get("result_id")?;
        let previous = assessment["personality_summary"].as_str().map(str::to_owned);
        let saved = db::query!("UPDATE ai_test_results SET personality_summary={summary} WHERE id={result_id} AND personality_summary IS NOT DISTINCT FROM {previous} RETURNING id").select_one().await?;
        return Ok(saved.is_some());
    }
    Ok(success == 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires a private EMS2 historical audit file"]
    fn historical_trait_parity() {
        use std::io::{BufRead, BufReader};

        let path = std::env::var("EMS2_TRAIT_AUDIT_FILE").expect("private audit file required");
        let input = BufReader::new(std::fs::File::open(path).expect("open private audit file"));
        let (mut checked, mut mismatches, mut evaluation_mismatches) = (0, 0, 0);
        let mut decision_mismatches = 0;
        let mut differences = [0usize; 6];
        for line in input.lines() {
            let row: Value = serde_json::from_str(&line.expect("read audit row")).expect("parse audit row");
            let track = row["track"].as_str().expect("audit track");
            let actual = trait_scores(track, &row["answers"]);
            let expected = row["scores"].as_object().expect("audit scores");
            for (trait_name, score) in expected {
                let calculated = &actual[trait_name];
                if calculated["score"].as_f64() != score["score"].as_f64()
                    || calculated["items_used"] != score["items_used"]
                    || calculated["reliability"] != score["reliability"]
                {
                    mismatches += 1;
                }
            }
            let answers = serde_json::from_value(row["answers"].clone()).expect("audit answers");
            let order: Vec<String> = serde_json::from_value(row["order"].clone()).expect("audit answer order");
            let order: Vec<&str> = order.iter().map(String::as_str).collect();
            let result = crate::recruitment::assessment::evaluate_with_answer_order(
                track == "assistant_manager",
                &answers,
                &order,
                row["duration"].as_i64().unwrap_or_default() as i32,
                row["rule"].as_str().unwrap_or_default(),
                row["responsibility"].as_str().unwrap_or("-"),
                row["motivation"].as_str().unwrap_or_default(),
            );
            let decision = crate::recruitment::assessment::evaluate_decision(
                track == "assistant_manager",
                &answers,
                &order,
                row["duration"].as_i64().unwrap_or_default() as i32,
                row["rule"].as_str().unwrap_or_default(),
                row["responsibility"].as_str().unwrap_or("-"),
                row["motivation"].as_str().unwrap_or_default(),
            );
            let expected_decision = &row["decision_evaluation"];
            let decision_scores_match = expected_decision["scores"]
                .as_object()
                .unwrap()
                .iter()
                .all(|(name, score)| decision.scores.get(name).copied() == score["score"].as_f64());
            if !decision_scores_match
                || serde_json::to_value(&decision.bias).unwrap() != expected_decision["bias"]
                || serde_json::to_value(&decision.cross).unwrap() != expected_decision["cross"]
                || Some(decision.total) != expected_decision["total"].as_f64()
                || Some(decision.decision.as_str()) != expected_decision["decision"].as_str()
            {
                decision_mismatches += 1;
            }
            if let Some(combined) = expected_decision["combined"].as_object() {
                let (score, pass) = crate::recruitment::assessment::combined_decision(
                    decision.total,
                    combined["interview"].as_f64().unwrap(),
                    combined["confidence"].as_f64().unwrap(),
                    &decision.decision,
                );
                if Some(score) != combined["score"].as_f64()
                    || (if pass { "lolos" } else { "tidak_lolos" }) != combined["result"].as_str().unwrap()
                {
                    decision_mismatches += 1;
                }
            }
            let scores_match = expected
                .iter()
                .all(|(name, score)| result.scores.get(name).copied() == score["score"].as_f64());
            for (count, differs) in differences.iter_mut().zip([
                !scores_match,
                serde_json::to_value(&result.bias).unwrap() != row["bias"],
                serde_json::to_value(&result.cross).unwrap() != row["cross"],
                Some(result.total) != row["total"].as_f64(),
                Some(result.decision.as_str()) != row["decision"].as_str(),
                Some(result.narrative.as_str()) != row["narrative"].as_str(),
            ]) {
                *count += usize::from(differs);
            }
            if !scores_match
                || serde_json::to_value(&result.bias).unwrap() != row["bias"]
                || serde_json::to_value(&result.cross).unwrap() != row["cross"]
                || Some(result.total) != row["total"].as_f64()
                || Some(result.decision.as_str()) != row["decision"].as_str()
                || Some(result.narrative.as_str()) != row["narrative"].as_str()
            {
                evaluation_mismatches += 1;
            }
            checked += 1;
        }
        eprintln!(
            "Historical rows checked={checked}, differing traits={mismatches}, differing evaluations={evaluation_mismatches}, score/bias/cross/total/decision/narrative={differences:?}"
        );
        assert!(checked > 0, "no historical rows checked");
        assert_eq!(mismatches, 0, "historical trait differences");
        assert_eq!(evaluation_mismatches, 0, "historical evaluation differences");
        eprintln!("Historical decision-page differences={decision_mismatches}");
        assert_eq!(decision_mismatches, 0, "historical decision-page differences");
    }

    #[test]
    fn trait_scores_match_ems2_for_alternating_answers() {
        let answers = Value::Object(
            (1..=80)
                .map(|i| (i.to_string(), json!(if i % 2 == 1 { "ya" } else { "tidak" })))
                .collect(),
        );
        let scores = trait_scores("medical_candidate", &answers);
        assert_eq!(scores["focus"]["score"], 67.86);
        assert_eq!(scores["social"]["score"], 78.72);
        assert_eq!(scores["honesty_humility"]["score"], 50.0);
        assert_eq!(scores["honesty_humility"]["reliability"], "good");
    }
}

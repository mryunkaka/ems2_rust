use laravel::auth::Authenticated;
use laravel::db;
use laravel::hash::{self, Password};
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Params, Query, Redirect, Valid};
use laravel::storage::{self, FileResponse};
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::sync::OnceLock;

use crate::http::handlers::promotion_requirements::can_manage;
use crate::jobs::interview_questions::{PrepareInterview, QuestionPack};
use crate::models::UserRh;

pub(crate) async fn can_interview(user: &UserRh) -> laravel::Result<bool> {
    Ok(crate::http::middleware::dashboard_access::Access::load(user)
        .await?
        .permits("recruitment-candidates"))
}

async fn authorize_candidate(user: &UserRh, id: i32) -> laravel::Result<()> {
    let access = crate::http::middleware::dashboard_access::Access::load(user).await?;
    if access.permits("assistant-manager-candidates") {
        return Ok(());
    }
    if !access.permits("recruitment-candidates")
        || db::query!("SELECT id FROM medical_applicants WHERE id={id} AND recruitment_type='medical_candidate'")
            .select_one()
            .await?
            .is_none()
    {
        laravel::abort!(403);
    }
    Ok(())
}

fn authorize_decision(user: &UserRh) -> laravel::Result<()> {
    if crate::http::middleware::normalize_role(&user.role) == "staff" {
        laravel::abort!(403);
    }
    Ok(())
}

pub(crate) async fn can_manage_sessions(user: &UserRh) -> laravel::Result<bool> {
    if user.is_programmer_roxwood() {
        return Ok(true);
    }
    use crate::http::middleware::{normalize_division, normalize_role};
    if normalize_role(&user.role) != "head manager" {
        return Ok(false);
    }
    let division = db::query!("SELECT division FROM user_rh WHERE id={user.id}::bigint")
        .select_one()
        .await?
        .and_then(|row| row.try_get::<Option<String>>("division").ok().flatten());
    Ok(normalize_division(division.as_deref().unwrap_or_default()) == "human resource")
}

#[derive(Serialize)]
struct Criterion {
    id: i32,
    code: String,
    label: String,
    weight: i32,
    score: Option<i16>,
}

#[derive(Serialize)]
struct DecisionSummary {
    test: f64,
    test_recommendation: String,
    interview: f64,
    confidence: f64,
    grade: String,
    reviewers: i64,
    combined: f64,
    recommendation: String,
    preview: bool,
    flags: Value,
}

struct InterviewCalculation {
    reviewers: i64,
    score: f64,
    grade: &'static str,
    confidence: f64,
    flags: String,
}

fn calculate_interview(averages: &[f64]) -> Option<InterviewCalculation> {
    if averages.is_empty() {
        return None;
    }
    let base = averages.iter().sum::<f64>() / averages.len() as f64;
    let deviation = (averages.iter().map(|v| (v - base).powi(2)).sum::<f64>() / averages.len() as f64).sqrt();
    let consistency = (1.0 - deviation / 3.0).clamp(0.85, 1.0);
    let round = |v: f64| (v * 100.0).round() / 100.0;
    let score = round(base * 20.0 * consistency);
    let grade = if score >= 85.0 {
        "sangat_baik"
    } else if score >= 70.0 {
        "baik"
    } else if score >= 55.0 {
        "sedang"
    } else if score >= 40.0 {
        "buruk"
    } else {
        "sangat_buruk"
    };
    let variance = if deviation > 1.0 {
        "tinggi"
    } else if deviation > 0.5 {
        "sedang"
    } else {
        "rendah"
    };
    Some(InterviewCalculation {
        reviewers: averages.len() as i64,
        score,
        grade,
        confidence: round(100.0 * consistency),
        flags: json!({"score_variance":variance}).to_string(),
    })
}

async fn interview_calculation(
    tx: &mut db::AnyTransaction<'_>,
    id: i32,
) -> laravel::Result<Option<InterviewCalculation>> {
    let rows = db::query!(tx,"SELECT (SUM(s.score*c.weight)::float8 / NULLIF(SUM(c.weight),0)) AS average FROM applicant_interview_scores s JOIN interview_criteria c ON c.id=s.criteria_id WHERE s.applicant_id={id} GROUP BY s.hr_id HAVING SUM(c.weight)>0 ORDER BY s.hr_id")
        .select().await?;
    let averages = rows
        .iter()
        .map(|r| r.try_get::<f64>("average"))
        .collect::<laravel::Result<Vec<_>>>()?;
    Ok(calculate_interview(&averages))
}

pub(crate) fn question_bank(track: &str) -> &'static serde_json::Map<String, Value> {
    static MEDICAL: OnceLock<serde_json::Map<String, Value>> = OnceLock::new();
    static ASSISTANT: OnceLock<serde_json::Map<String, Value>> = OnceLock::new();
    let (cell, source) = if track == "assistant_manager" {
        (
            &ASSISTANT,
            include_str!("../../data/assistant_candidate_questions.json"),
        )
    } else {
        (&MEDICAL, include_str!("../../data/medical_candidate_questions.json"))
    };
    cell.get_or_init(|| serde_json::from_str(source).expect("candidate question bank"))
}

fn private_document_path(path: &str) -> bool {
    (path.starts_with("applicant-documents/") || path.starts_with("storage/applicants/"))
        && !path.contains('\\')
        && !path
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
}

pub(crate) async fn delete_linked_candidate_account(
    tx: &mut db::AnyTransaction<'_>,
    account: i32,
    actor: u64,
) -> laravel::Result<Option<Vec<String>>> {
    if i64::from(account) == actor as i64 {
        return Ok(None);
    }
    let row = db::query!(
        tx,
        "SELECT file_ktp,file_skb,file_sim FROM user_rh WHERE id={account} FOR UPDATE"
    )
    .select_one()
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let references = db::query!(
        tx,
        r#"SELECT DISTINCT format('%I.%I',n.nspname,t.relname) AS relation,quote_ident(a.attname) AS column_name
        FROM pg_constraint c JOIN pg_class t ON t.oid=c.conrelid
        JOIN pg_namespace n ON n.oid=t.relnamespace
        JOIN pg_attribute a ON a.attrelid=t.oid AND a.attnum=c.conkey[1]
        WHERE c.contype='f' AND c.confrelid='user_rh'::regclass AND cardinality(c.conkey)=1"#
    )
    .select()
    .await?;
    for reference in references {
        let relation: String = reference.try_get("relation")?;
        let column: String = reference.try_get("column_name")?;
        let sql = format!("SELECT 1 AS present FROM {relation} WHERE {column}=$1 LIMIT 1");
        // Identifiers are quoted by PostgreSQL from its own catalog.
        if tx
            .query(sqlx::AssertSqlSafe(sql))
            .bind(account)
            .select_one()
            .await?
            .is_some()
        {
            return Ok(None);
        }
    }
    let paths = ["file_ktp", "file_skb", "file_sim"]
        .into_iter()
        .filter_map(|column| row.try_get::<Option<String>>(column).ok().flatten())
        .collect();
    db::query!(tx, "DELETE FROM user_rh WHERE id={account}")
        .statement()
        .await?;
    Ok(Some(paths))
}

pub(crate) async fn cleanup_candidate_files(paths: Vec<String>) -> laravel::Result<()> {
    let disk = storage::disk("local")?;
    for path in paths {
        if path.starts_with("storage/") || (!private_document_path(&path) && !candidate_account_document_path(&path)) {
            continue;
        }
        let referenced = db::query!("SELECT id FROM applicant_documents WHERE file_path={path} UNION ALL SELECT id FROM user_rh WHERE file_ktp={path} OR file_skb={path} OR file_sim={path} LIMIT 1")
            .select_one().await?;
        if referenced.is_none() {
            let _ = disk.delete(&path).await;
        }
    }
    Ok(())
}

pub(crate) async fn can_delete_candidate(user: &UserRh, track: &str) -> laravel::Result<bool> {
    use crate::http::middleware::{normalize_division, normalize_role};
    let division: Option<String> = db::query!("SELECT division FROM user_rh WHERE id={user.id}::bigint")
        .select_one()
        .await?
        .and_then(|row| row.try_get::<Option<String>>("division").ok().flatten());
    let division = normalize_division(division.as_deref().unwrap_or_default());
    let role = normalize_role(&user.role);
    Ok(role != "staff"
        && (track == "assistant_manager" || role != "interviewer & trainer")
        && (user.is_programmer_roxwood()
            || matches!(division.as_str(), "human capital" | "human resource" | "executive")
            || (track == "assistant_manager" && division == "general affair")))
}

pub(crate) async fn delete_candidate(user: &UserRh, id: i32, reason: &str) -> laravel::Result<Redirect> {
    let track = db::query!("SELECT recruitment_type FROM medical_applicants WHERE id={id}")
        .select_one()
        .await?
        .map(|row| row.try_get::<String>("recruitment_type"))
        .transpose()?;
    let Some(track) = track else {
        invalid!(applicant_id => "Kandidat tidak ditemukan.");
    };
    if !can_delete_candidate(user, &track).await? {
        laravel::abort!(403);
    }
    let deleted = db::transaction(async |tx| {
        let applicant = db::query!(tx,"SELECT recruitment_type FROM medical_applicants WHERE id={id} FOR UPDATE").select_one().await?;
        let Some(applicant) = applicant else { return Ok(None); };
        let pending = db::query!(tx,"SELECT id FROM system_ai_request_queue WHERE job_type='candidate_interview_prepare' AND references_json::jsonb->>'applicant_id'={id}::text AND status IN ('queued','running') LIMIT 1").select_one().await?;
        if pending.is_some() { return Ok(None); }
        let decision = db::query!(tx,"SELECT final_result,linked_user_id FROM applicant_final_decisions WHERE applicant_id={id} FOR UPDATE").select_one().await?;
        let mut paths = Vec::new();
        if let Some(decision) = decision.filter(|_| track != "assistant_manager") {
            let result: String = decision.try_get("final_result")?;
            let linked: Option<i32> = decision.try_get("linked_user_id")?;
            if result == "lolos" {
                let Some(account) = linked else { return Ok(None); };
                let Some(files) = delete_linked_candidate_account(tx, account, user.id).await? else { return Ok(None); };
                paths.extend(files);
            }
        }
        let locked_track: String = applicant.try_get("recruitment_type")?;
        if locked_track != track { return Ok(None); }
        if track != "assistant_manager" {
            for row in db::query!(tx,"SELECT file_path FROM applicant_documents WHERE applicant_id={id}").select().await? {
                paths.push(row.try_get::<String>("file_path")?);
            }
        }
        db::query!(tx,"INSERT INTO candidate_action_audits (applicant_id,actor_id,action,reason) VALUES ({id},{user.id}::bigint,'delete_candidate',{reason})").statement().await?;
        db::query!(tx,"DELETE FROM medical_applicants WHERE id={id}").statement().await?;
        Ok(Some((track,paths)))
    }).await?;
    let Some((track, paths)) = deleted else {
        invalid!(applicant_id => "Kandidat tidak tersedia, antrean aktif, atau akun tertaut masih memiliki data terkait.");
    };
    cleanup_candidate_files(paths).await?;
    Ok(Redirect::to(if track == "assistant_manager" {
        "/dashboard/assistant-manager-candidates"
    } else {
        "/dashboard/candidates"
    })
    .with(
        "status",
        "Kandidat dan akun tertaut yang tidak memiliki data lain berhasil dihapus.",
    ))
}

fn candidate_account_document_path(path: &str) -> bool {
    ((path.starts_with("user-documents/") || path.starts_with("storage/user_docs/"))
        || path.starts_with("managed-medical-documents/"))
        && !path.contains('\\')
        && !path
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
}

fn available_candidate_document(path: &str) -> bool {
    if !private_document_path(path) && !candidate_account_document_path(path) {
        return false;
    }
    let root = std::path::Path::new("storage/app/private");
    match (root.canonicalize(), root.join(path).canonicalize()) {
        (Ok(root), Ok(file)) => file.starts_with(root) && file.is_file(),
        _ => false,
    }
}

async fn account_document_for_candidate(id: i32, field: &str) -> laravel::Result<Option<String>> {
    let unit = crate::http::unit_scope::hospital();
    let row = db::query!("SELECT u.id,to_jsonb(u)->>{field} AS path FROM medical_applicants a JOIN user_rh u ON upper(btrim(u.citizen_id))=upper(btrim(a.citizen_id)) WHERE a.id={id} AND nullif(btrim(a.citizen_id),'') IS NOT NULL AND lower(coalesce(u.unit_code,'roxwood'))={unit} AND (SELECT count(*) FROM user_rh other WHERE lower(coalesce(other.unit_code,'roxwood'))={unit} AND upper(trim(other.citizen_id))=upper(trim(a.citizen_id)))=1 LIMIT 1")
        .select_one().await?;
    let Some(row) = row else { return Ok(None) };
    let user_id: i32 = row.try_get("id")?;
    let path: Option<String> = row.try_get("path")?;
    let Some(path) = path.filter(|p| !p.trim().is_empty()) else {
        return Ok(None);
    };
    if available_candidate_document(&path) {
        return Ok(Some(path));
    }
    let hash: String = Sha256::digest(path.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let recovered =
        db::query!("SELECT file_path FROM user_document_recoveries WHERE user_id={user_id} AND reference_hash={hash}")
            .select_one()
            .await?
            .and_then(|r| r.try_get::<String>("file_path").ok());
    Ok(Some(
        recovered
            .filter(|p| p.starts_with("user-documents/recovered/") && available_candidate_document(p))
            .unwrap_or(path),
    ))
}

async fn decision_summary(id: i32, allow_preview: bool) -> laravel::Result<Option<DecisionSummary>> {
    let row = db::query!("SELECT t.answers_json,t.duration_seconds,a.recruitment_type,a.rule_commitment,
      a.other_city_responsibility,a.motivation,r.id AS result_id,r.average_score::text AS average,r.ml_confidence::text AS confidence,r.ml_flags,r.final_grade,r.total_hr
      FROM medical_applicants a JOIN LATERAL (SELECT answers_json,duration_seconds FROM ai_test_results WHERE applicant_id=a.id ORDER BY id DESC LIMIT 1) t ON true
      LEFT JOIN applicant_interview_results r ON r.applicant_id=a.id AND r.is_locked=1 WHERE a.id={id}")
        .select_one().await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let preview = row.try_get::<Option<i32>>("result_id")?.is_none();
    let (interview, confidence, grade, reviewers, flags) = if preview {
        if !allow_preview {
            return Ok(None);
        }
        let Some(calculation) = db::transaction(async |tx| interview_calculation(tx, id).await).await? else {
            return Ok(None);
        };
        (
            calculation.score,
            calculation.confidence,
            calculation.grade.to_owned(),
            calculation.reviewers,
            calculation.flags,
        )
    } else {
        let average: Option<String> = row.try_get("average")?;
        let confidence: Option<String> = row.try_get("confidence")?;
        let Some(interview) = average.and_then(|value| value.parse::<f64>().ok()) else {
            return Ok(None);
        };
        (
            interview,
            confidence
                .and_then(|value| value.parse::<f64>().ok())
                .unwrap_or_default(),
            row.try_get::<Option<String>>("final_grade")?.unwrap_or_default(),
            i64::from(row.try_get::<Option<i32>>("total_hr")?.unwrap_or_default()),
            row.try_get::<Option<String>>("ml_flags")?.unwrap_or_default(),
        )
    };
    let raw: String = row.try_get("answers_json")?;
    let entries = serde_json::from_str::<super::recruitment_candidates::OrderedAnswers>(&raw)
        .map(|answers| answers.0)
        .unwrap_or_default();
    let order: Vec<&str> = entries.iter().map(|(_, answer)| answer.as_str()).collect();
    let answers = entries.iter().cloned().collect();
    let track: String = row.try_get("recruitment_type")?;
    let rule: String = row.try_get("rule_commitment")?;
    let responsibility: Option<String> = row.try_get("other_city_responsibility")?;
    let motivation: Option<String> = row.try_get("motivation")?;
    let duration: Option<i32> = row.try_get("duration_seconds")?;
    let assessment = crate::recruitment::assessment::evaluate_decision(
        track == "assistant_manager",
        &answers,
        &order,
        duration.unwrap_or_default(),
        &rule,
        responsibility.as_deref().unwrap_or("-"),
        motivation.as_deref().unwrap_or_default(),
    );
    let test = assessment.total;
    let (combined, pass) =
        crate::recruitment::assessment::combined_decision(test, interview, confidence, &assessment.decision);
    Ok(Some(DecisionSummary {
        test,
        test_recommendation: assessment.decision,
        interview,
        confidence,
        grade,
        reviewers,
        combined,
        recommendation: if pass { "lolos" } else { "tidak_lolos" }.into(),
        preview,
        flags: serde_json::from_str(&flags).unwrap_or_else(|_| json!({})),
    }))
}

pub async fn show(Authenticated(user): Authenticated<UserRh>, Params(id): Params<i32>) -> laravel::Result<Page> {
    render_candidate(user, id, false, false).await
}

pub async fn detail(Authenticated(user): Authenticated<UserRh>, Params(id): Params<i32>) -> laravel::Result<Page> {
    render_candidate(user, id, true, false).await
}

pub async fn decision_page(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
) -> laravel::Result<Page> {
    render_candidate(user, id, true, true).await
}

async fn render_candidate(user: UserRh, id: i32, read_only: bool, decision_only: bool) -> laravel::Result<Page> {
    authorize_candidate(&user, id).await?;
    let hr = user.id as i32;
    let row = db::query!("SELECT ic_name,citizen_id,jenis_kelamin,ooc_age,ic_phone,city_duration,other_city_responsibility,academy_ready,recruitment_type,status,medical_experience,motivation,work_principle,online_schedule,duty_duration,academy_reason,rule_commitment FROM medical_applicants WHERE id={id}")
        .select_one().await?;
    let Some(r) = row else {
        laravel::abort!(404);
    };
    let track: String = r.try_get("recruitment_type")?;
    let candidate = json!({
        "id":id,"name":r.try_get::<String>("ic_name")?,"track":track,
        "citizen":r.try_get::<Option<String>>("citizen_id")?,
        "gender":r.try_get::<Option<String>>("jenis_kelamin")?,
        "age":r.try_get::<Option<i32>>("ooc_age")?,
        "phone":r.try_get::<Option<String>>("ic_phone")?,
        "city_duration":r.try_get::<Option<String>>("city_duration")?,
        "other":r.try_get::<Option<String>>("other_city_responsibility")?,
        "ready":r.try_get::<Option<String>>("academy_ready")?,
        "status":r.try_get::<Option<String>>("status")?,
        "experience":r.try_get::<Option<String>>("medical_experience")?,
        "motivation":r.try_get::<Option<String>>("motivation")?,
        "principle":r.try_get::<Option<String>>("work_principle")?,
        "schedule":r.try_get::<Option<String>>("online_schedule")?,
        "duty":r.try_get::<Option<String>>("duty_duration")?,
        "academy":r.try_get::<Option<String>>("academy_reason")?,
        "commitment":r.try_get::<Option<String>>("rule_commitment")?
    });
    let source_snapshot = db::query!("SELECT status_label,ai_decision_label,outcome_and_interviewer,captured_at::text AS captured_at FROM candidate_source_exports WHERE applicant_id={id} AND is_current")
        .select_one().await?
        .map(|row| -> laravel::Result<Value> {
            Ok(json!({
                "status": row.try_get::<String>("status_label")?,
                "ai_decision": row.try_get::<String>("ai_decision_label")?,
                "outcome": row.try_get::<String>("outcome_and_interviewer")?,
                "captured_at": row.try_get::<String>("captured_at")?
            }))
        }).transpose()?;
    let source_interviews: Vec<Value> = if read_only && !decision_only {
        db::query!(
            r#"SELECT s.reviewer_id,u.full_name,s.source_data::text AS data,s.captured_at::text AS captured_at
          FROM ems2_interview_history_snapshots s
          JOIN medical_applicants a ON a.id=s.applicant_id JOIN user_rh u ON u.id=s.reviewer_id
          WHERE s.applicant_id={id} AND s.is_current
            AND s.applicant_fingerprint=md5(concat_ws(chr(31),
              coalesce(a.ic_name::text,''),coalesce(a.citizen_id::text,''),coalesce(a.recruitment_type::text,''),
              coalesce(a.target_role::text,''),coalesce(a.ga_batch::text,''),coalesce(a.motivation::text,''),
              coalesce(a.work_principle::text,''),coalesce(a.ic_phone::text,'')))
            AND s.reviewer_fingerprint=md5(concat_ws(chr(31),
              coalesce(u.full_name::text,''),coalesce(u.citizen_id::text,''),coalesce(u.unit_code::text,'')))
          ORDER BY s.reviewer_id"#
        )
        .select()
        .await?
        .into_iter()
        .map(|row| -> laravel::Result<Value> {
            let data: String = row.try_get("data")?;
            Ok(
                json!({"reviewer_id":row.try_get::<i32>("reviewer_id")?,"reviewer":row.try_get::<String>("full_name")?,
                "captured_at":row.try_get::<String>("captured_at")?,
                "data":serde_json::from_str::<Value>(&data).unwrap_or_default()}),
            )
        })
        .collect::<laravel::Result<Vec<_>>>()?
    } else {
        Vec::new()
    };
    let assessment = db::query!(
        "SELECT score_total::float8 AS score_total,consistency_score,focus_score,honesty_score,attitude_score,loyalty_score,social_score,personality_summary,decision FROM ai_test_results WHERE applicant_id={id} ORDER BY id DESC LIMIT 1"
    ).select_one().await?;
    let mut assessment = match assessment {
        Some(r) => Some(json!({
            "total":r.try_get::<Option<f64>>("score_total")?,
            "consistency":r.try_get::<Option<i32>>("consistency_score")?,
            "focus":r.try_get::<Option<i32>>("focus_score")?,
            "honesty":r.try_get::<Option<i32>>("honesty_score")?,
            "attitude":r.try_get::<Option<i32>>("attitude_score")?,
            "loyalty":r.try_get::<Option<i32>>("loyalty_score")?,
            "social":r.try_get::<Option<i32>>("social_score")?,
            "summary":r.try_get::<Option<String>>("personality_summary")?,
            "decision":r.try_get::<Option<String>>("decision")?
        })),
        None => None,
    };
    let detail = db::query!("SELECT answers_json,duration_seconds,risk_flags FROM ai_test_results WHERE applicant_id={id} ORDER BY id DESC LIMIT 1")
        .select_one().await?;
    let detail =
        match detail {
            Some(row) => {
                let raw: String = row.try_get("answers_json")?;
                let answers: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
                let bank = question_bank(&track);
                let mut items = answers.as_object().into_iter().flatten().map(|(key, answer)| {
                json!({"id":key,"question":bank.get(key).and_then(Value::as_str),"answer":answer})
            }).collect::<Vec<_>>();
                items.sort_by_key(|item| {
                    item["id"]
                        .as_str()
                        .and_then(|s| s.parse::<u32>().ok())
                        .unwrap_or(u32::MAX)
                });
                Some(
                    json!({"answers":items,"duration":row.try_get::<Option<i32>>("duration_seconds")?,
                "risk_flags":row.try_get::<Option<String>>("risk_flags")?}),
                )
            }
            None => None,
        };
    let mut documents = db::query!("SELECT id,document_type,file_path,is_valid,validation_notes FROM applicant_documents WHERE applicant_id={id} ORDER BY id")
        .select().await?.into_iter().map(|row| -> laravel::Result<Value> {
            let path: String = row.try_get("file_path")?;
            let available = available_candidate_document(&path);
            let document_id: i32 = row.try_get("id")?;
            Ok(json!({"id":document_id.to_string(),"url":format!("/dashboard/candidate-documents/{document_id}"),"type":row.try_get::<String>("document_type")?,
                "valid":row.try_get::<Option<i16>>("is_valid")?,"notes":row.try_get::<Option<String>>("validation_notes")?,"available":available}))
        }).collect::<laravel::Result<Vec<_>>>()?;
    for (kind, field) in [
        ("ktp_ic", "file_ktp"),
        ("skb", "file_skb"),
        ("sim", "file_sim"),
        ("kta", "file_kta"),
    ] {
        let existing = documents.iter().position(|doc| doc["type"] == kind);
        if documents
            .iter()
            .any(|doc| doc["type"] == kind && doc["available"] == true)
        {
            continue;
        }
        if let Some(path) = account_document_for_candidate(id, field).await? {
            let available = available_candidate_document(&path);
            let account = json!({"id":kind,"type":kind,"url":format!("/dashboard/candidate-interviews/{id}/account-documents/{kind}"),
                "valid":null,"notes":null,"available":available});
            if let Some(index) = existing {
                if available {
                    documents[index] = account;
                }
            } else {
                documents.push(account);
            }
        }
    }
    if !read_only {
        db::query!("UPDATE system_ai_request_queue SET status='failed',active_dedupe_key=NULL,completed_at=CURRENT_TIMESTAMP,error_message='Persiapan melewati batas waktu. Silakan coba lagi.' WHERE job_type='candidate_interview_prepare' AND requester_id={hr} AND ((status='running' AND lease_expires_at < CURRENT_TIMESTAMP) OR (status='queued' AND queued_at < CURRENT_TIMESTAMP - INTERVAL '10 minutes'))")
        .statement().await?;
    }
    let pack_row = db::query!(
        "SELECT question_pack_json FROM applicant_interview_question_packs WHERE applicant_id={id} AND hr_id={hr}"
    )
    .select_one()
    .await?;
    let pack: Option<Value> = pack_row
        .and_then(|r| r.try_get::<String>("question_pack_json").ok())
        .and_then(|s| serde_json::from_str(&s).ok());
    let responses = db::query!(
        "SELECT question_key,score FROM applicant_interview_question_responses WHERE applicant_id={id} AND hr_id={hr}"
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<(String, i16)> { Ok((r.try_get("question_key")?, r.try_get("score")?)) })
    .collect::<laravel::Result<std::collections::HashMap<_, _>>>()?;
    let criteria = db::query!("SELECT c.id,c.code,c.label,c.weight,s.score FROM interview_criteria c LEFT JOIN applicant_interview_scores s ON s.criteria_id=c.id AND s.applicant_id={id} AND s.hr_id={hr} WHERE c.recruitment_type IN ('all',{track}) AND c.is_active=1 ORDER BY c.id")
        .select().await?.into_iter().map(|r| -> laravel::Result<Criterion> {
            Ok(Criterion{id:r.try_get("id")?,code:r.try_get("code")?,label:r.try_get("label")?,weight:r.try_get("weight")?,score:r.try_get("score")?})
        }).collect::<laravel::Result<Vec<_>>>()?;
    if !read_only || !decision_only {
        let should_prepare_summary = db::query!("SELECT a.id FROM medical_applicants a JOIN ai_test_results r ON r.applicant_id=a.id WHERE a.id={id} AND ({read_only} OR a.status IN ('ai_completed','interview')) AND (r.personality_summary IS NULL OR btrim(r.personality_summary)='') AND EXISTS (SELECT 1 FROM system_ai_prompt_templates t WHERE t.is_active=1 AND t.feature_key=CASE WHEN a.recruitment_type='assistant_manager' THEN 'candidate_summary_assistant_manager' ELSE 'candidate_summary_medical_candidate' END) AND EXISTS (SELECT 1 FROM system_ai_settings s WHERE s.is_enabled=1 AND ((s.provider='gemini' AND COALESCE(s.gemini_api_key,'')<>'') OR (s.provider='openai_compatible' AND COALESCE(s.custom_api_key,'')<>''))) AND COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='all_external_apis'),1)=1 AND COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='ai_providers'),1)=1 AND NOT EXISTS (SELECT 1 FROM system_ai_request_logs l WHERE l.success_flag=1 AND l.feature_key=(CASE WHEN a.recruitment_type='assistant_manager' THEN 'candidate_summary_assistant_manager' ELSE 'candidate_summary_medical_candidate' END || '_applicant_' || a.id::text)) AND NOT EXISTS (SELECT 1 FROM system_ai_request_queue q WHERE q.job_type='candidate_interview_prepare' AND q.requester_id={hr} AND q.references_json::jsonb->>'applicant_id'={id}::text AND (q.status IN ('queued','running') OR (q.status='failed' AND q.queued_at > CURRENT_TIMESTAMP - INTERVAL '5 minutes' AND q.references_json::jsonb->>'summary_only'='true' AND COALESCE(q.references_json::jsonb->>'audit_only','false')='false'))) LIMIT 1")
        .select_one().await?;
        if should_prepare_summary.is_some() {
            let _ = prepare_questions(&user, id, false, true, false, read_only).await?;
        } else if !read_only {
            let should_prepare_pack = db::query!("SELECT a.id FROM medical_applicants a WHERE a.id={id} AND a.status IN ('ai_completed','interview') AND NOT EXISTS (SELECT 1 FROM applicant_interview_results r WHERE r.applicant_id=a.id AND r.is_locked=1) AND NOT EXISTS (SELECT 1 FROM applicant_interview_question_packs p WHERE p.applicant_id=a.id AND p.hr_id={hr}) AND EXISTS (SELECT 1 FROM system_ai_prompt_templates t WHERE t.feature_key='interview_question_pack' AND t.is_active=1) AND EXISTS (SELECT 1 FROM system_ai_settings s WHERE s.is_enabled=1 AND ((s.provider='gemini' AND COALESCE(s.gemini_api_key,'')<>'') OR (s.provider='openai_compatible' AND COALESCE(s.custom_api_key,'')<>''))) AND COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='all_external_apis'),1)=1 AND COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='ai_providers'),1)=1 AND NOT EXISTS (SELECT 1 FROM system_ai_request_queue q WHERE q.job_type='candidate_interview_prepare' AND q.requester_id={hr} AND q.references_json::jsonb->>'applicant_id'={id}::text AND (q.status IN ('queued','running') OR COALESCE(q.references_json::jsonb->>'summary_only','false')='false')) LIMIT 1")
            .select_one().await?;
            if should_prepare_pack.is_some() {
                let _ = prepare_questions(&user, id, false, false, false, false).await?;
            }
        }
        let should_prepare_audit = db::query!("SELECT a.id FROM medical_applicants a JOIN ai_test_results r ON r.applicant_id=a.id WHERE a.id={id} AND ({read_only} OR a.status IN ('ai_completed','interview')) AND coalesce(nullif(r.risk_flags,'')::jsonb->'ai_audit','null'::jsonb)='null'::jsonb AND NOT EXISTS (SELECT 1 FROM system_ai_request_logs l WHERE l.success_flag=1 AND l.feature_key='assessment_audit_' || a.recruitment_type || '_applicant_' || a.id::text) AND EXISTS (SELECT 1 FROM system_ai_settings s WHERE s.is_enabled=1 AND ((s.provider='gemini' AND COALESCE(s.gemini_api_key,'')<>'') OR (s.provider='openai_compatible' AND COALESCE(s.custom_api_key,'')<>''))) AND COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='all_external_apis'),1)=1 AND COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='ai_providers'),1)=1 AND NOT EXISTS (SELECT 1 FROM system_ai_request_queue q WHERE q.job_type='candidate_interview_prepare' AND q.references_json::jsonb->>'applicant_id'={id}::text AND (q.status IN ('queued','running') OR (q.status='failed' AND q.queued_at > CURRENT_TIMESTAMP - INTERVAL '5 minutes' AND q.references_json::jsonb->>'audit_only'='true'))) LIMIT 1")
        .select_one().await?;
        if should_prepare_audit.is_some() {
            let _ = prepare_questions(&user, id, false, true, true, read_only).await?;
        }
    }
    let queue = db::query!("SELECT status,error_message FROM system_ai_request_queue WHERE job_type='candidate_interview_prepare' AND requester_id={hr} AND references_json::jsonb->>'applicant_id'={id}::text ORDER BY id DESC LIMIT 1")
        .select_one().await?;
    let queue = match queue {
        Some(r) => {
            Some(json!({"status":r.try_get::<String>("status")?,"error":r.try_get::<Option<String>>("error_message")?}))
        }
        None => None,
    };
    let summary =
        db::query!("SELECT count(DISTINCT hr_id) AS total FROM applicant_interview_scores WHERE applicant_id={id}")
            .select_one()
            .await?
            .unwrap()
            .try_get::<i64>("total")?;
    let can_manage_sessions = can_manage_sessions(&user).await?;
    let can_interview = can_interview(&user).await?;
    let reviewers = if decision_only || can_manage(&user) || can_manage_sessions {
        db::query!("SELECT s.hr_id,u.full_name,count(*) AS criteria_count,round(100.0*sum(s.score*c.weight)/(5*nullif(sum(c.weight),0)),1)::text AS score,max(nullif(trim(s.notes),'')) AS notes FROM applicant_interview_scores s JOIN interview_criteria c ON c.id=s.criteria_id JOIN user_rh u ON u.id=s.hr_id WHERE s.applicant_id={id} GROUP BY s.hr_id,u.full_name ORDER BY u.full_name")
            .select().await?.into_iter().map(|row| -> laravel::Result<Value> {
                Ok(json!({"id":row.try_get::<i32>("hr_id")?,"name":row.try_get::<String>("full_name")?,
                    "score":row.try_get::<Option<String>>("score")?,"criteria_count":row.try_get::<i64>("criteria_count")?,
                    "notes":if decision_only { row.try_get::<Option<String>>("notes")? } else { None }}))
            }).collect::<laravel::Result<Vec<_>>>()?
    } else {
        Vec::new()
    };
    let locked = db::query!("SELECT is_locked FROM applicant_interview_results WHERE applicant_id={id}")
        .select_one()
        .await?
        .and_then(|r| r.try_get::<Option<i16>>("is_locked").ok().flatten())
        == Some(1);
    let result = db::query!("SELECT average_score::text AS average_score,final_grade,final_notes FROM applicant_interview_results WHERE applicant_id={id}")
        .select_one().await?;
    let result = match result {
        Some(r) => Some(
            json!({"average":r.try_get::<String>("average_score")?,"grade":r.try_get::<String>("final_grade")?,"notes":r.try_get::<Option<String>>("final_notes")?}),
        ),
        None => None,
    };
    let decision_summary = decision_summary(id, decision_only).await?;
    if decision_only {
        if let (Some(assessment), Some(summary)) = (&mut assessment, &decision_summary) {
            assessment["total"] = json!(summary.test);
            assessment["decision"] = json!(summary.test_recommendation);
        }
    }
    let decision = db::query!("SELECT final_result,system_result,overridden,override_reason,linked_user_id,recommended_position,recommended_batch,recommended_role,recommended_division,decided_by,to_char(decided_at AT TIME ZONE 'Asia/Jakarta','DD Mon YYYY HH24:MI') AS decided_at FROM applicant_final_decisions WHERE applicant_id={id}")
        .select_one().await?;
    let decision = match decision {
        Some(r) => Some(
            json!({"result":r.try_get::<String>("final_result")?,"reason":r.try_get::<Option<String>>("override_reason")?,
            "linked":r.try_get::<Option<i32>>("linked_user_id")?.is_some(),"position":r.try_get::<Option<String>>("recommended_position")?,
            "batch":r.try_get::<Option<i32>>("recommended_batch")?,"system_result":r.try_get::<String>("system_result")?,
            "overridden":r.try_get::<Option<i16>>("overridden")?.unwrap_or_default() == 1,
            "role":r.try_get::<Option<String>>("recommended_role")?,"division":r.try_get::<Option<String>>("recommended_division")?,
            "decided_by":r.try_get::<String>("decided_by")?,"decided_at":r.try_get::<Option<String>>("decided_at")?}),
        ),
        None => None,
    };
    let notes = db::query!("SELECT notes FROM applicant_interview_scores WHERE applicant_id={id} AND hr_id={hr} AND notes IS NOT NULL ORDER BY id LIMIT 1")
        .select_one().await?.and_then(|r| r.try_get::<Option<String>>("notes").ok().flatten());
    Ok(inertia::render(
        if decision_only {
            "CandidateInterview"
        } else if read_only {
            "CandidateDetail"
        } else {
            "CandidateInterview"
        },
        props! {candidate,assessment,detail,documents,pack,responses,criteria,queue,summary,reviewers,locked,notes,result,decision_summary,decision,source_snapshot,source_interviews,decision_only,can_interview,can_prepare_detail => read_only && !decision_only,can_finish => decision_only || can_manage(&user),can_manage_sessions},
    ))
}

pub async fn document(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
) -> laravel::Result<FileResponse> {
    authorize_decision(&user)?;
    let Some(row) = db::query!("SELECT applicant_id,file_path FROM applicant_documents WHERE id={id}")
        .select_one()
        .await?
    else {
        laravel::abort!(404);
    };
    authorize_candidate(&user, row.try_get("applicant_id")?).await?;
    let path: String = row.try_get("file_path")?;
    if !available_candidate_document(&path) {
        laravel::abort!(404);
    }
    storage::response(&path)
}

pub async fn account_document(
    Authenticated(user): Authenticated<UserRh>,
    Params((id, kind)): Params<(i32, String)>,
) -> laravel::Result<FileResponse> {
    authorize_candidate(&user, id).await?;
    let field = match kind.as_str() {
        "ktp_ic" => "file_ktp",
        "skb" => "file_skb",
        "sim" => "file_sim",
        "kta" => "file_kta",
        _ => {
            laravel::abort!(404);
        }
    };
    let Some(path) = account_document_for_candidate(id, field).await? else {
        laravel::abort!(404);
    };
    if !available_candidate_document(&path) {
        laravel::abort!(404);
    }
    storage::response(&path)
}

pub async fn prepare(Authenticated(user): Authenticated<UserRh>, Params(id): Params<i32>) -> laravel::Result<Redirect> {
    prepare_questions(&user, id, false, false, false, false).await
}

pub async fn regenerate(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
) -> laravel::Result<Redirect> {
    prepare_questions(&user, id, true, false, false, false).await
}

pub async fn prepare_summary(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
) -> laravel::Result<Redirect> {
    prepare_questions(&user, id, false, true, false, false).await
}

pub async fn regenerate_summary(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
) -> laravel::Result<Redirect> {
    prepare_questions(&user, id, true, true, false, true).await
}

pub async fn prepare_audit(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
) -> laravel::Result<Redirect> {
    prepare_questions(&user, id, true, true, true, false).await
}

#[laravel::query]
pub struct LegacyCandidateDetailQuery {
    id: Option<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyCandidateDetailInput {
    regenerate_ai_summary: Option<String>,
    regenerate_ai_audit: Option<String>,
}

pub async fn legacy_detail_action(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<LegacyCandidateDetailQuery>,
    Valid(form): Valid<LegacyCandidateDetailInput>,
) -> laravel::Result<Redirect> {
    let Some(id) = query.id.filter(|id| *id > 0) else {
        laravel::abort!(400);
    };
    match (form.regenerate_ai_summary.is_some(), form.regenerate_ai_audit.is_some()) {
        (true, false) => prepare_questions(&user, id, true, true, false, true).await,
        (false, true) => prepare_questions(&user, id, true, true, true, true).await,
        _ => {
            laravel::abort!(400);
        }
    }
}

pub async fn regenerate_detail_audit(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
) -> laravel::Result<Redirect> {
    prepare_questions(&user, id, true, true, true, true).await
}

async fn prepare_questions(
    user: &UserRh,
    id: i32,
    regenerate: bool,
    summary_only: bool,
    audit_only: bool,
    detail: bool,
) -> laravel::Result<Redirect> {
    authorize_candidate(user, id).await?;
    let hr = user.id as i32;
    let force_summary = regenerate && summary_only && !audit_only;
    let destination = if force_summary || detail {
        format!("/dashboard/candidate-details/{id}")
    } else {
        format!("/dashboard/candidate-interviews/{id}")
    };
    let detail_action = force_summary || detail;
    let row = db::query!("SELECT id FROM medical_applicants WHERE id={id} AND ({detail_action} OR (status IN ('ai_completed','interview') AND NOT EXISTS (SELECT 1 FROM applicant_interview_results WHERE applicant_id={id} AND is_locked=1)))")
        .select_one().await?;
    if row.is_none() {
        invalid!(id => "Kandidat belum berada pada tahap interview.");
    }
    if audit_only {
        let available = db::query!("SELECT id FROM ai_test_results WHERE applicant_id={id} LIMIT 1")
            .select_one()
            .await?;
        if available.is_none() {
            invalid!(id => "Hasil assessment belum tersedia.");
        }
    } else if summary_only {
        let available = db::query!("SELECT a.id FROM medical_applicants a JOIN ai_test_results r ON r.applicant_id=a.id WHERE a.id={id} AND ({force_summary} OR r.personality_summary IS NULL OR btrim(r.personality_summary)='') AND EXISTS (SELECT 1 FROM system_ai_prompt_templates t WHERE t.is_active=1 AND t.feature_key=CASE WHEN a.recruitment_type='assistant_manager' THEN 'candidate_summary_assistant_manager' ELSE 'candidate_summary_medical_candidate' END) LIMIT 1").select_one().await?;
        if available.is_none() {
            return Ok(Redirect::to(&destination).with("status", "Ringkasan sudah tersedia atau template belum aktif."));
        }
    }
    let exists = db::query!("SELECT id FROM applicant_interview_question_packs WHERE applicant_id={id} AND hr_id={hr}")
        .select_one()
        .await?;
    if exists.is_some() && !regenerate && !summary_only && !audit_only {
        return Ok(Redirect::to(&destination));
    }
    let pending = db::query!("SELECT id FROM system_ai_request_queue WHERE job_type='candidate_interview_prepare' AND requester_id={hr} AND references_json::jsonb->>'applicant_id'={id}::text AND status IN ('queued','running') LIMIT 1")
        .select_one().await?;
    if pending.is_some() {
        return Ok(Redirect::to(&destination));
    }
    let limits = db::query!(
        "SELECT is_enabled,ai_max_queue_size,daily_request_limit FROM system_ai_settings ORDER BY id LIMIT 1"
    )
    .select_one()
    .await?;
    let Some(limits) = limits else {
        return Ok(Redirect::to(&destination).with("status", "Konfigurasi AI belum tersedia."));
    };
    if limits.try_get::<i16>("is_enabled")? != 1 {
        return Ok(Redirect::to(&destination).with("status", "Layanan AI dinonaktifkan."));
    }
    let capacity = limits.try_get::<i32>("ai_max_queue_size")?;
    let daily = limits.try_get::<i32>("daily_request_limit")?;
    let counts = db::query!("SELECT count(*) FILTER (WHERE status IN ('queued','running')) AS active, count(*) FILTER (WHERE requester_id={hr} AND queued_at >= ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date)::timestamp) AS today FROM system_ai_request_queue WHERE job_type='candidate_interview_prepare'")
        .select_one().await?.unwrap();
    if (capacity > 0 && counts.try_get::<i64>("active")? >= i64::from(capacity))
        || (daily > 0 && counts.try_get::<i64>("today")? >= i64::from(daily))
    {
        return Ok(Redirect::to(&destination).with("status", "Batas antrean atau penggunaan AI hari ini tercapai."));
    }
    let refs =
        json!({"applicant_id":id,"interviewer_id":hr,"regenerate":regenerate,"summary_only":summary_only,"audit_only":audit_only,"detail":detail}).to_string();
    let hash = Sha256::digest(format!("candidate_interview:{id}:{hr}").as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let request = db::query!("INSERT INTO system_ai_request_queue (job_type,requester_id,feature_label,references_json,dedupe_key,active_dedupe_key) VALUES ('candidate_interview_prepare',{hr},'Persiapan interview',{refs},{hash},{hash}) ON CONFLICT (active_dedupe_key) DO NOTHING RETURNING id")
        .select_one().await?;
    if let Some(r) = request {
        let request_id: i64 = r.try_get("id")?;
        if (PrepareInterview {
            request_id,
            applicant_id: id,
            interviewer_id: hr,
        })
        .dispatch()
        .on_queue("interviews")
        .await
        .is_err()
        {
            db::query!("UPDATE system_ai_request_queue SET status='failed',active_dedupe_key=NULL,completed_at=CURRENT_TIMESTAMP,error_message='Antrean tidak tersedia.' WHERE id={request_id}").statement().await?;
            invalid!(id => "Antrean interview tidak tersedia.");
        }
    }
    Ok(Redirect::to(&destination))
}

#[laravel::input]
#[validate(authenticated)]
pub struct Scores {
    #[validate(min_items(20), max_items(20))]
    question_scores: Vec<i16>,
    #[validate(max_length(1000))]
    notes: Option<String>,
}

pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    Valid(form): Valid<Scores>,
) -> laravel::Result<Redirect> {
    save_scores(&user, id, form).await
}

#[laravel::query]
pub struct LegacyInterviewQuery {
    id: Option<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyInterviewInput {
    applicant_id: Option<i32>,
    regenerate_questions: Option<String>,
    question_score: Option<std::collections::HashMap<String, Option<String>>>,
    #[validate(max_length(1000))]
    notes: Option<String>,
}

pub async fn legacy_interview_action(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<LegacyInterviewQuery>,
    Valid(form): Valid<LegacyInterviewInput>,
) -> laravel::Result<Redirect> {
    let Some(id) = query.id.or(form.applicant_id).filter(|id| *id > 0) else {
        laravel::abort!(400);
    };
    if form.applicant_id.is_some_and(|body_id| body_id != id) {
        laravel::abort!(400);
    }
    if form.regenerate_questions.is_some() {
        return prepare_questions(&user, id, true, false, false, false).await;
    }
    let submitted = form.question_score.unwrap_or_default();
    let mut scores = vec![0; 20];
    for (key, value) in submitted {
        let (prefix, index) = match key.split_once('_') {
            Some(parts) => parts,
            None => {
                invalid!(question_score => "Kode pertanyaan tidak valid.");
            }
        };
        let Some(index) = index.parse::<usize>().ok().filter(|index| (1..=10).contains(index)) else {
            invalid!(question_score => "Kode pertanyaan tidak valid.");
        };
        let offset = match prefix {
            "medical" => 0,
            "personal" => 10,
            _ => {
                invalid!(question_score => "Kode pertanyaan tidak valid.");
            }
        };
        let value = value.unwrap_or_default();
        if !value.trim().is_empty() {
            let Some(score) = value.parse::<i16>().ok().filter(|score| (1..=5).contains(score)) else {
                invalid!(question_score => "Nilai pertanyaan harus 1 sampai 5.");
            };
            scores[offset + index - 1] = score;
        }
    }
    save_scores(
        &user,
        id,
        Scores {
            question_scores: scores,
            notes: form.notes,
        },
    )
    .await
}

async fn save_scores(user: &UserRh, id: i32, form: Scores) -> laravel::Result<Redirect> {
    authorize_candidate(user, id).await?;
    if form.question_scores.len() != 20
        || form.question_scores.iter().any(|s| !(0..=5).contains(s))
        || form.question_scores.iter().all(|s| *s == 0)
    {
        invalid!(question_scores => "Isi minimal satu nilai pertanyaan dari 1 sampai 5.");
    }
    let hr = user.id as i32;
    let saved = db::transaction(async |tx| {
        let row = db::query!(tx,"SELECT recruitment_type FROM medical_applicants WHERE id={id} AND status IN ('ai_completed','interview') FOR UPDATE").select_one().await?;
        let Some(row) = row else { return Ok(false); };
        let track: String = row.try_get("recruitment_type")?;
        let locked = db::query!(tx,"SELECT id FROM applicant_interview_results WHERE applicant_id={id} AND is_locked=1").select_one().await?;
        if locked.is_some() { return Ok(false); }
        let regenerating = db::query!(tx,"SELECT id FROM system_ai_request_queue WHERE job_type='candidate_interview_prepare' AND requester_id={hr} AND references_json::jsonb->>'applicant_id'={id}::text AND references_json::jsonb->>'regenerate'='true' AND status IN ('queued','running') LIMIT 1").select_one().await?;
        if regenerating.is_some() { return Ok(false); }
        let pack = db::query!(tx,"SELECT question_pack_json FROM applicant_interview_question_packs WHERE applicant_id={id} AND hr_id={hr}").select_one().await?;
        let Some(pack) = pack else { return Ok(false); };
        let Ok(pack) = serde_json::from_str::<QuestionPack>(&pack.try_get::<String>("question_pack_json")?) else { return Ok(false); };
        if pack.medical_questions.len()!=10 || pack.personal_questions.len()!=10 { return Ok(false); }
        let criteria = db::query!(tx,"SELECT id,code FROM interview_criteria WHERE recruitment_type IN ('all',{track}) AND is_active=1").select().await?;
        let ids = criteria.iter().map(|r| -> laravel::Result<_> { Ok((r.try_get::<String>("code")?,r.try_get::<i32>("id")?)) })
            .collect::<laravel::Result<std::collections::HashMap<_,_>>>()?;
        let mut grouped = std::collections::HashMap::<i32, (i32, i32)>::new();
        for (q, score) in pack.medical_questions.iter().chain(pack.personal_questions.iter()).zip(&form.question_scores) {
            if *score > 0 {
                if let Some(id) = ids.get(&q.criterion_code) {
                    let entry = grouped.entry(*id).or_default();
                    entry.0 += i32::from(*score);
                    entry.1 += 1;
                }
            }
        }
        if grouped.is_empty() { return Ok(false); }
        db::query!(tx,"DELETE FROM applicant_interview_question_responses WHERE applicant_id={id} AND hr_id={hr}").statement().await?;
        db::query!(tx,"DELETE FROM applicant_interview_scores WHERE applicant_id={id} AND hr_id={hr}").statement().await?;
        for (index, q) in pack.medical_questions.iter().chain(pack.personal_questions.iter()).enumerate() {
            let key = format!("{}_{}",if index<10 {"medical"} else {"personal"},index%10+1);
            let score = form.question_scores[index];
            if score == 0 { continue; }
            db::query!(tx,"INSERT INTO applicant_interview_question_responses (applicant_id,hr_id,question_key,question_category,criterion_code,question_text,good_answer_guide,bad_answer_guide,score) VALUES ({id},{hr},{key},{q.category},{q.criterion_code},{q.text},{q.good_answer},{q.bad_answer},{score}) ON CONFLICT (applicant_id,hr_id,question_key) DO UPDATE SET score=EXCLUDED.score,updated_at=CURRENT_TIMESTAMP").statement().await?;
        }
        for (criterion,(sum,count)) in grouped {
            let score = (f64::from(sum) / f64::from(count)).round() as i16;
            db::query!(tx,"INSERT INTO applicant_interview_scores (applicant_id,hr_id,criteria_id,score,notes) VALUES ({id},{hr},{criterion},{score},{form.notes}) ON CONFLICT (applicant_id,hr_id,criteria_id) DO UPDATE SET score=EXCLUDED.score,notes=EXCLUDED.notes").statement().await?;
        }
        if let Some(calc) = interview_calculation(tx, id).await? {
            let count = calc.reviewers;
            let average = calc.score.to_string();
            let confidence = calc.confidence.to_string();
            let grade = calc.grade;
            let flags = calc.flags;
            db::query!(tx,"INSERT INTO applicant_interview_results (applicant_id,total_hr,average_score,ml_confidence,final_grade,ml_flags,is_locked) VALUES ({id},{count}::integer,{average}::numeric,{confidence}::numeric,{grade},{flags},0) ON CONFLICT (applicant_id) DO UPDATE SET total_hr=EXCLUDED.total_hr,average_score=EXCLUDED.average_score,ml_confidence=EXCLUDED.ml_confidence,final_grade=EXCLUDED.final_grade,ml_flags=EXCLUDED.ml_flags,is_locked=0,locked_at=NULL,calculated_at=CURRENT_TIMESTAMP").statement().await?;
        }
        db::query!(tx,"UPDATE medical_applicants SET status='interview' WHERE id={id} AND status='ai_completed'").statement().await?;
        Ok(true)
    }).await?;
    if !saved {
        invalid!(question_scores => "Interview tidak dapat disimpan. Periksa tahap kandidat dan kriteria.");
    }
    Ok(Redirect::to(format!("/dashboard/candidate-interviews/{id}")).with("status", "Nilai interview disimpan."))
}

#[laravel::input]
#[validate(authenticated)]
pub struct Finish {
    #[validate(max_length(2000))]
    notes: Option<String>,
}

pub async fn finish(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    Valid(form): Valid<Finish>,
) -> laravel::Result<Redirect> {
    if !can_manage(&user) {
        laravel::abort!(403);
    }
    finish_interview(id, form.notes).await
}

pub(crate) async fn finish_interview(id: i32, notes: Option<String>) -> laravel::Result<Redirect> {
    finish_interview_in_stage(id, notes, false).await
}

async fn finish_interview_in_stage(id: i32, notes: Option<String>, for_decision: bool) -> laravel::Result<Redirect> {
    let finished = db::transaction(async |tx| {
        let row = db::query!(tx,"SELECT id,status FROM medical_applicants WHERE id={id} FOR UPDATE").select_one().await?;
        let Some(row) = row else { return Ok(false); };
        if for_decision && db::query!(tx,"SELECT id FROM applicant_interview_results WHERE applicant_id={id} AND is_locked=1").select_one().await?.is_some() {
            return Ok(true);
        }
        let status: String = row.try_get("status")?;
        if status != "interview" && !(for_decision && status == "final_review") { return Ok(false); }
        let pending = db::query!(tx,"SELECT id FROM system_ai_request_queue WHERE job_type='candidate_interview_prepare' AND references_json::jsonb->>'applicant_id'={id}::text AND status IN ('queued','running') LIMIT 1").select_one().await?;
        if pending.is_some() { return Ok(false); }
        let row = db::query!(tx,"SELECT count(DISTINCT hr_id) AS reviewers FROM applicant_interview_scores WHERE applicant_id={id}").select_one().await?.unwrap();
        let reviewers: i64 = row.try_get("reviewers")?;
        if reviewers < 2 { return Ok(false); }
        let Some(calc) = interview_calculation(tx, id).await? else { return Ok(false); };
        if calc.reviewers < 2 { return Ok(false); }
        let average = calc.score.to_string();
        let confidence = calc.confidence.to_string();
        let grade = calc.grade;
        let flags = calc.flags;
        db::query!(tx,"INSERT INTO applicant_interview_results (applicant_id,total_hr,average_score,ml_confidence,final_grade,ml_flags,final_notes,is_locked,locked_at) VALUES ({id},{reviewers}::integer,{average}::numeric,{confidence}::numeric,{grade},{flags},{notes},1,CURRENT_TIMESTAMP) ON CONFLICT (applicant_id) DO UPDATE SET total_hr=EXCLUDED.total_hr,average_score=EXCLUDED.average_score,ml_confidence=EXCLUDED.ml_confidence,final_grade=EXCLUDED.final_grade,ml_flags=EXCLUDED.ml_flags,final_notes=EXCLUDED.final_notes,is_locked=1,locked_at=CURRENT_TIMESTAMP,calculated_at=CURRENT_TIMESTAMP").statement().await?;
        db::query!(tx,"UPDATE medical_applicants SET status='final_review' WHERE id={id}").statement().await?;
        Ok(true)
    }).await?;
    if !finished {
        invalid!(notes => "Diperlukan nilai lengkap dari minimal dua interviewer dan kandidat harus masih dalam interview.");
    }
    let destination = if for_decision {
        "candidate-decisions"
    } else {
        "candidate-interviews"
    };
    Ok(Redirect::to(format!("/dashboard/{destination}/{id}"))
        .with("status", "Interview selesai dan terkunci untuk review akhir."))
}

#[laravel::input]
#[validate(authenticated)]
pub struct FinalDecision {
    #[validate(required, one_of("lolos", "tidak_lolos"))]
    result: String,
    #[validate(one_of("trainee", "paramedic", "co_asst", "general_practitioner", "specialist"))]
    position: Option<String>,
    #[validate(one_of(
        "Medis",
        "Executive",
        "Secretary",
        "Human Capital",
        "Disciplinary Committee",
        "Human Resource",
        "General Affair",
        "Medical Affair",
        "Forensic"
    ))]
    division: Option<String>,
    #[validate(one_of("Probation Manager", "Assisten Manager"))]
    role: Option<String>,
    #[validate(min_value(1), max_value(26))]
    batch: Option<i32>,
    #[validate(regex(r"\A[0-9]{4}\z"))]
    pin: Option<Password>,
    #[validate(max_length(1000))]
    reason: Option<String>,
}

pub(crate) fn medical_display_name(base: &str, position: &str) -> String {
    match position {
        "paramedic" => format!("{base}, A. Md Kep"),
        "co_asst" => format!("{base}, S. Ked"),
        "general_practitioner" | "specialist" => format!("dr. {base}"),
        _ => base.to_owned(),
    }
}

pub(crate) async fn copy_candidate_documents(
    tx: &mut db::AnyTransaction<'_>,
    applicant: i32,
    user: i32,
    copied: &mut Vec<String>,
) -> laravel::Result<()> {
    let documents = db::query!(
        tx,
        "SELECT document_type,file_path FROM applicant_documents WHERE applicant_id={applicant} ORDER BY id"
    )
    .select()
    .await?;
    let disk = storage::disk("local")?;
    let root = std::path::Path::new("storage/app/private");
    let mut paths: [Option<String>; 3] = [None, None, None];
    for document in documents {
        let kind: String = document.try_get("document_type")?;
        let index = match kind.as_str() {
            "ktp_ic" => 0,
            "skb" => 1,
            "sim" => 2,
            _ => continue,
        };
        let path: String = document.try_get("file_path")?;
        if !private_document_path(&path) {
            continue;
        }
        let (Ok(root_path), Ok(source)) = (root.canonicalize(), root.join(&path).canonicalize()) else {
            continue;
        };
        if !source.starts_with(&root_path) || !source.is_file() {
            continue;
        }
        let extension = source
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("jpg")
            .to_ascii_lowercase();
        if !matches!(extension.as_str(), "jpg" | "jpeg" | "png" | "webp" | "pdf") {
            continue;
        }
        let bytes = tokio::fs::read(source)
            .await
            .map_err(|_| laravel::Error::msg("Dokumen kandidat tidak dapat dibaca."))?;
        let token = db::query!(tx, "SELECT replace(gen_random_uuid()::text,'-','') AS token")
            .select_one()
            .await?
            .expect("document token")
            .try_get::<String>("token")?;
        let label = ["file_ktp", "file_skb", "file_sim"][index];
        let destination = format!("user-documents/{user}/{label}-{token}.{extension}");
        disk.put(&destination, bytes.as_slice()).await?;
        copied.push(destination.clone());
        paths[index] = Some(destination);
    }
    let [ktp, skb, sim] = paths;
    db::query!(
        tx,
        "UPDATE user_rh SET file_ktp={ktp},file_skb={skb},file_sim={sim} WHERE id={user}"
    )
    .statement()
    .await?;
    Ok(())
}

pub async fn decision(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    Valid(form): Valid<FinalDecision>,
) -> laravel::Result<Redirect> {
    if !can_manage(&user) {
        laravel::abort!(403);
    }
    save_final_decision(user, id, form).await
}

pub async fn store_decision(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    Valid(form): Valid<FinalDecision>,
) -> laravel::Result<Redirect> {
    authorize_decision(&user)?;
    save_final_decision(user, id, form).await
}

pub async fn lock_for_decision(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
) -> laravel::Result<Redirect> {
    authorize_decision(&user)?;
    finish_interview_in_stage(id, None, true).await
}

async fn save_final_decision(user: UserRh, id: i32, form: FinalDecision) -> laravel::Result<Redirect> {
    let Some(summary) = decision_summary(id, false).await? else {
        invalid!(result => "Hasil tes dan interview terkunci belum tersedia.");
    };
    let overridden = form.result != summary.recommendation;
    let reason = form.reason.as_deref().unwrap_or("").trim();
    if overridden && reason.len() < 3 {
        invalid!(reason => "Alasan wajib diisi jika keputusan berbeda dari rekomendasi.");
    }
    let Some(candidate) = db::query!("SELECT recruitment_type FROM medical_applicants WHERE id={id}")
        .select_one()
        .await?
    else {
        laravel::abort!(404);
    };
    let track: String = candidate.try_get("recruitment_type")?;
    let medical = track == "medical_candidate";
    if !medical {
        authorize_candidate(&user, id).await?;
    }
    if form.result == "lolos"
        && ((medical && (form.pin.is_none() || form.position.is_none() || form.batch.is_none()))
            || (!medical && (form.division.is_none() || form.role.is_none())))
    {
        invalid!(result => "Lengkapi posisi dan batch medis, atau role dan divisi asisten, beserta PIN.");
    }
    let pin_hash = match form.pin.as_ref() {
        Some(pin) if form.result == "lolos" => Some(hash::make(pin.as_str()).await?),
        _ => None,
    };
    let mut copied = Vec::new();
    let outcome = db::transaction(async |tx| {
        let row = db::query!(tx,"SELECT ic_name,citizen_id,ic_phone,jenis_kelamin FROM medical_applicants WHERE id={id} AND status='final_review' FOR UPDATE")
            .select_one().await?;
        let Some(row) = row else { return Ok(false); };
        let existing = db::query!(tx,"SELECT id FROM applicant_final_decisions WHERE applicant_id={id}")
            .select_one().await?;
        if existing.is_some() { return Ok(false); }
        let raw_name: String = row.try_get("ic_name")?;
        let base = crate::actions::medical_codes::base_name(&raw_name);
        let name = if medical { medical_display_name(&base, form.position.as_deref().unwrap_or("")) } else { raw_name.trim().to_owned() };
        let citizen: Option<String> = row.try_get("citizen_id")?;
        let phone: Option<String> = row.try_get("ic_phone")?;
        let gender: Option<String> = row.try_get("jenis_kelamin")?;
        let mut linked: Option<i32> = None;
        let role = if medical { "Staff" } else { form.role.as_deref().unwrap_or("Probation Manager") };
        let division = if medical { Some("Medis") } else { form.division.as_deref() };
        let position = if medical { form.position.as_deref() } else { None };
        let batch = if medical { form.batch } else { None };
        if form.result == "lolos" {
            db::query!(tx,"SELECT pg_advisory_xact_lock(hashtext(lower({name})))").select_one().await?;
            let unit = user.unit_code.as_deref().unwrap_or("roxwood");
            let matches = db::query!(tx,"SELECT id FROM user_rh WHERE lower(btrim(full_name))=lower(btrim({name})) OR (nullif(btrim({citizen}::text),'') IS NOT NULL AND upper(btrim(citizen_id))=upper(btrim({citizen}))) ORDER BY id FOR UPDATE").select().await?;
            if !medical && matches.len() == 1 {
                let account_id: i32 = matches[0].try_get("id")?;
                // Promote only the verified staff account. Preserve credentials and service history.
                let promoted = db::query!(tx,"UPDATE user_rh SET role={role},division={division} WHERE id={account_id}
                    AND is_active=1 AND is_verified=1 AND lower(btrim(role))='staff' AND unit_code={unit}
                    AND lower(btrim(full_name))=lower(btrim({name})) AND nullif(upper(btrim(citizen_id)),'')=upper(btrim({citizen}::text)) RETURNING id")
                    .select_one().await?;
                if promoted.is_none() { return Ok(false); }
                linked = Some(account_id);
            } else {
                if !matches.is_empty() || pin_hash.is_none() { return Ok(false); }
                let account = db::query!(tx,"INSERT INTO user_rh (full_name,pin,role,division,unit_code,position,batch,citizen_id,no_hp_ic,jenis_kelamin,is_active,is_verified,tanggal_masuk) VALUES ({name},{pin_hash},{role},{division},{unit},{position},{batch},{citizen},{phone},{gender},1,1,(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date) RETURNING id")
                    .select_one().await?.unwrap();
                let account_id: i32 = account.try_get("id")?;
                linked = Some(account_id);
                if let Some(batch) = batch {
                    let code = crate::actions::medical_codes::generate(account_id, &base, batch);
                    db::query!(tx, "UPDATE user_rh SET kode_nomor_induk_rs={code} WHERE id={account_id}").statement().await?;
                }
                copy_candidate_documents(tx, id, account_id, &mut copied).await?;
            }
        }
        let passed = form.result == "lolos";
        let overridden: i16 = if overridden { 1 } else { 0 };
        let override_reason = if overridden == 1 { form.reason.as_deref() } else { None };
        let (role, division, position, batch) = if passed {
            (Some(role), division, position, batch)
        } else { (None, None, None, None) };
        db::query!(tx,"INSERT INTO applicant_final_decisions (applicant_id,system_result,final_result,overridden,override_reason,recommended_role,recommended_division,recommended_position,recommended_batch,linked_user_id,decided_by) VALUES ({id},{summary.recommendation},{form.result},{overridden},{override_reason},{role},{division},{position},{batch},{linked},{user.full_name})")
            .statement().await?;
        let status = if passed { "accepted" } else { "rejected" };
        let stage = if passed { None } else { Some("interview") };
        db::query!(tx,"UPDATE medical_applicants SET status={status},rejection_stage={stage} WHERE id={id}")
            .statement().await?;
        Ok(true)
    }).await;
    if outcome.is_err() {
        if let Ok(disk) = storage::disk("local") {
            for path in &copied {
                let _ = disk.delete(path).await;
            }
        }
    }
    let changed = outcome?;
    if !changed {
        invalid!(result => "Kandidat sudah diproses atau akun dengan nama atau Citizen ID tersebut sudah ada.");
    }
    Ok(Redirect::to(format!("/dashboard/candidate-decisions/{id}")).with("status", "Keputusan akhir disimpan."))
}

#[laravel::query]
pub struct LegacyDecisionId {
    #[validate(required, min_value(1))]
    id: i32,
}

pub async fn legacy_decision_page(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<LegacyDecisionId>,
) -> laravel::Result<Redirect> {
    authorize_decision(&user)?;
    let candidate = db::query!("SELECT id FROM medical_applicants WHERE id={query.id}")
        .select_one()
        .await?;
    if candidate.is_none() {
        laravel::abort!(404);
    }
    Ok(Redirect::to(&format!("/dashboard/candidate-decisions/{}", query.id)))
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyFinalDecision {
    lock_interview: laravel::validation::Sometimes<Option<String>>,
    submit_decision: laravel::validation::Sometimes<Option<String>>,
    #[serde(rename = "override")]
    override_flag: Option<String>,
    override_reason: Option<String>,
    recommended_position: Option<String>,
    recommended_batch: Option<i32>,
    recommended_role: Option<String>,
    recommended_division: Option<String>,
}

pub async fn legacy_decision(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<LegacyDecisionId>,
    Valid(form): Valid<LegacyFinalDecision>,
) -> laravel::Result<Redirect> {
    authorize_decision(&user)?;
    if !form.lock_interview.is_missing() {
        return finish_interview_in_stage(query.id, None, true).await;
    }
    if form.submit_decision.is_missing() {
        laravel::abort!(422);
    }
    let Some(summary) = decision_summary(query.id, false).await? else {
        invalid!(result => "Hasil tes dan interview terkunci belum tersedia.");
    };
    let overridden = form.override_flag.is_some();
    let result = if overridden {
        if summary.recommendation == "lolos" {
            "tidak_lolos"
        } else {
            "lolos"
        }
    } else {
        summary.recommendation.as_str()
    };
    let reason = if overridden { form.override_reason } else { None };
    if overridden && reason.as_deref().unwrap_or_default().trim().len() < 3 {
        invalid!(reason => "Alasan override wajib diisi.");
    }
    if reason.as_ref().is_some_and(|value| value.chars().count() > 1000) {
        invalid!(reason => "Alasan maksimal 1000 karakter.");
    }
    let position = form.recommended_position;
    if result == "lolos"
        && position.as_ref().is_some_and(|position| {
            !matches!(
                position.as_str(),
                "trainee" | "paramedic" | "co_asst" | "general_practitioner" | "specialist"
            )
        })
    {
        invalid!(position => "Posisi tidak valid.");
    }
    let division = form.recommended_division;
    if division.as_ref().is_some_and(|division| {
        !matches!(
            division.as_str(),
            "Medis"
                | "Executive"
                | "Secretary"
                | "Human Capital"
                | "Disciplinary Committee"
                | "Human Resource"
                | "General Affair"
                | "Medical Affair"
                | "Forensic"
        )
    }) {
        invalid!(division => "Divisi tidak valid.");
    }
    let role = form.recommended_role;
    if role
        .as_ref()
        .is_some_and(|role| !matches!(role.as_str(), "Probation Manager" | "Assisten Manager"))
    {
        invalid!(role => "Role tidak valid.");
    }
    if form.recommended_batch.is_some_and(|batch| !(1..=26).contains(&batch)) {
        invalid!(batch => "Batch harus 1 sampai 26.");
    }
    // The source creates legacy accounts with the initial PIN 0000.
    let input = FinalDecision {
        result: result.to_owned(),
        position,
        division,
        role,
        batch: form.recommended_batch,
        pin: Some(Password::from("0000")),
        reason,
    };
    save_final_decision(user, query.id, input).await
}

#[laravel::input]
#[validate(authenticated)]
pub struct CandidateAction {
    #[validate(required, min_length(3), max_length(1000))]
    reason: String,
    confirm_id: i32,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ReviewerRemoval {
    reviewer_id: i32,
    #[validate(required, min_length(3), max_length(1000))]
    reason: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyCandidateAction {
    refresh_interview_result: Option<String>,
    finish_interview: Option<String>,
    ai_decision: Option<String>,
    save_recruitment_portal_settings: Option<String>,
    delete_candidate_permanently: Option<String>,
    override_rejected_candidate: Option<String>,
    target_final_result: Option<String>,
    override_reason: Option<String>,
    recommended_position: Option<String>,
    recommended_batch: Option<i32>,
    portal_status: Option<String>,
    closed_message: Option<String>,
    applicant_id: Option<i32>,
    interviewer_id: Option<i32>,
}

pub async fn legacy_action(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyCandidateAction>,
) -> laravel::Result<Redirect> {
    if !crate::http::middleware::dashboard_access::Access::load(&user)
        .await?
        .permits("recruitment-management")
    {
        laravel::abort!(403);
    }
    let action_count = [
        form.refresh_interview_result.is_some(),
        form.finish_interview.is_some(),
        form.ai_decision.is_some(),
        form.save_recruitment_portal_settings.is_some(),
        form.delete_candidate_permanently.is_some(),
        form.override_rejected_candidate.is_some(),
    ]
    .into_iter()
    .filter(|present| *present)
    .count();
    if action_count != 1 {
        invalid!(applicant_id => "Permintaan kandidat tidak valid.");
    }
    if form.save_recruitment_portal_settings.is_some() {
        if form.refresh_interview_result.is_some() || form.finish_interview.is_some() || form.ai_decision.is_some() {
            invalid!(portal_status => "Permintaan kandidat tidak valid.");
        }
        return super::recruitment_candidates::legacy_portal(
            &user,
            form.portal_status.as_deref(),
            form.closed_message.as_deref(),
        )
        .await;
    }
    let Some(applicant_id) = form.applicant_id.filter(|id| *id > 0) else {
        invalid!(applicant_id => "Kandidat tidak valid.");
    };
    let medical_candidate = db::query!(
        "SELECT id FROM medical_applicants WHERE id={applicant_id} AND recruitment_type='medical_candidate'"
    )
    .select_one()
    .await?
    .is_some();
    if !medical_candidate {
        laravel::abort!(404);
    }
    if form.delete_candidate_permanently.is_some() {
        return delete_candidate(&user, applicant_id, "Penghapusan permanen melalui formulir kandidat").await;
    }
    if form.override_rejected_candidate.is_some() {
        return super::recruitment_candidates::legacy_override(
            &user,
            applicant_id,
            form.target_final_result.as_deref(),
            form.override_reason.as_deref(),
            form.recommended_position.as_deref(),
            form.recommended_batch,
        )
        .await;
    }
    let flags = usize::from(form.refresh_interview_result.is_some())
        + usize::from(form.finish_interview.is_some())
        + usize::from(form.ai_decision.is_some());
    if flags != 1 {
        invalid!(applicant_id => "Permintaan kandidat tidak valid.");
    }
    if form.finish_interview.as_deref() == Some("1") || form.ai_decision.is_some() {
        if crate::http::middleware::normalize_role(&user.role) == "staff" {
            laravel::abort!(403);
        }
        if form.finish_interview.as_deref() == Some("1") {
            let _ = finish_interview(applicant_id, None).await?;
        } else {
            let action = form.ai_decision.as_deref().unwrap_or_default();
            if !matches!(action, "proceed" | "reject") {
                invalid!(applicant_id => "Keputusan AI tidak valid.");
            }
            let _ = super::recruitment_candidates::change_stage(
                applicant_id,
                super::recruitment_candidates::Decision {
                    action: action.to_owned(),
                },
                "medical_candidate",
                &user.full_name,
            )
            .await?;
        }
        return Ok(Redirect::to("/dashboard/candidates").with("status", "Tahap kandidat diperbarui."));
    }
    if !can_manage_sessions(&user).await? {
        laravel::abort!(403);
    }
    if form.refresh_interview_result.as_deref() != Some("1") {
        invalid!(applicant_id => "Permintaan refresh interview tidak valid.");
    }

    let id = applicant_id;
    let changed = db::transaction(async |tx| {
        let applicant = db::query!(tx,"SELECT id FROM medical_applicants WHERE id={id} AND status IN ('interview','final_review') FOR UPDATE").select_one().await?;
        if applicant.is_none() { return Ok(None); }
        let blocked = db::query!(tx,"SELECT id FROM applicant_final_decisions WHERE applicant_id={id} UNION ALL SELECT id FROM system_ai_request_queue WHERE job_type='candidate_interview_prepare' AND references_json::jsonb->>'applicant_id'={id}::text AND status IN ('queued','running') LIMIT 1").select_one().await?;
        if blocked.is_some() { return Ok(None); }
        let count = db::query!(tx,"SELECT count(DISTINCT hr_id) AS n FROM applicant_interview_scores WHERE applicant_id={id}").select_one().await?.unwrap().try_get::<i64>("n")?;
        if count == 0 { return Ok(None); }
        let reviewer = if count > 1 {
            let Some(reviewer) = form.interviewer_id.filter(|id| *id > 0) else { return Ok(None); };
            let exists = db::query!(tx,"SELECT id FROM applicant_interview_scores WHERE applicant_id={id} AND hr_id={reviewer} LIMIT 1").select_one().await?;
            if exists.is_none() { return Ok(None); }
            db::query!(tx,"DELETE FROM applicant_interview_question_packs WHERE applicant_id={id} AND hr_id={reviewer}").statement().await?;
            reviewer
        } else {
            db::query!(tx,"SELECT hr_id FROM applicant_interview_scores WHERE applicant_id={id} LIMIT 1").select_one().await?.unwrap().try_get::<i32>("hr_id")?
        };
        db::query!(tx,"DELETE FROM applicant_interview_question_responses WHERE applicant_id={id} AND hr_id={reviewer}").statement().await?;
        db::query!(tx,"DELETE FROM applicant_interview_scores WHERE applicant_id={id} AND hr_id={reviewer}").statement().await?;
        refresh_interview_result(tx, id).await?;
        db::query!(tx,"UPDATE medical_applicants SET status='interview' WHERE id={id}").statement().await?;
        let reason = format!("Refresh formulir lama, interviewer #{reviewer}");
        db::query!(tx,"INSERT INTO candidate_action_audits (applicant_id,actor_id,action,reason) VALUES ({id},{user.id}::bigint,'remove_reviewer',{reason})").statement().await?;
        Ok(Some(count > 1))
    }).await?;
    let Some(deleted) = changed else {
        invalid!(applicant_id => "Sesi tidak tersedia, interviewer belum dipilih, atau kandidat sedang diproses.");
    };
    Ok(Redirect::to("/dashboard/candidates").with(
        "status",
        if deleted {
            "Sesi interviewer dihapus dan hasil dihitung ulang."
        } else {
            "Sesi interview direset."
        },
    ))
}

pub async fn remove_reviewer(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    Valid(form): Valid<ReviewerRemoval>,
) -> laravel::Result<Redirect> {
    if !can_manage_sessions(&user).await? {
        laravel::abort!(403);
    }
    let reviewer = form.reviewer_id;
    let changed = db::transaction(async |tx| {
        let row = db::query!(tx,"SELECT recruitment_type,status FROM medical_applicants WHERE id={id} AND status IN ('interview','final_review') FOR UPDATE").select_one().await?;
        if row.is_none() { return Ok(false); }
        let blocked = db::query!(tx,"SELECT id FROM applicant_final_decisions WHERE applicant_id={id} UNION ALL SELECT id FROM system_ai_request_queue WHERE job_type='candidate_interview_prepare' AND references_json::jsonb->>'applicant_id'={id}::text AND status IN ('queued','running') LIMIT 1").select_one().await?;
        if blocked.is_some() { return Ok(false); }
        let exists = db::query!(tx,"SELECT id FROM applicant_interview_scores WHERE applicant_id={id} AND hr_id={reviewer} LIMIT 1").select_one().await?;
        if exists.is_none() { return Ok(false); }
        let count = db::query!(tx,"SELECT count(DISTINCT hr_id) AS n FROM applicant_interview_scores WHERE applicant_id={id}").select_one().await?.unwrap().try_get::<i64>("n")?;
        db::query!(tx,"DELETE FROM applicant_interview_question_responses WHERE applicant_id={id} AND hr_id={reviewer}").statement().await?;
        if count > 1 {
            db::query!(tx,"DELETE FROM applicant_interview_question_packs WHERE applicant_id={id} AND hr_id={reviewer}").statement().await?;
        }
        db::query!(tx,"DELETE FROM applicant_interview_scores WHERE applicant_id={id} AND hr_id={reviewer}").statement().await?;
        refresh_interview_result(tx, id).await?;
        db::query!(tx,"UPDATE medical_applicants SET status='interview' WHERE id={id}").statement().await?;
        let audit_reason = format!("Interviewer #{reviewer}: {}", form.reason);
        db::query!(tx,"INSERT INTO candidate_action_audits (applicant_id,actor_id,action,reason) VALUES ({id},{user.id}::bigint,'remove_reviewer',{audit_reason})").statement().await?;
        Ok(true)
    }).await?;
    if !changed {
        invalid!(reason => "Sesi tidak dapat dihapus saat antrean aktif atau keputusan akhir sudah dibuat.");
    }
    Ok(Redirect::to(format!("/dashboard/candidate-interviews/{id}"))
        .with("status", "Sesi interviewer dihapus dan nilai diperbarui."))
}

pub async fn reset(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    Valid(form): Valid<CandidateAction>,
) -> laravel::Result<Redirect> {
    if !can_manage_sessions(&user).await? {
        laravel::abort!(403);
    }
    if form.confirm_id != id {
        invalid!(confirm_id => "Konfirmasi ID kandidat tidak cocok.");
    }
    let changed = db::transaction(async |tx| {
        let row = db::query!(tx,"SELECT id FROM medical_applicants WHERE id={id} AND status IN ('interview','final_review') FOR UPDATE").select_one().await?;
        if row.is_none() { return Ok(false); }
        let blocked = db::query!(tx,"SELECT id FROM applicant_final_decisions WHERE applicant_id={id} UNION ALL SELECT id FROM system_ai_request_queue WHERE job_type='candidate_interview_prepare' AND references_json::jsonb->>'applicant_id'={id}::text AND status IN ('queued','running') LIMIT 1")
            .select_one().await?;
        if blocked.is_some() { return Ok(false); }
        db::query!(tx,"DELETE FROM applicant_interview_question_responses WHERE applicant_id={id}").statement().await?;
        db::query!(tx,"DELETE FROM applicant_interview_question_packs WHERE applicant_id={id}").statement().await?;
        db::query!(tx,"DELETE FROM applicant_interview_scores WHERE applicant_id={id}").statement().await?;
        db::query!(tx,"DELETE FROM applicant_interview_results WHERE applicant_id={id}").statement().await?;
        db::query!(tx,"UPDATE medical_applicants SET status='interview',rejection_stage=NULL WHERE id={id}").statement().await?;
        db::query!(tx,"INSERT INTO candidate_action_audits (applicant_id,actor_id,action,reason) VALUES ({id},{user.id}::bigint,'reset_interview',{form.reason})").statement().await?;
        Ok(true)
    }).await?;
    if !changed {
        invalid!(reason => "Interview tidak dapat direset saat antrean aktif atau keputusan akhir sudah dibuat.");
    }
    Ok(Redirect::to(format!("/dashboard/candidate-interviews/{id}")).with("status", "Sesi interview direset."))
}

pub async fn destroy(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    Valid(form): Valid<CandidateAction>,
) -> laravel::Result<Redirect> {
    if form.confirm_id != id {
        invalid!(confirm_id => "Konfirmasi ID kandidat tidak cocok.");
    }
    delete_candidate(&user, id, &form.reason).await
}

pub(crate) async fn refresh_interview_result(tx: &mut db::AnyTransaction<'_>, id: i32) -> laravel::Result<()> {
    if let Some(calc) = interview_calculation(tx, id).await? {
        let count = calc.reviewers;
        let average = calc.score.to_string();
        let confidence = calc.confidence.to_string();
        let grade = calc.grade;
        let flags = calc.flags;
        db::query!(tx,"INSERT INTO applicant_interview_results (applicant_id,total_hr,average_score,ml_confidence,final_grade,ml_flags,is_locked) VALUES ({id},{count}::integer,{average}::numeric,{confidence}::numeric,{grade},{flags},0) ON CONFLICT (applicant_id) DO UPDATE SET total_hr=EXCLUDED.total_hr,average_score=EXCLUDED.average_score,ml_confidence=EXCLUDED.ml_confidence,final_grade=EXCLUDED.final_grade,ml_flags=EXCLUDED.ml_flags,is_locked=0,locked_at=NULL,calculated_at=CURRENT_TIMESTAMP").statement().await?;
    } else {
        db::query!(tx, "DELETE FROM applicant_interview_results WHERE applicant_id={id}")
            .statement()
            .await?;
    }
    Ok(())
}

use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{IntoResponse, Json, Params, Redirect, Response, StatusCode, Valid};
use laravel::validation::invalid;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::http::middleware::normalize_role;
use crate::models::UserRh;

pub(crate) fn question_hash(question: &str) -> String {
    let normalized = question.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    Sha256::digest(normalized.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub(super) fn can_review(user: &UserRh) -> bool {
    matches!(
        normalize_role(&user.role).as_str(),
        "probation manager" | "assisten manager" | "lead manager" | "head manager" | "vice director" | "director"
    )
}

#[laravel::input]
#[validate(authenticated)]
pub struct CorrectionInput {
    #[validate(required, min_length(10), max_length(8000))]
    corrected_answer: String,
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    Valid(form): Valid<CorrectionInput>,
) -> laravel::Result<Redirect> {
    let (status, message, conversation) = submit_correction(&user, id, &form.corrected_answer).await?;
    if status == StatusCode::NOT_FOUND {
        laravel::abort!(404);
    }
    let Some(conversation) = conversation else {
        invalid!(corrected_answer => message);
    };
    Ok(Redirect::to(format!("/dashboard/roxy-chat/{conversation}")).with("status", message))
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyCorrectionInput {
    original_message_id: i32,
    corrected_answer: String,
}

pub async fn legacy_store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyCorrectionInput>,
) -> laravel::Result<Response> {
    let (status, message, _) = submit_correction(&user, form.original_message_id, &form.corrected_answer).await?;
    Ok((
        status,
        Json(serde_json::json!({ "success": status.is_success(), "message": message })),
    )
        .into_response())
}

async fn submit_correction(
    user: &UserRh,
    id: i32,
    answer: &str,
) -> laravel::Result<(StatusCode, &'static str, Option<i32>)> {
    let answer = answer.trim();
    if id <= 0 || !(10..=8000).contains(&answer.chars().count()) {
        return Ok((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Koreksi harus berisi 10 sampai 8.000 karakter.",
            None,
        ));
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let recent = db::query!("SELECT count(*) AS n FROM bot_answer_corrections WHERE submitted_by={user.id}::bigint AND created_at > CURRENT_TIMESTAMP - INTERVAL '5 minutes'")
        .select_one().await?.unwrap().try_get::<i64>("n")?;
    if recent >= 5 {
        return Ok((
            StatusCode::TOO_MANY_REQUESTS,
            "Terlalu banyak mengirim koreksi. Coba lagi nanti.",
            None,
        ));
    }
    let source = db::query!("SELECT b.conversation_id,b.content AS wrong_answer,q.content AS question FROM bot_messages b JOIN bot_conversations c ON c.id=b.conversation_id JOIN bot_messages q ON q.id=b.reply_to_message_id AND q.conversation_id=c.id AND q.user_id=c.user_id WHERE b.id={id} AND b.sender='bot' AND q.sender='user' AND c.user_id={user.id}::bigint AND b.user_id=c.user_id AND lower(c.unit_code)=lower({unit})")
        .select_one().await?;
    let Some(source) = source else {
        return Ok((
            StatusCode::NOT_FOUND,
            "Pesan Roxy tidak ditemukan dalam percakapan Anda.",
            None,
        ));
    };
    let conversation: i32 = source.try_get("conversation_id")?;
    let question: String = source.try_get("question")?;
    let wrong: String = source.try_get("wrong_answer")?;
    let name = user.full_name.chars().take(150).collect::<String>();
    let inserted = db::query!("INSERT INTO bot_answer_corrections (unit_code,conversation_id,original_message_id,question_snapshot,wrong_answer_snapshot,corrected_answer,submitted_by,submitted_by_name) VALUES ({unit},{conversation},{id},{question},{wrong},{answer},{user.id}::bigint,{name}) ON CONFLICT (original_message_id,submitted_by) DO NOTHING RETURNING id")
        .select_one().await?;
    if inserted.is_none() {
        return Ok((StatusCode::CONFLICT, "Koreksi untuk jawaban ini sudah dikirim.", None));
    }
    Ok((
        StatusCode::OK,
        "Koreksi tersimpan dan menunggu review manager.",
        Some(conversation),
    ))
}

#[derive(Serialize)]
pub(super) struct Correction {
    id: i32,
    question: String,
    wrong: String,
    answer: String,
    submitter: String,
    status: String,
    note: Option<String>,
    reviewer: Option<String>,
    date: String,
}

pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    if !can_review(&user) {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let corrections = list(&unit, false).await?;
    Ok(inertia::render("RoxyCorrections", props! {corrections}))
}

#[laravel::input]
#[validate(authenticated)]
pub struct ReviewInput {
    #[validate(required, one_of("verify", "reject"))]
    decision: String,
    #[validate(required, min_length(5), max_length(2000))]
    note: String,
}

pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    Valid(form): Valid<ReviewInput>,
) -> laravel::Result<Redirect> {
    review_correction(&user, id, &form.decision, &form.note).await?;
    Ok(Redirect::to("/dashboard/roxy-corrections").with("status", "Review koreksi tersimpan."))
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyReviewInput {
    correction_id: i32,
    decision: String,
    verification_note: String,
}

pub async fn legacy_review(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyReviewInput>,
) -> laravel::Result<Redirect> {
    review_correction(&user, form.correction_id, &form.decision, &form.verification_note).await?;
    Ok(Redirect::to("/dashboard/roxy-corrections").with("status", "Review koreksi tersimpan."))
}

async fn review_correction(user: &UserRh, id: i32, decision: &str, review_note: &str) -> laravel::Result<()> {
    if !can_review(user) {
        laravel::abort!(403);
    }
    if !matches!(decision, "verify" | "reject") || id <= 0 {
        invalid!(decision => "Keputusan review tidak valid.");
    }
    let note = review_note.trim().to_owned();
    if !(5..=2000).contains(&note.chars().count()) {
        invalid!(note => "Alasan harus berisi 5 sampai 2.000 karakter.");
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let reviewer = user.full_name.chars().take(150).collect::<String>();
    let verified = decision == "verify";
    let changed = db::transaction(async |tx| {
        let row = tx.query("SELECT question_snapshot,corrected_answer FROM bot_answer_corrections WHERE id=$1 AND lower(unit_code)=lower($2) AND verification_status='pending' FOR UPDATE")
            .bind(id).bind(&unit).select_one().await?;
        let Some(row) = row else { return Ok(false); };
        if verified {
            let question: String = row.try_get("question_snapshot")?;
            let answer: String = row.try_get("corrected_answer")?;
            let hash = question_hash(&question);
            tx.query("INSERT INTO bot_learned_answers (unit_code,question_hash,question_text,answer_text,source_correction_id) VALUES ($1,$2,$3,$4,$5) ON CONFLICT (unit_code,question_hash) DO UPDATE SET question_text=EXCLUDED.question_text,answer_text=EXCLUDED.answer_text,source_correction_id=EXCLUDED.source_correction_id,times_reused=0,updated_at=CURRENT_TIMESTAMP")
                .bind(&unit).bind(hash).bind(question).bind(answer).bind(id).statement().await?;
        }
        let status = if verified { "verified" } else { "rejected" };
        tx.query("UPDATE bot_answer_corrections SET verification_status=$1,verification_note=$2,reviewed_by=$3,reviewed_by_name=$4,reviewed_at=CURRENT_TIMESTAMP WHERE id=$5")
            .bind(status).bind(&note).bind(user.id).bind(&reviewer).bind(id).statement().await?;
        Ok(true)
    }).await?;
    if !changed {
        invalid!(note => "Koreksi tidak ditemukan atau sudah ditinjau.");
    }
    Ok(())
}

pub(super) async fn list(unit: &str, pending: bool) -> laravel::Result<Vec<Correction>> {
    let limit = if pending { 100_i64 } else { 1000 };
    let corrections = db::query!("SELECT id,question_snapshot,wrong_answer_snapshot,corrected_answer,submitted_by_name,verification_status,verification_note,reviewed_by_name,created_at::text AS date FROM bot_answer_corrections WHERE lower(unit_code)=lower({unit}) AND (NOT {pending} OR verification_status='pending') ORDER BY CASE WHEN {pending} THEN created_at END ASC, (verification_status='pending') DESC,created_at DESC LIMIT {limit}")
        .select().await?.into_iter().map(|r| -> laravel::Result<Correction> {
            Ok(Correction { id:r.try_get("id")?, question:r.try_get("question_snapshot")?, wrong:r.try_get("wrong_answer_snapshot")?, answer:r.try_get("corrected_answer")?, submitter:r.try_get("submitted_by_name")?, status:r.try_get("verification_status")?, note:r.try_get("verification_note")?, reviewer:r.try_get("reviewed_by_name")?, date:r.try_get("date")? })
        }).collect::<laravel::Result<Vec<_>>>()?;
    Ok(corrections)
}

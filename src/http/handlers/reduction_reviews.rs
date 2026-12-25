use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Params, Redirect, Valid};
use laravel::validation::invalid;
use serde::Serialize;

use crate::models::UserRh;

async fn allowed(user: &UserRh) -> laravel::Result<bool> {
    let name = user.full_name.trim().to_lowercase();
    let name = name
        .strip_prefix("dr. ")
        .or_else(|| name.strip_prefix("dr "))
        .unwrap_or(&name);
    if name.split_whitespace().collect::<Vec<_>>().join(" ") == "programmer roxwood" {
        return Ok(true);
    }
    let id = user.id as i32;
    let division = db::query!("SELECT division FROM user_rh WHERE id={id}")
        .select_one()
        .await?
        .map(|r| r.try_get::<Option<String>>("division"))
        .transpose()?
        .flatten()
        .unwrap_or_default();
    let division = crate::http::middleware::normalize_division(&division);
    Ok(crate::http::middleware::can_access(&division, "disciplinary committee"))
}

#[derive(Serialize)]
struct Review {
    id: i64,
    name: String,
    submitter: Option<String>,
    case_code: Option<String>,
    kind: String,
    points: i32,
    date: String,
    notes: Option<String>,
    status: String,
    record: Option<String>,
    patient: Option<String>,
    reviewer: Option<String>,
    review_notes: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ReviewInput {
    #[validate(required, one_of("approved", "rejected"))]
    pub(crate) status: String,
    #[validate(max_length(2000))]
    pub(crate) notes: Option<String>,
}

pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    if !allowed(&user).await? {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let reviews = db::query!(
        r#"SELECT r.id, u.full_name, r.reduction_type, r.reduction_points,
        r.activity_date::text AS date, r.notes, r.status, m.record_code, m.patient_name,
        submitter.full_name AS submitter, c.case_code, reviewer.full_name AS reviewer, r.review_notes
        FROM (
            SELECT requests.*, row_number() OVER (
                PARTITION BY (requests.status = 'pending')
                ORDER BY CASE WHEN requests.status = 'pending' THEN requests.activity_date END DESC,
                         requests.created_at DESC, requests.id DESC
            ) AS position
            FROM disciplinary_point_reduction_requests requests
            JOIN user_rh subject ON subject.id = requests.subject_user_id
            WHERE LOWER(COALESCE(subject.unit_code,'roxwood')) = LOWER({unit})
        ) r JOIN user_rh u ON u.id = r.subject_user_id
        LEFT JOIN medical_records m ON m.id = r.medical_record_id
        LEFT JOIN user_rh submitter ON submitter.id = r.submitted_by
        LEFT JOIN disciplinary_cases c ON c.id = r.related_case_id
        LEFT JOIN user_rh reviewer ON reviewer.id = r.reviewed_by
        WHERE r.position <= 500
        ORDER BY CASE WHEN r.status = 'pending' THEN 0 ELSE 1 END,
                 CASE WHEN r.status = 'pending' THEN r.activity_date END DESC, r.created_at DESC, r.id DESC"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Review> {
        Ok(Review {
            id: r.try_get("id")?,
            name: r.try_get("full_name")?,
            submitter: r.try_get("submitter")?,
            case_code: r.try_get("case_code")?,
            kind: r.try_get("reduction_type")?,
            points: r.try_get("reduction_points")?,
            date: r.try_get("date")?,
            notes: r.try_get("notes")?,
            status: r.try_get("status")?,
            record: r.try_get("record_code")?,
            patient: r.try_get("patient_name")?,
            reviewer: r.try_get("reviewer")?,
            review_notes: r.try_get("review_notes")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    Ok(inertia::render("ReductionReviews", props! { reviews }))
}

pub async fn decide(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i64>,
    Valid(form): Valid<ReviewInput>,
) -> laravel::Result<Redirect> {
    review(&user, id, form).await
}

pub(crate) async fn review(user: &UserRh, id: i64, form: ReviewInput) -> laravel::Result<Redirect> {
    if !allowed(user).await? {
        laravel::abort!(403);
    }
    if form.notes.as_deref().is_some_and(|notes| notes.chars().count() > 2000) {
        invalid!(notes => "Catatan terlalu panjang.");
    }
    let actor = user.id as i32;
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let result = db::transaction(async |tx| {
        let row = db::query!(tx, r#"SELECT r.id,r.subject_user_id,r.reduction_type FROM disciplinary_point_reduction_requests r
            JOIN user_rh u ON u.id = r.subject_user_id WHERE r.id = {id} AND r.status = 'pending'
            AND LOWER(COALESCE(u.unit_code,'roxwood')) = LOWER({unit}) FOR UPDATE OF r"#).select_one().await?;
        if row.is_none() { return Ok(false); }
        if form.status == "approved" {
            let inserted = db::query!(tx, r#"INSERT INTO disciplinary_point_reductions
                (medical_record_id,subject_user_id,related_case_id,reduction_type,reduction_points,activity_date,notes,created_by)
                SELECT medical_record_id,subject_user_id,related_case_id,reduction_type,reduction_points,
                  activity_date,notes,{actor} FROM disciplinary_point_reduction_requests WHERE id = {id}
                ON CONFLICT (medical_record_id,subject_user_id,reduction_type) DO NOTHING RETURNING id"#).select_one().await?;
            if inserted.is_none() { return Ok(false); }
        }
        db::query!(tx, r#"UPDATE disciplinary_point_reduction_requests SET status = {form.status},
            reviewed_by = {actor}, reviewed_at = CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
            review_notes = {form.notes}, updated_at = CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
            WHERE id = {id}"#).statement().await?;
        let row = row.unwrap();
        let subject: i32 = row.try_get("subject_user_id")?;
        let kind: String = row.try_get("reduction_type")?;
        let message = format!("Pengajuan pengurangan poin {}. Aktivitas: {}. {}", 
            if form.status == "approved" { "disetujui" } else { "ditolak" }, kind, form.notes.as_deref().unwrap_or(""));
        db::query!(tx, "INSERT INTO user_inbox (user_id,title,message,type,is_read) VALUES ({subject},'Validasi Pengurangan Poin',{message},'disciplinary_reduction_request',0)").statement().await?;
        Ok(true)
    }).await?;
    if !result {
        invalid!(status => "Pengajuan sudah diproses, tidak tersedia, atau pengurangan sudah tercatat.");
    }
    Ok(Redirect::to("/dashboard/reduction-reviews").with("status", "Keputusan validasi berhasil disimpan."))
}

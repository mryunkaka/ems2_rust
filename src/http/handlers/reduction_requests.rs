use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{OrAbort, Redirect, Valid};
use laravel::validation::invalid;
use serde::Serialize;

use crate::http::handlers::events::validate_date;
use crate::models::UserRh;

#[derive(Serialize)]
struct OptionItem {
    kind: String,
    label: String,
    points: i32,
}
#[derive(Serialize)]
struct CaseItem {
    id: i64,
    code: String,
    name: String,
}
#[derive(Serialize)]
struct RequestItem {
    id: i64,
    kind: String,
    points: i32,
    date: String,
    notes: Option<String>,
    status: String,
    review_notes: Option<String>,
    reviewer: Option<String>,
    case_code: Option<String>,
}

const REDUCTION_OPTIONS: [(&str, i32); 5] = [
    ("social_service", 2),
    ("assistant_minor", 2),
    ("assistant_major", 4),
    ("dpjp_minor", 6),
    ("dpjp_major", 8),
];

#[laravel::input]
#[validate(authenticated)]
pub struct RequestInput {
    #[validate(
        required,
        one_of("social_service", "assistant_minor", "assistant_major", "dpjp_minor", "dpjp_major")
    )]
    kind: String,
    date: String,
    case_id: Option<i64>,
    #[validate(max_length(4000))]
    notes: Option<String>,
}

async fn medical_user(id: i32) -> laravel::Result<bool> {
    let row = db::query!("SELECT division FROM user_rh WHERE id={id}")
        .select_one()
        .await?
        .or_abort(403)?;
    let division = row.try_get::<Option<String>>("division")?.unwrap_or_default();
    let normalized = division.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    Ok(matches!(
        normalized.as_str(),
        "medis" | "medical" | "devisi medis" | "divisi medis" | "division medis"
    ))
}

fn label(kind: &str) -> &str {
    match kind {
        "social_service" => "Kegiatan sosial",
        "assistant_minor" => "Asisten tindakan minor",
        "assistant_major" => "Asisten tindakan mayor",
        "dpjp_minor" => "DPJP operasi minor",
        "dpjp_major" => "DPJP operasi mayor",
        _ => kind,
    }
}

pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    let id = user.id as i32;
    if !medical_user(id).await? {
        laravel::abort!(403);
    }
    let points = db::query!(r#"SELECT GREATEST(0,COALESCE((SELECT SUM(total_points) FROM disciplinary_cases WHERE subject_user_id={id}),0)
      -COALESCE((SELECT SUM(reduction_points) FROM disciplinary_point_reductions WHERE subject_user_id={id}),0))::bigint AS points"#)
        .select_one().await?.or_abort(500)?.try_get::<i64>("points")?;
    let settings =
        db::query!("SELECT reduction_type,reduction_points AS points FROM disciplinary_medical_reduction_settings")
            .select()
            .await?
            .into_iter()
            .map(|r| -> laravel::Result<(String, i32)> { Ok((r.try_get("reduction_type")?, r.try_get("points")?)) })
            .collect::<laravel::Result<std::collections::HashMap<_, _>>>()?;
    let options: Vec<_> = REDUCTION_OPTIONS
        .iter()
        .map(|(kind, default)| OptionItem {
            kind: (*kind).into(),
            label: label(kind).into(),
            points: settings.get(*kind).copied().unwrap_or(*default).max(0),
        })
        .collect();
    let cases = db::query!("SELECT id,case_code,case_name FROM disciplinary_cases WHERE subject_user_id={id} ORDER BY case_date DESC,id DESC LIMIT 500")
        .select().await?.into_iter().map(|r| -> laravel::Result<CaseItem> {
            Ok(CaseItem { id:r.try_get("id")?, code:r.try_get("case_code")?, name:r.try_get("case_name")? })
        }).collect::<laravel::Result<Vec<_>>>()?;
    let requests = db::query!(
        r#"SELECT r.id,r.reduction_type,r.reduction_points,r.activity_date::text AS date,r.notes,r.status,
      r.review_notes,u.full_name AS reviewer,c.case_code FROM disciplinary_point_reduction_requests r
      LEFT JOIN user_rh u ON u.id=r.reviewed_by LEFT JOIN disciplinary_cases c ON c.id=r.related_case_id
      WHERE r.subject_user_id={id} ORDER BY r.created_at DESC,r.id DESC LIMIT 500"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<RequestItem> {
        Ok(RequestItem {
            id: r.try_get("id")?,
            kind: r.try_get("reduction_type")?,
            points: r.try_get("reduction_points")?,
            date: r.try_get("date")?,
            notes: r.try_get("notes")?,
            status: r.try_get("status")?,
            review_notes: r.try_get("review_notes")?,
            reviewer: r.try_get("reviewer")?,
            case_code: r.try_get("case_code")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    Ok(inertia::render(
        "ReductionRequests",
        props! { points, options, cases, requests },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<RequestInput>,
) -> laravel::Result<Redirect> {
    submit(&user, form).await
}

async fn submit(user: &UserRh, form: RequestInput) -> laravel::Result<Redirect> {
    if !matches!(
        form.kind.as_str(),
        "social_service" | "assistant_minor" | "assistant_major" | "dpjp_minor" | "dpjp_major"
    ) || form.notes.as_deref().is_some_and(|notes| notes.chars().count() > 4000)
    {
        invalid!(kind => "Jenis kegiatan atau catatan tidak valid.");
    }
    let id = user.id as i32;
    if !medical_user(id).await? {
        laravel::abort!(403);
    }
    validate_date(&form.date)?;
    db::transaction(async |tx| {
        let lock = format!("disciplinary-reduction:{id}");
        db::query!(tx, "SELECT pg_advisory_xact_lock(hashtextextended({lock},0))").statement().await?;
        let points = db::query!(tx, r#"SELECT GREATEST(0,COALESCE((SELECT SUM(total_points) FROM disciplinary_cases WHERE subject_user_id={id}),0)
          -COALESCE((SELECT SUM(reduction_points) FROM disciplinary_point_reductions WHERE subject_user_id={id}),0))::bigint AS points"#)
            .select_one().await?.or_abort(500)?.try_get::<i64>("points")?;
        if points == 0 { invalid!(kind => "Pengajuan hanya tersedia ketika Anda memiliki poin aktif."); }
        if let Some(case_id) = form.case_id {
            let found = db::query!(tx, "SELECT id FROM disciplinary_cases WHERE id={case_id} AND subject_user_id={id}").select_one().await?;
            if found.is_none() { invalid!(case_id => "Kasus terkait tidak sesuai dengan akun Anda."); }
        }
        let default = REDUCTION_OPTIONS.iter().find(|(kind,_)| *kind == form.kind).map(|(_,points)| *points).unwrap_or_default();
        let setting = db::query!(tx, "SELECT reduction_points AS points FROM disciplinary_medical_reduction_settings WHERE reduction_type={form.kind}")
            .select_one().await?.map(|r| r.try_get::<i32>("points")).transpose()?.unwrap_or(default).max(0);
        db::query!(tx, r#"INSERT INTO disciplinary_point_reduction_requests
          (subject_user_id,related_case_id,reduction_type,reduction_points,activity_date,notes,submitted_by)
          VALUES ({id},{form.case_id},{form.kind},{setting},CAST({form.date} AS date),{form.notes},{id})"#).statement().await?;
        Ok(())
    }).await?;
    Ok(Redirect::to("/dashboard/reduction-requests").with("status", "Pengajuan berhasil dikirim ke COMDIS."))
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyReductionAction {
    #[validate(required, one_of("submit_request", "approve_request", "reject_request"))]
    action: String,
    reduction_type: Option<String>,
    activity_date: Option<String>,
    related_case_id: Option<i64>,
    notes: Option<String>,
    request_id: Option<i64>,
    review_notes: Option<String>,
    redirect_to: Option<String>,
}

pub async fn legacy(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyReductionAction>,
) -> laravel::Result<Redirect> {
    match form.action.as_str() {
        "submit_request" => {
            let input = RequestInput {
                kind: form.reduction_type.unwrap_or_default(),
                date: form.activity_date.unwrap_or_default(),
                case_id: form.related_case_id.filter(|id| *id > 0),
                notes: form.notes,
            };
            submit(&user, input).await
        }
        "approve_request" | "reject_request" => {
            let id = form.request_id.filter(|id| *id > 0).or_abort(422)?;
            let decision = crate::http::handlers::reduction_reviews::ReviewInput {
                status: if form.action == "approve_request" {
                    "approved"
                } else {
                    "rejected"
                }
                .into(),
                notes: form.review_notes,
            };
            let _ = crate::http::handlers::reduction_reviews::review(&user, id, decision).await?;
            let destination = match form.redirect_to.as_deref() {
                Some("disciplinary_point_reduction_validation.php") => "/dashboard/reduction-reviews",
                _ => "/dashboard/reduction-requests",
            };
            Ok(Redirect::to(destination).with("status", "Keputusan validasi berhasil disimpan."))
        }
        _ => laravel::abort!(422),
    }
}

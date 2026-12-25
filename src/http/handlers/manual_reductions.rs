use laravel::auth::Authenticated;
use laravel::db;
use laravel::prelude::{Params, Redirect, Valid};
use laravel::validation::invalid;
use serde::Serialize;

use crate::http::handlers::{disciplinary_cases::can_manage_committee, events::validate_date};
use crate::models::UserRh;

#[derive(Serialize)]
pub struct Reduction {
    id: i64,
    subject: String,
    kind: String,
    points: i32,
    date: String,
    notes: Option<String>,
    case_code: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ReductionInput {
    #[validate(min_value(1))]
    pub(super) subject_id: i32,
    #[validate(
        required,
        one_of("social_service", "assistant_minor", "assistant_major", "dpjp_minor", "dpjp_major")
    )]
    pub(super) kind: String,
    #[validate(required)]
    pub(super) date: String,
    pub(super) case_id: Option<i64>,
    #[validate(max_length(5000))]
    pub(super) notes: Option<String>,
}

pub async fn list(unit: &str) -> laravel::Result<Vec<Reduction>> {
    db::query!(
        r#"SELECT r.id,u.full_name,r.reduction_type,r.reduction_points,r.activity_date::text AS date,
        r.notes,c.case_code FROM disciplinary_point_reductions r JOIN user_rh u ON u.id = r.subject_user_id
        LEFT JOIN disciplinary_cases c ON c.id = r.related_case_id
        WHERE LOWER(COALESCE(u.unit_code,'roxwood')) = LOWER({unit})
        ORDER BY r.activity_date DESC,r.id DESC LIMIT 1000"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Reduction> {
        Ok(Reduction {
            id: r.try_get("id")?,
            subject: r.try_get("full_name")?,
            kind: r.try_get("reduction_type")?,
            points: r.try_get("reduction_points")?,
            date: r.try_get("date")?,
            notes: r.try_get("notes")?,
            case_code: r.try_get("case_code")?,
        })
    })
    .collect()
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<ReductionInput>,
) -> laravel::Result<Redirect> {
    save(&user, form).await
}

pub(super) async fn save(user: &UserRh, form: ReductionInput) -> laravel::Result<Redirect> {
    if !can_manage_committee(user).await? {
        laravel::abort!(403);
    }
    validate_date(&form.date)?;
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let actor = user.id as i32;
    let row = db::query!(
        r#"INSERT INTO disciplinary_point_reductions
        (subject_user_id,related_case_id,reduction_type,reduction_points,activity_date,notes,created_by)
        SELECT u.id,{form.case_id},s.reduction_type,s.reduction_points,{form.date}::date,{form.notes},{actor}
        FROM user_rh u JOIN disciplinary_medical_reduction_settings s ON s.reduction_type = {form.kind}
        WHERE u.id = {form.subject_id} AND LOWER(COALESCE(u.unit_code,'roxwood')) = LOWER({unit})
        AND ({form.case_id}::bigint IS NULL OR EXISTS (SELECT 1 FROM disciplinary_cases c
          WHERE c.id = {form.case_id} AND c.subject_user_id = u.id)) RETURNING id"#
    )
    .select_one()
    .await?;
    if row.is_none() {
        invalid!(subject_id => "Medis, jenis pengurangan, atau kasus tidak sesuai.");
    }
    Ok(Redirect::to("/dashboard/disciplinary-cases").with("status", "Pengurangan poin berhasil dicatat."))
}

pub async fn destroy(Authenticated(user): Authenticated<UserRh>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    remove(&user, id).await
}

pub(super) async fn remove(user: &UserRh, id: i64) -> laravel::Result<Redirect> {
    if !can_manage_committee(user).await? {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let row = db::query!(
        r#"DELETE FROM disciplinary_point_reductions r USING user_rh u
        WHERE r.id = {id} AND u.id = r.subject_user_id AND LOWER(COALESCE(u.unit_code,'roxwood')) = LOWER({unit})
        RETURNING r.id"#
    )
    .select_one()
    .await?;
    if row.is_none() {
        laravel::abort!(404);
    }
    Ok(Redirect::to("/dashboard/disciplinary-cases").with("status", "Pengurangan poin berhasil dihapus."))
}

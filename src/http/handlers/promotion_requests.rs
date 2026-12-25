use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Params, Query, Redirect, Valid};
use laravel::validation::invalid;
use serde::Serialize;

use crate::models::UserRh;

#[laravel::input]
#[validate(authenticated)]
pub struct ReviewDecision {
    #[validate(required, one_of("approved", "rejected"))]
    status: String,
    #[validate(max_length(2000))]
    note: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyReview {
    #[validate(required, min_value(1))]
    request_id: i64,
    #[validate(required, one_of("approve", "reject", "delete"))]
    action: String,
    #[validate(max_length(2000))]
    reviewer_note: Option<String>,
}

pub async fn legacy_review(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyReview>,
) -> laravel::Result<Redirect> {
    match form.action.as_str() {
        "delete" => remove_request(&user, form.request_id).await,
        "approve" | "reject" => {
            let status = if form.action == "approve" {
                "approved"
            } else {
                "rejected"
            };
            decide(
                &user,
                form.request_id,
                ReviewDecision {
                    status: status.into(),
                    note: form.reviewer_note,
                },
            )
            .await
        }
        _ => laravel::abort!(422),
    }
}

pub async fn decision(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i64>,
    Valid(form): Valid<ReviewDecision>,
) -> laravel::Result<Redirect> {
    decide(&user, id, form).await
}

async fn decide(user: &UserRh, id: i64, form: ReviewDecision) -> laravel::Result<Redirect> {
    if !can_review_promotions(user).await? {
        laravel::abort!(403);
    }
    let reviewer = user.id as i64;
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let note = form
        .note
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let changed = db::transaction(async |tx| {
        let row = db::query!(
            tx,
            r#"SELECT r.user_id,r.from_position,r.to_position,u.position,u.full_name
            FROM position_promotion_requests r JOIN user_rh u ON u.id=r.user_id
            WHERE r.id={id} AND r.status='pending' AND r.user_id <> {reviewer}
              AND lower(coalesce(u.unit_code,'roxwood'))=lower({unit})
            FOR UPDATE OF r,u"#
        )
        .select_one()
        .await?;
        let Some(row) = row else {
            return Ok(false);
        };
        let subject: i32 = row.try_get("user_id")?;
        let from = normalize_position(&row.try_get::<String>("from_position")?);
        let to = normalize_position(&row.try_get::<String>("to_position")?);
        let current: Option<String> = row.try_get("position")?;
        let name: String = row.try_get("full_name")?;
        if current.as_deref().map(normalize_position).as_deref() != Some(from.as_str())
            || next_position(&from) != Some(to.as_str())
        {
            return Ok(false);
        }
        if form.status == "approved" {
            let name = promoted_name(&name, &to);
            db::query!(
                tx,
                "UPDATE user_rh SET position={to}, full_name={name}, updated_at=CURRENT_TIMESTAMP WHERE id={subject}"
            )
            .statement()
            .await?;
        }
        db::query!(
            tx,
            r#"UPDATE position_promotion_requests SET status={form.status},
            reviewer_note={note},reviewed_by={reviewer},
            reviewed_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' WHERE id={id}"#
        )
        .statement()
        .await?;
        Ok(true)
    })
    .await?;
    if !changed {
        invalid!(status => "Pengajuan tidak tersedia atau jalur jabatan sudah berubah.");
    }
    Ok(Redirect::to("/dashboard/promotion-reviews").with("status", "Keputusan pengajuan disimpan."))
}

#[laravel::query]
pub struct ReviewFilters {
    #[validate(one_of("pending", "approved", "rejected"))]
    status: Option<String>,
    #[validate(one_of("trainee", "paramedic", "co_asst", "general_practitioner", "specialist"))]
    position: Option<String>,
}

#[derive(Serialize)]
struct PromotionRequest {
    id: i64,
    name: String,
    position: Option<String>,
    from_position: String,
    to_position: String,
    status: String,
    batch: Option<i32>,
    joined: Option<String>,
    submitted: String,
    reviewed: Option<String>,
    reviewed_by_name: Option<String>,
    reviewer_note: Option<String>,
    notes: Option<String>,
    duty_note: Option<String>,
    case_title: Option<String>,
    case_subject: Option<String>,
}

#[derive(Serialize)]
struct Operation {
    patient_name: Option<String>,
    procedure_name: Option<String>,
    dpjp: Option<String>,
    operation_role: Option<String>,
    operation_level: Option<String>,
    medical_record_id: Option<i32>,
    record_code: Option<String>,
    has_ktp: bool,
    has_mri: bool,
}

async fn can_review_promotions(user: &UserRh) -> laravel::Result<bool> {
    Ok(crate::http::middleware::dashboard_access::Access::load(user)
        .await?
        .permits("promotion-reviews"))
}

async fn can_delete_request(user: &UserRh) -> laravel::Result<bool> {
    if user.role.trim().eq_ignore_ascii_case("staff") || user.role.trim().is_empty() {
        return Ok(false);
    }
    let id = user.id as i32;
    let division = db::query!("SELECT division FROM user_rh WHERE id={id}")
        .select_one()
        .await?
        .and_then(|r| r.try_get::<Option<String>>("division").ok().flatten())
        .unwrap_or_default();
    Ok(crate::http::middleware::normalize_division(&division) == "medical affair")
}

pub async fn destroy(Authenticated(user): Authenticated<UserRh>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    remove_request(&user, id).await
}

async fn remove_request(user: &UserRh, id: i64) -> laravel::Result<Redirect> {
    if !can_delete_request(user).await? {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let deleted = db::query!(
        r#"DELETE FROM position_promotion_requests r USING user_rh u
        WHERE r.id={id} AND u.id=r.user_id AND lower(coalesce(u.unit_code,'roxwood'))=lower({unit})
        RETURNING r.id"#
    )
    .select_one()
    .await?;
    if deleted.is_none() {
        laravel::abort!(404);
    }
    Ok(Redirect::to("/dashboard/promotion-reviews").with("status", "Pengajuan berhasil dihapus."))
}

pub(crate) fn normalize_position(position: &str) -> String {
    let raw = position.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    match raw.as_str() {
        "training" | "trainee" => "trainee".into(),
        "(co.ast)" | "(co. ast)" | "co.ast" | "co. ast" | "co asst" | "co. asst" | "co-ass" | "co_asst" | "coasst" => {
            "co_asst".into()
        }
        "dokter umum" | "dr umum" | "general practitioner" | "gp" => "general_practitioner".into(),
        "dokter spesialis" | "dr spesialis" | "specialist" | "specialist doctor" => "specialist".into(),
        _ => raw.replace(' ', "_"),
    }
}

fn next_position(position: &str) -> Option<&'static str> {
    match position {
        "trainee" => Some("paramedic"),
        "paramedic" => Some("co_asst"),
        "co_asst" => Some("general_practitioner"),
        _ => None,
    }
}

fn promoted_name(name: &str, position: &str) -> String {
    use regex::Regex;
    use std::sync::OnceLock;
    static PREFIX: OnceLock<Regex> = OnceLock::new();
    static SUFFIX: OnceLock<Regex> = OnceLock::new();
    let prefix = PREFIX.get_or_init(|| Regex::new(r"(?i)^(?:drg?\.?|prof\.?|ir\.?)\s+").unwrap());
    let suffix = SUFFIX.get_or_init(|| {
        Regex::new(r"(?i)(?:\s*,?\s*(?:A\.\s*Md\s*Kep\.?|S\.\s*Ked\.?|Sp\.\s*\p{L}[\p{L}.-]{0,19})|\s+specialist)+$")
            .unwrap()
    });
    let normalized = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let base = prefix.replace(&normalized, "");
    let mut base = base.into_owned();
    loop {
        let next = suffix
            .replace(&base, "")
            .trim_matches(|c: char| c.is_whitespace() || c == ',')
            .to_owned();
        if next == base {
            break;
        }
        base = next;
    }
    if normalized.is_empty() {
        return normalized;
    }
    match position {
        "paramedic" => format!("{base}, A. Md Kep"),
        "co_asst" => format!("{base}, S. Ked"),
        "general_practitioner" => format!("dr. {base}"),
        "trainee" => base,
        _ => normalized,
    }
}

pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    let user_id = user.id as i64;
    let requests = requests(Some(user_id), None, None, None, None).await?;
    let eligibility = crate::http::handlers::promotion_applications::eligibility(&user).await?;
    Ok(inertia::render(
        "PromotionRequests",
        props! {
            requests, eligibility, review => false, status => "all", position => "all",
            current_name => user.full_name, current_position => current_position(user_id).await?
        },
    ))
}

pub async fn review(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<ReviewFilters>,
) -> laravel::Result<Page> {
    if !can_review_promotions(&user).await? {
        laravel::abort!(403);
    }
    let status = filters.status.unwrap_or_else(|| "pending".to_owned());
    let position = filters.position;
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let requests = requests(None, Some(status.clone()), position.clone(), None, Some(unit)).await?;
    Ok(inertia::render(
        "PromotionRequests",
        props! {
            requests, review => true, status, position => position.unwrap_or_else(|| "all".to_owned()),
            current_name => user.full_name, current_position => Option::<String>::None
        },
    ))
}

pub async fn show(Authenticated(user): Authenticated<UserRh>, Params(id): Params<i64>) -> laravel::Result<Page> {
    let reviewer_access = can_review_promotions(&user).await?;
    let owner = if reviewer_access { None } else { Some(user.id as i64) };
    let unit = if owner.is_none() {
        Some(user.unit_code.clone().unwrap_or_else(|| "roxwood".into()))
    } else {
        None
    };
    let request = requests(owner, None, None, Some(id), unit).await?.into_iter().next();
    let Some(request) = request else {
        laravel::abort!(404);
    };
    let reviewer = user.id as i64;
    let can_review = if reviewer_access && request.status == "pending" {
        db::query!(
            "SELECT r.id FROM position_promotion_requests r JOIN user_rh u ON u.id=r.user_id WHERE r.id={id} AND r.user_id <> {reviewer} AND lower(coalesce(u.unit_code,'roxwood'))=lower(coalesce({user.unit_code}::text,'roxwood'))"
        )
        .select_one()
        .await?
        .is_some()
    } else {
        false
    };
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let rows = db::query!(
        r#"SELECT o.patient_name, o.procedure_name, o.dpjp, o.operation_role, o.operation_level,
                  CASE WHEN lower(coalesce(doctor.unit_code,creator.unit_code,'roxwood'))=lower({unit})
                       THEN r.id END AS medical_record_id,
                  CASE WHEN lower(coalesce(doctor.unit_code,creator.unit_code,'roxwood'))=lower({unit})
                       THEN r.record_code END AS record_code,
                  (lower(coalesce(doctor.unit_code,creator.unit_code,'roxwood'))=lower({unit})
                   AND NULLIF(trim(r.ktp_file_path),'') IS NOT NULL) AS has_ktp,
                  (lower(coalesce(doctor.unit_code,creator.unit_code,'roxwood'))=lower({unit})
                   AND NULLIF(trim(r.mri_file_path),'') IS NOT NULL) AS has_mri
           FROM position_promotion_request_operations o
           LEFT JOIN medical_records r ON r.id=o.medical_record_id
             AND coalesce(r.visibility_scope,'standard')='standard'
           LEFT JOIN user_rh doctor ON doctor.id=r.doctor_id
           LEFT JOIN user_rh creator ON creator.id=r.created_by
           WHERE o.request_id = {id} ORDER BY o.sort_order, o.id"#
    )
    .select()
    .await?;
    let operations = rows
        .into_iter()
        .map(|row| -> laravel::Result<Operation> {
            Ok(Operation {
                patient_name: row.try_get("patient_name")?,
                procedure_name: row.try_get("procedure_name")?,
                dpjp: row.try_get("dpjp")?,
                operation_role: row.try_get("operation_role")?,
                operation_level: row.try_get("operation_level")?,
                medical_record_id: row.try_get("medical_record_id")?,
                record_code: row.try_get("record_code")?,
                has_ktp: row.try_get("has_ktp")?,
                has_mri: row.try_get("has_mri")?,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;
    let can_delete = can_delete_request(&user).await?;
    Ok(inertia::render(
        "PromotionRequestDetail",
        props! { request, operations, can_review, can_delete },
    ))
}

async fn current_position(id: i64) -> laravel::Result<Option<String>> {
    let row = db::query!("SELECT position FROM user_rh WHERE id = {id}::bigint")
        .select_one()
        .await?;
    match row {
        Some(row) => Ok(row.try_get("position")?),
        None => Ok(None),
    }
}

async fn requests(
    owner: Option<i64>,
    status: Option<String>,
    position: Option<String>,
    id: Option<i64>,
    unit: Option<String>,
) -> laravel::Result<Vec<PromotionRequest>> {
    let rows = db::query!(
        r#"SELECT r.id, u.full_name AS name, u.position, r.from_position, r.to_position, r.status,
           r.batch_snapshot, r.join_date_snapshot::text AS joined,
           TO_CHAR(r.submitted_at, 'YYYY-MM-DD HH24:MI') AS submitted,
           TO_CHAR(r.reviewed_at, 'YYYY-MM-DD HH24:MI') AS reviewed,
           rb.full_name AS reviewed_by_name,
           r.reviewer_note, r.requirement_notes_snapshot, r.duty_note_snapshot, r.case_title, r.case_subject
           FROM position_promotion_requests r JOIN user_rh u ON u.id = r.user_id
           LEFT JOIN user_rh rb ON rb.id=r.reviewed_by
           WHERE ({owner}::bigint IS NULL OR r.user_id = {owner}::bigint)
             AND ({status}::text IS NULL OR r.status = {status}::text)
             AND ({position}::text IS NULL OR
               CASE lower(regexp_replace(trim(coalesce(u.position,'')), '\s+', ' ', 'g'))
                 WHEN 'training' THEN 'trainee'
                 WHEN '(co.ast)' THEN 'co_asst'
                 WHEN '(co. ast)' THEN 'co_asst'
                 WHEN 'co.ast' THEN 'co_asst'
                 WHEN 'co. ast' THEN 'co_asst'
                 WHEN 'co asst' THEN 'co_asst'
                 WHEN 'co. asst' THEN 'co_asst'
                 WHEN 'co-ass' THEN 'co_asst'
                 WHEN 'coasst' THEN 'co_asst'
                 WHEN 'dokter umum' THEN 'general_practitioner'
                 WHEN 'dr umum' THEN 'general_practitioner'
                 WHEN 'general practitioner' THEN 'general_practitioner'
                 WHEN 'gp' THEN 'general_practitioner'
                 WHEN 'dokter spesialis' THEN 'specialist'
                 WHEN 'dr spesialis' THEN 'specialist'
                 WHEN 'specialist doctor' THEN 'specialist'
                 ELSE replace(lower(regexp_replace(trim(coalesce(u.position,'')), '\s+', ' ', 'g')), ' ', '_')
               END = {position}::text)
             AND ({id}::bigint IS NULL OR r.id = {id}::bigint)
             AND ({unit}::text IS NULL OR lower(coalesce(u.unit_code,'roxwood'))=lower({unit}::text))
           ORDER BY r.submitted_at DESC, r.id DESC LIMIT 500"#
    )
    .select()
    .await?;
    rows.into_iter()
        .map(|row| -> laravel::Result<PromotionRequest> {
            Ok(PromotionRequest {
                id: row.try_get("id")?,
                name: row.try_get("name")?,
                position: row.try_get("position")?,
                from_position: row.try_get("from_position")?,
                to_position: row.try_get("to_position")?,
                status: row.try_get("status")?,
                batch: row.try_get("batch_snapshot")?,
                joined: row.try_get("joined")?,
                submitted: row.try_get("submitted")?,
                reviewed: row.try_get("reviewed")?,
                reviewed_by_name: row.try_get("reviewed_by_name")?,
                reviewer_note: row.try_get("reviewer_note")?,
                notes: row.try_get("requirement_notes_snapshot")?,
                duty_note: row.try_get("duty_note_snapshot")?,
                case_title: row.try_get("case_title")?,
                case_subject: row.try_get("case_subject")?,
            })
        })
        .collect()
}

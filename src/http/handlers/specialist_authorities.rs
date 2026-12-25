use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{OrAbort, Redirect, Valid};
use laravel::validation::invalid;
use serde::Serialize;

use crate::http::handlers::specialist_training::can_access_training;
use crate::models::UserRh;

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyAction {
    action: String,
    user_id: Option<i32>,
    training_name: Option<String>,
    provider_name: Option<String>,
    category: Option<String>,
    certificate_number: Option<String>,
    start_date: Option<String>,
    end_date: Option<String>,
    status: Option<String>,
    notes: Option<String>,
    promotion_request_id: Option<i64>,
    clinical_score: Option<i32>,
    training_score: Option<i32>,
    readiness_score: Option<i32>,
    recommendation: Option<String>,
    assessment_id: Option<i64>,
    specialty_name: Option<String>,
    privilege_scope: Option<String>,
    effective_date: Option<String>,
    expiry_date: Option<String>,
}

pub async fn legacy_action(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyAction>,
) -> laravel::Result<Redirect> {
    if !can_access_training(&user).await? {
        laravel::abort!(403);
    }
    let text = |value: Option<String>| value.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
    let notes = text(form.notes);
    if notes.as_ref().is_some_and(|v| v.chars().count() > 5000) {
        invalid!(notes => "Catatan terlalu panjang.");
    }
    match form.action.as_str() {
        "save_training" => {
            let user_id = form.user_id.filter(|id| *id > 0).or_abort(400)?;
            let training_name = text(form.training_name).unwrap_or_default();
            let category = text(form.category).unwrap_or_default();
            let start_date = text(form.start_date).unwrap_or_default();
            let end_date = text(form.end_date);
            let provider_name = text(form.provider_name);
            let certificate_number = text(form.certificate_number);
            let status = text(form.status).unwrap_or_else(|| "planned".into());
            if training_name.is_empty()
                || training_name.chars().count() > 255
                || category.is_empty()
                || category.chars().count() > 100
                || !valid_date(&start_date)
                || end_date.as_deref().is_some_and(|d| !valid_date(d))
                || provider_name.as_ref().is_some_and(|v| v.chars().count() > 255)
                || certificate_number.as_ref().is_some_and(|v| v.chars().count() > 100)
                || !matches!(status.as_str(), "planned" | "ongoing" | "completed" | "expired")
            {
                invalid!(training_name => "Data pelatihan tidak valid.");
            }
            super::specialist_training::store(
                Authenticated(user),
                Valid(super::specialist_training::TrainingInput {
                    user_id,
                    training_name,
                    provider_name,
                    category,
                    certificate_number,
                    start_date,
                    end_date,
                    status,
                    notes,
                }),
            )
            .await
        }
        "save_assessment" => {
            let request_id = form.promotion_request_id.filter(|id| *id > 0).or_abort(400)?;
            let clinical = form.clinical_score.unwrap_or_default();
            let training = form.training_score.unwrap_or_default();
            let readiness = form.readiness_score.unwrap_or_default();
            let recommendation = text(form.recommendation).unwrap_or_else(|| "recommended".into());
            if [clinical, training, readiness].iter().any(|v| !(0..=100).contains(v))
                || !matches!(
                    recommendation.as_str(),
                    "recommended" | "follow_up_required" | "not_recommended"
                )
            {
                invalid!(clinical_score => "Nilai atau rekomendasi tidak valid.");
            }
            store_assessment(
                Authenticated(user),
                Valid(AssessmentInput {
                    request_id,
                    clinical,
                    training,
                    readiness,
                    recommendation,
                    notes,
                }),
            )
            .await
        }
        "save_authorization" => {
            let user_id = form.user_id.filter(|id| *id > 0).or_abort(400)?;
            let specialty = text(form.specialty_name).unwrap_or_default();
            let scope = text(form.privilege_scope).unwrap_or_default();
            let effective = text(form.effective_date).unwrap_or_default();
            let expiry = text(form.expiry_date);
            let status = text(form.status).unwrap_or_else(|| "active".into());
            if specialty.is_empty()
                || specialty.chars().count() > 150
                || scope.is_empty()
                || scope.chars().count() > 5000
                || !matches!(status.as_str(), "active" | "expired" | "revoked")
            {
                invalid!(specialty_name => "Data otorisasi tidak valid.");
            }
            store_authorization(
                Authenticated(user),
                Valid(AuthorizationInput {
                    user_id,
                    assessment_id: form.assessment_id.filter(|id| *id > 0),
                    specialty,
                    scope,
                    effective,
                    expiry,
                    status,
                    notes,
                }),
            )
            .await
        }
        _ => {
            invalid!(action => "Aksi Medical Affair tidak dikenali.");
        }
    }
}

#[derive(Serialize)]
struct Choice {
    id: i64,
    label: String,
    medic_id: Option<i32>,
}

#[derive(Serialize)]
struct Assessment {
    id: i64,
    code: String,
    name: String,
    request: i64,
    from_position: String,
    to_position: String,
    clinical: i32,
    training: i32,
    readiness: i32,
    total: i32,
    recommendation: String,
    notes: Option<String>,
    assessor: String,
}

#[derive(Serialize)]
struct Authorization {
    id: i64,
    code: String,
    name: String,
    specialty: String,
    scope: String,
    effective: String,
    expiry: Option<String>,
    status: String,
    assessment: Option<i64>,
    assessment_code: Option<String>,
    approver: Option<String>,
    notes: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct AssessmentInput {
    #[validate(min_value(1))]
    pub(super) request_id: i64,
    #[validate(min_value(0), max_value(100))]
    pub(super) clinical: i32,
    #[validate(min_value(0), max_value(100))]
    pub(super) training: i32,
    #[validate(min_value(0), max_value(100))]
    pub(super) readiness: i32,
    #[validate(required, one_of("recommended", "follow_up_required", "not_recommended"))]
    pub(super) recommendation: String,
    #[validate(max_length(5000))]
    pub(super) notes: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct AuthorizationInput {
    #[validate(min_value(1))]
    pub(super) user_id: i32,
    pub(super) assessment_id: Option<i64>,
    #[validate(required, max_length(150))]
    pub(super) specialty: String,
    #[validate(required, max_length(5000))]
    pub(super) scope: String,
    #[validate(required)]
    pub(super) effective: String,
    pub(super) expiry: Option<String>,
    #[validate(required, one_of("active", "expired", "revoked"))]
    pub(super) status: String,
    #[validate(max_length(5000))]
    pub(super) notes: Option<String>,
}

pub async fn assessments(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    if !can_access_training(&user).await? {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let choices = db::query!(
        r#"SELECT r.id, u.full_name, r.from_position, r.to_position
        FROM position_promotion_requests r JOIN user_rh u ON u.id = r.user_id
        WHERE LOWER(COALESCE(u.unit_code,'roxwood')) = LOWER({unit})
        ORDER BY CASE WHEN r.status = 'pending' THEN 0 ELSE 1 END, r.id DESC"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Choice> {
        let id = r.try_get("id")?;
        let name: String = r.try_get("full_name")?;
        let from: String = r.try_get("from_position")?;
        let to: String = r.try_get("to_position")?;
        Ok(Choice {
            id,
            label: format!("REQ-{id:05} · {name} ({from} → {to})"),
            medic_id: None,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let records = db::query!(
        r#"WITH history AS (
          SELECT a.id,a.assessment_code,a.promotion_request_id,u.full_name,assessor.full_name AS assessor,
            r.from_position,r.to_position,a.clinical_score,a.training_score,a.readiness_score,a.total_score,
            a.recommendation,a.notes,a.assessed_at
          FROM specialist_promotion_assessments a JOIN position_promotion_requests r ON r.id=a.promotion_request_id
          JOIN user_rh u ON u.id=a.assessed_user_id JOIN user_rh assessor ON assessor.id=a.assessor_user_id
          WHERE LOWER(COALESCE(u.unit_code,'roxwood'))=LOWER({unit})
          UNION ALL
          SELECT -s.source_id,s.assessment_code,s.request_id,s.user_name,s.assessor,s.from_position,s.to_position,
            s.clinical,s.training,s.readiness,s.total,s.recommendation,s.notes,s.assessed_at
          FROM specialist_assessment_source_snapshots s WHERE LOWER(s.unit_code)=LOWER({unit})
            AND NOT EXISTS (SELECT 1 FROM specialist_promotion_assessments a WHERE a.assessment_code=s.assessment_code)
        ) SELECT * FROM history ORDER BY assessed_at DESC,id DESC"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Assessment> {
        Ok(Assessment {
            id: r.try_get("id")?,
            code: r.try_get("assessment_code")?,
            name: r.try_get("full_name")?,
            request: r.try_get("promotion_request_id")?,
            from_position: r.try_get("from_position")?,
            to_position: r.try_get("to_position")?,
            clinical: r.try_get("clinical_score")?,
            training: r.try_get("training_score")?,
            readiness: r.try_get("readiness_score")?,
            total: r.try_get("total_score")?,
            recommendation: r.try_get("recommendation")?,
            notes: r.try_get("notes")?,
            assessor: r.try_get("assessor")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    Ok(inertia::render(
        "SpecialistAuthorities",
        props! { mode => "assessments", choices, assessments => records },
    ))
}

pub async fn store_assessment(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<AssessmentInput>,
) -> laravel::Result<Redirect> {
    if !can_access_training(&user).await? {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let actor = user.id as i32;
    let total = form.clinical + form.training + form.readiness;
    let row = db::query!(
        r#"INSERT INTO specialist_promotion_assessments
        (assessment_code,promotion_request_id,assessed_user_id,assessor_user_id,clinical_score,training_score,
         readiness_score,total_score,recommendation,notes)
        SELECT 'SPA-' || to_char(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta','YYYYMMDD-HH24MISS') || '-' || upper(substr(md5(random()::text || clock_timestamp()::text),1,8)),r.id,r.user_id,{actor},
         {form.clinical},{form.training},{form.readiness},{total},{form.recommendation},{form.notes}
        FROM position_promotion_requests r JOIN user_rh u ON u.id = r.user_id
        WHERE r.id = {form.request_id} AND LOWER(COALESCE(u.unit_code,'roxwood')) = LOWER({unit})
        ON CONFLICT (promotion_request_id) DO UPDATE SET
          assessor_user_id=EXCLUDED.assessor_user_id, clinical_score=EXCLUDED.clinical_score,
          training_score=EXCLUDED.training_score, readiness_score=EXCLUDED.readiness_score,
          total_score=EXCLUDED.total_score, recommendation=EXCLUDED.recommendation,
          notes=EXCLUDED.notes, assessed_at=CURRENT_TIMESTAMP RETURNING id"#
    )
    .select_one()
    .await?;
    if row.is_none() {
        invalid!(request_id => "Pengajuan tidak tersedia pada unit ini.");
    }
    Ok(Redirect::to("/dashboard/specialist-assessments").with("status", "Penilaian berhasil disimpan."))
}

pub async fn authorizations(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    if !can_access_training(&user).await? {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let medics = db::query!(
        r#"SELECT id, full_name FROM user_rh WHERE is_active = 1
        AND LOWER(COALESCE(unit_code,'roxwood')) = LOWER({unit})
        ORDER BY full_name"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Choice> {
        Ok(Choice {
            id: i64::from(r.try_get::<i32>("id")?),
            label: r.try_get("full_name")?,
            medic_id: None,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let assessments = db::query!(
        r#"SELECT a.id, a.assessed_user_id, a.assessment_code, u.full_name, a.assessed_at
        FROM specialist_promotion_assessments a JOIN user_rh u ON u.id = a.assessed_user_id
        WHERE LOWER(COALESCE(u.unit_code,'roxwood')) = LOWER({unit})
        UNION ALL
        SELECT -s.source_id,u.id,s.assessment_code,u.full_name,s.assessed_at
        FROM specialist_assessment_source_snapshots s JOIN user_rh u
          ON upper(trim(u.citizen_id))=upper(trim(s.citizen_id))
          AND LOWER(COALESCE(u.unit_code,'roxwood'))=LOWER(s.unit_code)
        WHERE LOWER(s.unit_code)=LOWER({unit}) AND u.is_active=1 AND trim(s.citizen_id)<>''
          AND (SELECT count(*) FROM user_rh other WHERE upper(trim(other.citizen_id))=upper(trim(s.citizen_id))
            AND LOWER(COALESCE(other.unit_code,'roxwood'))=LOWER(s.unit_code))=1
          AND NOT EXISTS (SELECT 1 FROM specialist_promotion_assessments a WHERE a.assessment_code=s.assessment_code)
        ORDER BY assessed_at DESC"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Choice> {
        let id: i64 = r.try_get("id")?;
        let name: String = r.try_get("full_name")?;
        let code: String = r.try_get("assessment_code")?;
        Ok(Choice {
            id,
            label: format!("{code} · {name}"),
            medic_id: Some(r.try_get("assessed_user_id")?),
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let records = db::query!(
        r#"WITH history AS (
          SELECT a.id,a.authorization_code,u.full_name,a.specialty_name,a.privilege_scope,
            a.effective_date,a.expiry_date,a.status,a.assessment_id,coalesce(assessment.assessment_code,a.source_assessment_code) AS assessment_code,
            approver.full_name AS approver,a.notes
          FROM specialist_authorizations a JOIN user_rh u ON u.id=a.user_id
          LEFT JOIN user_rh approver ON approver.id=a.approved_by
          LEFT JOIN specialist_promotion_assessments assessment ON assessment.id=a.assessment_id
          WHERE LOWER(COALESCE(u.unit_code,'roxwood'))=LOWER({unit})
          UNION ALL
          SELECT -s.source_id,s.authorization_code,s.user_name,s.specialty,s.scope,s.effective,s.expiry,
            s.status,NULL::bigint,s.assessment_code,s.approver,s.notes
          FROM specialist_authorization_source_snapshots s WHERE LOWER(s.unit_code)=LOWER({unit})
            AND NOT EXISTS (SELECT 1 FROM specialist_authorizations a WHERE a.authorization_code=s.authorization_code)
        ) SELECT *,effective_date::text AS effective,expiry_date::text AS expiry
          FROM history ORDER BY effective_date DESC,id DESC"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Authorization> {
        Ok(Authorization {
            id: r.try_get("id")?,
            code: r.try_get("authorization_code")?,
            name: r.try_get("full_name")?,
            specialty: r.try_get("specialty_name")?,
            scope: r.try_get("privilege_scope")?,
            effective: r.try_get("effective")?,
            expiry: r.try_get("expiry")?,
            status: r.try_get("status")?,
            assessment: r.try_get("assessment_id")?,
            assessment_code: r.try_get("assessment_code")?,
            approver: r.try_get("approver")?,
            notes: r.try_get("notes")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    Ok(inertia::render(
        "SpecialistAuthorities",
        props! { mode => "authorizations", medics, assessments, authorizations => records },
    ))
}

pub async fn store_authorization(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<AuthorizationInput>,
) -> laravel::Result<Redirect> {
    if !can_access_training(&user).await? {
        laravel::abort!(403);
    }
    if !valid_date(&form.effective)
        || form
            .expiry
            .as_deref()
            .is_some_and(|d| !valid_date(d) || d < form.effective.as_str())
    {
        invalid!(effective => "Tanggal efektif dan berakhir tidak valid.");
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let actor = user.id as i32;
    let row = db::query!(
        r#"INSERT INTO specialist_authorizations
        (authorization_code,user_id,specialty_name,privilege_scope,effective_date,expiry_date,status,
         assessment_id,source_assessment_code,approved_by,created_by,notes)
        SELECT 'SAU-' || to_char(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta','YYYYMMDD-HH24MISS') || '-' || upper(substr(md5(random()::text || clock_timestamp()::text),1,8)),u.id,{form.specialty},{form.scope},
         {form.effective}::date,{form.expiry}::date,{form.status},
         CASE WHEN {form.assessment_id}::bigint > 0 THEN {form.assessment_id}::bigint END,
         CASE WHEN {form.assessment_id}::bigint < 0 THEN (SELECT s.assessment_code
           FROM specialist_assessment_source_snapshots s WHERE s.source_id=-{form.assessment_id}::bigint) END,
         {actor},{actor},{form.notes}
        FROM user_rh u WHERE u.id = {form.user_id} AND LOWER(COALESCE(u.unit_code,'roxwood')) = LOWER({unit})
        AND u.is_active = 1 AND ({form.expiry}::date IS NULL OR {form.expiry}::date >= {form.effective}::date)
        AND ({form.assessment_id}::bigint IS NULL OR EXISTS (SELECT 1 FROM specialist_promotion_assessments a
             WHERE a.id = {form.assessment_id} AND a.assessed_user_id = u.id)
          OR EXISTS (SELECT 1 FROM specialist_assessment_source_snapshots s
             WHERE s.source_id=-{form.assessment_id}::bigint AND {form.assessment_id}::bigint < 0
             AND trim(s.citizen_id)<>'' AND upper(trim(s.citizen_id))=upper(trim(u.citizen_id))
             AND LOWER(s.unit_code)=LOWER({unit})
             AND (SELECT count(*) FROM user_rh other WHERE upper(trim(other.citizen_id))=upper(trim(s.citizen_id))
               AND LOWER(COALESCE(other.unit_code,'roxwood'))=LOWER({unit}))=1))
        RETURNING id"#
    )
    .select_one()
    .await?;
    if row.is_none() {
        invalid!(user_id => "Tenaga medis, penilaian, atau rentang tanggal tidak sesuai.");
    }
    Ok(Redirect::to("/dashboard/specialist-authorizations").with("status", "Otorisasi berhasil disimpan."))
}

fn valid_date(value: &str) -> bool {
    let parts: Vec<_> = value.split('-').collect();
    if parts.len() != 3
        || parts[0].len() != 4
        || parts[1].len() != 2
        || parts[2].len() != 2
        || !parts.iter().all(|p| p.bytes().all(|c| c.is_ascii_digit()))
    {
        return false;
    }
    let (Ok(year), Ok(month), Ok(day)) = (
        parts[0].parse::<u32>(),
        parts[1].parse::<u32>(),
        parts[2].parse::<u32>(),
    ) else {
        return false;
    };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let max = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 0,
    };
    year > 0 && day > 0 && day <= max
}

use laravel::auth::Authenticated;
use laravel::db;
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{OrAbort, Params, Redirect, Valid};
use laravel::storage::{self, FileResponse};
use laravel::validation::invalid;
use serde::Serialize;

use crate::http::handlers::{disciplinary_indications, events::validate_date, manual_reductions, warning_letters};
use crate::models::UserRh;

pub(super) async fn can_manage_committee(user: &UserRh) -> laravel::Result<bool> {
    Ok(crate::http::middleware::dashboard_access::Access::load(user)
        .await?
        .permits("disciplinary-cases"))
}

const RECOMMENDATION_LEVELS: [(i64, &str, &str); 5] = [
    (100, "final_warning", "SP 3 - Kritis"),
    (70, "written_warning_2", "SP 2 - Peringatan Keras"),
    (40, "written_warning_1", "SP 1 - Peringatan Pertama"),
    (20, "verbal_warning", "Teguran Lisan"),
    (0, "coaching", "Pembinaan"),
];

fn recommendation_level(points: i64) -> (i64, &'static str, &'static str) {
    RECOMMENDATION_LEVELS
        .iter()
        .copied()
        .find(|(minimum, _, _)| points >= *minimum)
        .unwrap_or(RECOMMENDATION_LEVELS[4])
}

pub(super) fn recommendation(points: i64) -> &'static str {
    recommendation_level(points).1
}

pub(super) fn recommendation_label(points: i64) -> &'static str {
    recommendation_level(points).2
}

#[derive(Serialize)]
struct Choice {
    id: i64,
    name: String,
    points: Option<i32>,
    tolerance: Option<String>,
}
#[derive(Serialize)]
struct Item {
    name: String,
    points: i32,
    tolerance: String,
    notes: Option<String>,
}
#[derive(Serialize)]
struct Attachment {
    id: i64,
    name: String,
    available: bool,
}
#[derive(Serialize)]
struct Case {
    id: i64,
    code: String,
    subject: String,
    subject_id: i32,
    name: String,
    date: String,
    summary: Option<String>,
    points: i32,
    status: String,
    action: String,
    letter_status: String,
    items: Vec<Item>,
    attachments: Vec<Attachment>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct CaseInput {
    #[validate(min_value(1))]
    pub(super) subject_id: i32,
    #[validate(required, max_length(150))]
    pub(super) name: String,
    #[validate(required)]
    pub(super) date: String,
    #[validate(max_length(10000))]
    pub(super) summary: Option<String>,
    #[validate(min_items(1), max_items(30))]
    pub(super) indications: Vec<i64>,
    #[serde(default)]
    pub(super) item_notes: Vec<Option<String>>,
    #[validate(max_items(10), mimes("pdf", "jpg", "jpeg", "png", "webp"), max_kilobytes(8192))]
    pub(super) attachments: Option<Vec<UploadedFile>>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct CaseDecision {
    pub indication_id: Option<i64>,
    pub manual_points: Option<i32>,
    pub manual_tolerance: Option<String>,
    #[validate(max_length(5000))]
    pub decision_notes: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyReview {
    action: String,
    id: Option<i64>,
    case_id: Option<i64>,
    subject_user_id: Option<i32>,
    case_name: Option<String>,
    case_date: Option<String>,
    summary: Option<String>,
    #[serde(default)]
    indication_id: serde_json::Value,
    #[serde(default)]
    item_notes: Vec<Option<String>>,
    manual_points: Option<i32>,
    manual_tolerance: Option<String>,
    decision_notes: Option<String>,
    status: Option<String>,
    name: Option<String>,
    description: Option<String>,
    default_points: Option<i32>,
    tolerance_type: Option<String>,
    is_active: Option<String>,
    related_case_id: Option<i64>,
    reduction_type: Option<String>,
    activity_date: Option<String>,
    notes: Option<String>,
    letter_type: Option<String>,
    issued_date: Option<String>,
    effective_date: Option<String>,
    title: Option<String>,
    body_notes: Option<String>,
    #[validate(max_items(10), mimes("pdf", "jpg", "jpeg", "png", "webp"), max_kilobytes(8192))]
    attachments: Option<Vec<UploadedFile>>,
}

fn indication_ids(value: serde_json::Value) -> Vec<i64> {
    fn id(value: &serde_json::Value) -> Option<i64> {
        value
            .as_i64()
            .or_else(|| value.as_str()?.parse().ok())
            .filter(|id| *id > 0)
    }
    match value {
        serde_json::Value::Array(values) => values.iter().filter_map(id).collect(),
        value => id(&value).into_iter().collect(),
    }
}

#[laravel::input]
#[validate(authenticated)]
pub struct CaseStatus {
    #[validate(required, one_of("open", "reviewed", "escalated", "closed"))]
    status: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct CasePointsAdjustment {
    #[validate(min_value(0), max_value(1000))]
    points: i32,
    #[validate(required, max_length(2000))]
    notes: String,
}

pub async fn decision(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i64>,
    Valid(form): Valid<CaseDecision>,
) -> laravel::Result<Redirect> {
    assign_decision(&user, id, form).await
}

pub async fn status(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i64>,
    Valid(form): Valid<CaseStatus>,
) -> laravel::Result<Redirect> {
    change_status(&user, id, &form.status).await
}

pub async fn adjust_points(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i64>,
    Valid(form): Valid<CasePointsAdjustment>,
) -> laravel::Result<Redirect> {
    if !can_manage_committee(&user).await? {
        laravel::abort!(403);
    }
    let notes = form.notes.trim();
    if notes.is_empty() {
        invalid!(notes => "Catatan perubahan wajib diisi.");
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let old = db::transaction(async |tx| {
        let row = db::query!(
            tx,
            r#"SELECT c.subject_user_id,
            c.total_points + coalesce((SELECT sum(a.new_points-a.old_points)
                FROM disciplinary_case_point_adjustments a WHERE a.case_id=c.id),0) AS current_points
            FROM disciplinary_cases c JOIN user_rh u ON u.id=c.subject_user_id
            WHERE c.id={id} AND lower(coalesce(u.unit_code,'roxwood'))=lower({unit})
            FOR UPDATE OF c"#
        )
        .select_one()
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let subject: i32 = row.try_get("subject_user_id")?;
        let current: i32 = row.try_get("current_points")?;
        if current == form.points {
            return Ok(Some((current, true)));
        }
        db::query!(
            tx,
            r#"INSERT INTO disciplinary_case_point_adjustments
            (case_id,subject_user_id,old_points,new_points,notes,created_by)
            VALUES ({id},{subject},{current},{form.points},{notes},{user.id})"#
        )
        .statement()
        .await?;
        Ok(Some((current, false)))
    })
    .await?;
    let Some((_, unchanged)) = old else {
        laravel::abort!(404);
    };
    if unchanged {
        invalid!(points => "Nilai baru sama dengan nilai saat ini.");
    }
    Ok(
        Redirect::to("/dashboard/disciplinary-cases")
            .with("status", "Nilai poin diperbarui dan dicatat dalam riwayat."),
    )
}

pub async fn legacy_review(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyReview>,
) -> laravel::Result<Redirect> {
    if !can_manage_committee(&user).await? {
        laravel::abort!(403);
    }
    let positive = |id: Option<i64>| id.filter(|v| *v > 0);
    let indication_ids = indication_ids(form.indication_id);
    match form.action.as_str() {
        "assign_validation_case_decision" => {
            let Some(id) = positive(form.case_id) else {
                laravel::abort!(400);
            };
            assign_decision(
                &user,
                id,
                CaseDecision {
                    indication_id: indication_ids.first().copied(),
                    manual_points: form.manual_points,
                    manual_tolerance: form.manual_tolerance,
                    decision_notes: form.decision_notes,
                },
            )
            .await
        }
        "update_case_status" => {
            let Some(id) = positive(form.case_id) else {
                laravel::abort!(400);
            };
            change_status(&user, id, form.status.as_deref().unwrap_or("open")).await
        }
        "save_indication" => {
            let name = form.name.unwrap_or_default();
            let points = form.default_points.unwrap_or_default();
            let tolerance = form.tolerance_type.unwrap_or_else(|| "tolerable".into());
            if name.trim().is_empty()
                || name.chars().count() > 150
                || !(0..=10000).contains(&points)
                || !matches!(tolerance.as_str(), "tolerable" | "non_tolerable")
                || form.description.as_ref().is_some_and(|s| s.chars().count() > 10000)
            {
                invalid!(name => "Data indikasi tidak valid.");
            }
            disciplinary_indications::save(
                &user,
                positive(form.id),
                disciplinary_indications::IndicationInput {
                    name,
                    points,
                    tolerance,
                    description: form.description,
                    active: form.is_active.is_some_and(|v| v != "0" && v != "false"),
                },
            )
            .await
        }
        "delete_indication" => {
            let Some(id) = positive(form.id) else {
                laravel::abort!(400);
            };
            disciplinary_indications::remove(&user, id).await
        }
        "create_case" => {
            let name = form.case_name.unwrap_or_default();
            let date = form.case_date.unwrap_or_default();
            let subject = form.subject_user_id.unwrap_or_default();
            if subject <= 0
                || name.trim().is_empty()
                || name.chars().count() > 150
                || indication_ids.is_empty()
                || indication_ids.len() > 30
                || form.summary.as_ref().is_some_and(|s| s.chars().count() > 10000)
            {
                invalid!(name => "Data kasus tidak lengkap atau tidak valid.");
            }
            save_case(
                &user,
                CaseInput {
                    subject_id: subject,
                    name,
                    date,
                    summary: form.summary,
                    indications: indication_ids,
                    item_notes: form.item_notes,
                    attachments: form.attachments,
                },
            )
            .await
        }
        "delete_case" => {
            let Some(id) = positive(form.id) else {
                laravel::abort!(400);
            };
            remove_case(&user, id).await
        }
        "save_point_reduction" => {
            let subject = form.subject_user_id.unwrap_or_default();
            let kind = form.reduction_type.unwrap_or_default();
            if subject <= 0
                || !matches!(
                    kind.as_str(),
                    "social_service" | "assistant_minor" | "assistant_major" | "dpjp_minor" | "dpjp_major"
                )
                || form.notes.as_ref().is_some_and(|s| s.chars().count() > 5000)
            {
                invalid!(subject => "Data pengurangan tidak valid.");
            }
            manual_reductions::save(
                &user,
                manual_reductions::ReductionInput {
                    subject_id: subject,
                    kind,
                    date: form.activity_date.unwrap_or_default(),
                    case_id: positive(form.related_case_id),
                    notes: form.notes,
                },
            )
            .await
        }
        "delete_point_reduction" => {
            let Some(id) = positive(form.id) else {
                laravel::abort!(400);
            };
            manual_reductions::remove(&user, id).await
        }
        "create_warning_letter" | "update_warning_letter" => {
            let Some(case_id) = positive(form.case_id) else {
                laravel::abort!(400);
            };
            let id = if form.action == "update_warning_letter" {
                let Some(id) = positive(form.id) else {
                    laravel::abort!(400);
                };
                Some(id)
            } else {
                None
            };
            let kind = form.letter_type.unwrap_or_default();
            let title = form.title.unwrap_or_default();
            if !matches!(
                kind.as_str(),
                "verbal_warning" | "written_warning_1" | "written_warning_2" | "final_warning" | "termination_review"
            ) || title.trim().is_empty()
                || title.chars().count() > 200
                || form.body_notes.as_ref().is_some_and(|s| s.chars().count() > 10000)
            {
                invalid!(title => "Data surat tidak valid.");
            }
            warning_letters::save(
                &user,
                id,
                warning_letters::LetterInput {
                    case_id,
                    kind,
                    issued: form.issued_date.unwrap_or_default(),
                    effective: form.effective_date.filter(|s| !s.is_empty()),
                    title,
                    notes: form.body_notes,
                    attachments: form.attachments,
                },
            )
            .await
        }
        "delete_warning_letter" => {
            let Some(id) = positive(form.id) else {
                laravel::abort!(400);
            };
            warning_letters::remove(&user, id).await
        }
        _ => {
            laravel::abort!(400);
        }
    }
}

async fn change_status(user: &UserRh, id: i64, status: &str) -> laravel::Result<Redirect> {
    if !can_manage_committee(user).await? {
        laravel::abort!(403);
    }
    if !matches!(status, "open" | "reviewed" | "escalated" | "closed") {
        invalid!(status => "Status kasus tidak valid.");
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let row = db::query!(
        r#"UPDATE disciplinary_cases c SET status={status},reviewed_by={user.id}::bigint,
      reviewed_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' FROM user_rh u
      WHERE c.id={id} AND u.id=c.subject_user_id AND lower(coalesce(u.unit_code,'roxwood'))=lower({unit})
      RETURNING c.id"#
    )
    .select_one()
    .await?;
    if row.is_none() {
        laravel::abort!(404);
    }
    Ok(Redirect::to("/dashboard/disciplinary-cases").with("status", "Status kasus berhasil diperbarui."))
}

async fn assign_decision(user: &UserRh, id: i64, form: CaseDecision) -> laravel::Result<Redirect> {
    if !can_manage_committee(user).await? {
        laravel::abort!(403);
    }
    if form.decision_notes.as_ref().is_some_and(|s| s.chars().count() > 5000) {
        invalid!(decision_notes => "Catatan maksimal 5000 karakter.");
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let result = db::transaction(async |tx| {
        let case = db::query!(tx, r#"SELECT c.id FROM disciplinary_cases c JOIN user_rh u ON u.id=c.subject_user_id
          WHERE c.id={id} AND c.status='open' AND c.total_points=0
          AND lower(coalesce(u.unit_code,'roxwood'))=lower({unit})
          AND NOT EXISTS (SELECT 1 FROM disciplinary_case_items i WHERE i.case_id=c.id) FOR UPDATE OF c"#)
          .select_one().await?;
        if case.is_none() { return Ok(false); }
        let indication = form.indication_id.filter(|id| *id > 0);
        let (name, points, tolerance) = if let Some(indication) = indication {
            let row = db::query!(tx, "SELECT name,default_points,tolerance_type FROM disciplinary_indications WHERE id={indication} AND is_active=1 FOR SHARE")
                .select_one().await?;
            let Some(row) = row else { return Ok(false); };
            (row.try_get::<String>("name")?, row.try_get::<i32>("default_points")?, row.try_get::<String>("tolerance_type")?)
        } else {
            let points = form.manual_points.unwrap_or_default();
            let tolerance = form.manual_tolerance.as_deref().unwrap_or("tolerable");
            if !(1..=1000).contains(&points) || !matches!(tolerance, "tolerable" | "non_tolerable") { return Ok(false); }
            ("Penetapan manual Komdis".into(), points, tolerance.to_owned())
        };
        let tolerable = i32::from(tolerance == "tolerable");
        let non_tolerable = i32::from(tolerance == "non_tolerable");
        let action = recommendation(i64::from(points));
        let letter = if matches!(action, "coaching" | "verbal_warning") { "not_needed" } else { "pending" };
        db::query!(tx, r#"INSERT INTO disciplinary_case_items
          (case_id,indication_id,indication_name_snapshot,points_snapshot,tolerance_type_snapshot,notes)
          VALUES ({id},{indication},{name},{points},{tolerance},{form.decision_notes})"#).statement().await?;
        db::query!(tx, r#"UPDATE disciplinary_cases SET total_points={points},tolerable_count={tolerable},
          non_tolerable_count={non_tolerable},tolerance_summary={tolerance},recommended_action={action},
          letter_status={letter},status='reviewed',reviewed_by={user.id}::bigint,reviewed_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
          WHERE id={id}"#).statement().await?;
        let subject: i32 = db::query!(tx, "SELECT subject_user_id FROM disciplinary_cases WHERE id={id}")
            .select_one().await?.expect("locked case").try_get("subject_user_id")?;
        crate::actions::medical_reductions::backfill_for_subject(tx, subject).await?;
        Ok(true)
    }).await?;
    if !result {
        invalid!(indication_id => "Kasus atau penetapan tidak valid, atau sudah diproses.");
    }
    Ok(Redirect::to("/dashboard/disciplinary-cases").with("status", "Penetapan Komdis berhasil disimpan."))
}

pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    if !can_manage_committee(&user).await? {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let subjects = db::query!(
        r#"SELECT id,full_name FROM user_rh WHERE is_active = 1
        AND LOWER(COALESCE(unit_code,'roxwood')) = LOWER({unit})
        AND position IN ('trainee','paramedic','co_asst','general_practitioner','specialist')
        ORDER BY full_name"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Choice> {
        Ok(Choice {
            id: i64::from(r.try_get::<i32>("id")?),
            name: r.try_get("full_name")?,
            points: None,
            tolerance: None,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let indications = db::query!(
        "SELECT id,name,default_points,tolerance_type FROM disciplinary_indications WHERE is_active = 1 ORDER BY name"
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Choice> {
        Ok(Choice {
            id: r.try_get("id")?,
            name: r.try_get("name")?,
            points: Some(r.try_get("default_points")?),
            tolerance: r.try_get("tolerance_type")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let mut cases = db::query!(
        r#"SELECT c.*,u.full_name,c.case_date::text AS date,
        c.total_points + coalesce((SELECT sum(a.new_points-a.old_points)
            FROM disciplinary_case_point_adjustments a WHERE a.case_id=c.id),0) AS effective_points
        FROM disciplinary_cases c
        JOIN user_rh u ON u.id = c.subject_user_id WHERE LOWER(COALESCE(u.unit_code,'roxwood')) = LOWER({unit})
        ORDER BY c.case_date DESC,c.id DESC LIMIT 1000"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Case> {
        Ok(Case {
            id: r.try_get("id")?,
            code: r.try_get("case_code")?,
            subject: r.try_get("full_name")?,
            subject_id: r.try_get("subject_user_id")?,
            name: r.try_get("case_name")?,
            date: r.try_get("date")?,
            summary: r.try_get("summary")?,
            points: r.try_get("effective_points")?,
            status: r.try_get("status")?,
            action: r.try_get("recommended_action")?,
            letter_status: r.try_get("letter_status")?,
            items: Vec::new(),
            attachments: Vec::new(),
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let items = db::query!(
        r#"SELECT i.* FROM disciplinary_case_items i JOIN disciplinary_cases c ON c.id = i.case_id
        JOIN user_rh u ON u.id = c.subject_user_id WHERE LOWER(COALESCE(u.unit_code,'roxwood')) = LOWER({unit})
        ORDER BY i.id"#
    )
    .select()
    .await?;
    for item in items {
        let case_id: i64 = item.try_get("case_id")?;
        if let Some(case) = cases.iter_mut().find(|c| c.id == case_id) {
            case.items.push(Item {
                name: item.try_get("indication_name_snapshot")?,
                points: item.try_get("points_snapshot")?,
                tolerance: item.try_get("tolerance_type_snapshot")?,
                notes: item.try_get("notes")?,
            });
        }
    }
    let files = db::query!(
        r#"SELECT a.id,a.case_id,a.file_name,a.file_path FROM disciplinary_case_attachments a
        JOIN disciplinary_cases c ON c.id = a.case_id JOIN user_rh u ON u.id = c.subject_user_id
        WHERE LOWER(COALESCE(u.unit_code,'roxwood')) = LOWER({unit}) ORDER BY a.id"#
    )
    .select()
    .await?;
    for file in files {
        let case_id: i64 = file.try_get("case_id")?;
        let path: String = file.try_get("file_path")?;
        if let Some(case) = cases.iter_mut().find(|c| c.id == case_id) {
            case.attachments.push(Attachment {
                id: file.try_get("id")?,
                name: file.try_get("file_name")?,
                available: (path.starts_with("disciplinary-cases/") || path.starts_with("storage/disciplinary/cases/"))
                    && !path.contains(".."),
            });
        }
    }
    let reductions = manual_reductions::list(&unit).await?;
    let ledger = db::query!(r#"SELECT u.id AS member,u.full_name,e.created_at::date::text AS recorded,e.day::text AS event_day,e.label,e.code,e.delta,e.notes
        FROM (
            SELECT subject_user_id,case_date AS day,created_at,id,case_name AS label,case_code AS code,total_points AS delta,summary AS notes,0 AS kind
            FROM disciplinary_cases WHERE total_points <> 0
            UNION ALL
            SELECT r.subject_user_id,r.activity_date,r.created_at,r.id,r.reduction_type,c.case_code,-r.reduction_points,r.notes,1
            FROM disciplinary_point_reductions r LEFT JOIN disciplinary_cases c
              ON c.id=r.related_case_id AND c.subject_user_id=r.subject_user_id
            WHERE r.reduction_points <> 0
            UNION ALL
            SELECT a.subject_user_id,c.case_date,a.created_at,a.id,
              'Koreksi nilai kasus ' || c.case_name,c.case_code,a.new_points-a.old_points,a.notes,2
            FROM disciplinary_case_point_adjustments a JOIN disciplinary_cases c ON c.id=a.case_id
            WHERE a.old_points <> a.new_points
        ) e JOIN user_rh u ON u.id=e.subject_user_id
        WHERE lower(coalesce(u.unit_code,'roxwood'))=lower({unit})
        ORDER BY e.created_at,e.kind,e.id"#).select().await?
        .into_iter().map(|row| -> laravel::Result<serde_json::Value> {
            Ok(serde_json::json!({
                "member":row.try_get::<i32>("member")?, "name":row.try_get::<String>("full_name")?,
                "recorded":row.try_get::<String>("recorded")?, "date":row.try_get::<String>("event_day")?, "label":row.try_get::<String>("label")?,
                "code":row.try_get::<Option<String>>("code")?, "delta":row.try_get::<i32>("delta")?,
                "notes":row.try_get::<Option<String>>("notes")?
            }))
        }).collect::<laravel::Result<Vec<_>>>()?;
    Ok(inertia::render(
        "DisciplinaryCases",
        props! { subjects, indications, cases, reductions, ledger, recommendation_levels => RECOMMENDATION_LEVELS },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<CaseInput>,
) -> laravel::Result<Redirect> {
    save_case(&user, form).await
}

async fn save_case(user: &UserRh, form: CaseInput) -> laravel::Result<Redirect> {
    if !can_manage_committee(user).await? {
        laravel::abort!(403);
    }
    validate_date(&form.date)?;
    if form.item_notes.len() > form.indications.len() || form.item_notes.iter().flatten().any(|note| note.chars().count() > 5000)
    {
        invalid!(item_notes => "Catatan tiap indikasi maksimal 5000 karakter.");
    }
    let mut ids = form.indications.clone();
    ids.sort_unstable();
    ids.dedup();
    if ids.len() != form.indications.len() {
        invalid!(indications => "Indikasi tidak boleh dipilih dua kali.");
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let actor = user.id as i32;
    let result = db::transaction(async |tx| {
        let subject = db::query!(tx, r#"SELECT id FROM user_rh WHERE id = {form.subject_id} AND is_active = 1
            AND LOWER(COALESCE(unit_code,'roxwood')) = LOWER({unit})
            AND position IN ('trainee','paramedic','co_asst','general_practitioner','specialist') FOR UPDATE"#)
            .select_one().await?;
        if subject.is_none() { return Ok(None); }
        let mut snapshots = Vec::new();
        let mut points = 0i32;
        let mut tolerable = 0i32;
        let mut non_tolerable = 0i32;
        for id in ids {
            let note = form.indications.iter().position(|v| *v == id)
                .and_then(|i| form.item_notes.get(i))
                .and_then(Option::as_deref)
                .map(str::trim)
                .filter(|n| !n.is_empty());
            let row = db::query!(tx, "SELECT name,default_points,tolerance_type FROM disciplinary_indications WHERE id = {id} AND is_active = 1 FOR SHARE")
                .select_one().await?;
            let Some(row) = row else { return Ok(None); };
            let name: String = row.try_get("name")?;
            let value: i32 = row.try_get("default_points")?;
            let tolerance: String = row.try_get("tolerance_type")?;
            points = points.saturating_add(value.max(0));
            if tolerance == "non_tolerable" { non_tolerable += 1; } else { tolerable += 1; }
            snapshots.push((id,name,value,tolerance,note));
        }
        let previous = db::query!(tx, r#"SELECT COALESCE((SELECT SUM(total_points) FROM disciplinary_cases
            WHERE subject_user_id = {form.subject_id}),0)
            + COALESCE((SELECT SUM(new_points-old_points) FROM disciplinary_case_point_adjustments
                WHERE subject_user_id = {form.subject_id}),0)
            - COALESCE((SELECT SUM(reduction_points) FROM disciplinary_point_reductions
                WHERE subject_user_id = {form.subject_id}),0) AS active"#)
            .select_one().await?.expect("aggregate");
        let previous: i64 = previous.try_get("active")?;
        let active = previous.saturating_add(i64::from(points));
        let action = recommendation(active);
        let tolerance = if non_tolerable == 0 { "tolerable" } else if tolerable == 0 { "non_tolerable" } else { "mixed" };
        let letter = if matches!(action, "coaching" | "verbal_warning") { "not_needed" } else { "pending" };
        let row = db::query!(tx, r#"INSERT INTO disciplinary_cases
            (case_code,subject_user_id,case_name,case_date,summary,total_points,tolerable_count,non_tolerable_count,
              tolerance_summary,recommended_action,letter_status,created_by)
            VALUES ('DC-' || md5(random()::text || clock_timestamp()::text),{form.subject_id},{form.name},
              {form.date}::date,{form.summary},{points},{tolerable},{non_tolerable},{tolerance},{action},{letter},{actor})
            RETURNING id"#).select_one().await?.expect("inserted case");
        let case_id: i64 = row.try_get("id")?;
        for (id,name,value,tolerance,note) in snapshots {
            db::query!(tx, r#"INSERT INTO disciplinary_case_items
                (case_id,indication_id,indication_name_snapshot,points_snapshot,tolerance_type_snapshot,notes)
                VALUES ({case_id},{id},{name},{value},{tolerance},{note})"#).statement().await?;
        }
        crate::actions::medical_reductions::backfill_for_subject(tx, form.subject_id).await?;
        Ok(Some(case_id))
    }).await?;
    let Some(case_id) = result else {
        invalid!(subject_id => "Medis atau indikasi tidak tersedia.");
    };
    for file in form.attachments.unwrap_or_default() {
        let name = file.client_name().chars().take(255).collect::<String>();
        let path = file.store("disciplinary-cases").disk("local").await?;
        db::query!("INSERT INTO disciplinary_case_attachments (case_id,file_name,file_path,extraction_status) VALUES ({case_id},{name},{path},'pending')")
            .statement().await?;
    }
    Ok(Redirect::to("/dashboard/disciplinary-cases").with("status", "Kasus Komdis berhasil dicatat."))
}

pub async fn destroy(Authenticated(user): Authenticated<UserRh>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    remove_case(&user, id).await
}

async fn remove_case(user: &UserRh, id: i64) -> laravel::Result<Redirect> {
    if !can_manage_committee(user).await? {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let paths = db::transaction(async |tx| {
        let case = db::query!(
            tx,
            r#"SELECT c.id FROM disciplinary_cases c JOIN user_rh u ON u.id = c.subject_user_id
            WHERE c.id = {id} AND LOWER(COALESCE(u.unit_code,'roxwood')) = LOWER({unit}) FOR UPDATE OF c"#
        )
        .select_one()
        .await?;
        if case.is_none() {
            return Ok(None);
        }
        let mut paths = Vec::<String>::new();
        let files = db::query!(
            tx,
            "DELETE FROM disciplinary_case_attachments WHERE case_id = {id} RETURNING file_path"
        )
        .select()
        .await?;
        for file in files {
            paths.push(file.try_get("file_path")?);
        }
        let files = db::query!(
            tx,
            r#"DELETE FROM disciplinary_warning_letter_attachments WHERE warning_letter_id IN
            (SELECT id FROM disciplinary_warning_letters WHERE case_id = {id}) RETURNING file_path"#
        )
        .select()
        .await?;
        for file in files {
            paths.push(file.try_get("file_path")?);
        }
        db::query!(tx, "DELETE FROM disciplinary_warning_letters WHERE case_id = {id}")
            .statement()
            .await?;
        db::query!(tx, "DELETE FROM disciplinary_case_items WHERE case_id = {id}")
            .statement()
            .await?;
        db::query!(tx, "DELETE FROM disciplinary_cases WHERE id = {id}")
            .statement()
            .await?;
        Ok(Some(paths))
    })
    .await?;
    let Some(paths) = paths else {
        laravel::abort!(404);
    };
    for path in paths.into_iter().filter(|p| {
        (p.starts_with("disciplinary-cases/") || p.starts_with("disciplinary-letters/")) && !p.contains("..")
    }) {
        storage::disk("local")?.delete(&path).await?;
    }
    Ok(Redirect::to("/dashboard/disciplinary-cases").with("status", "Kasus berhasil dihapus."))
}

pub async fn attachment(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i64>,
) -> laravel::Result<FileResponse> {
    if !can_manage_committee(&user).await? {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let row = db::query!(r#"SELECT a.file_path FROM disciplinary_case_attachments a JOIN disciplinary_cases c ON c.id = a.case_id
        JOIN user_rh u ON u.id = c.subject_user_id WHERE a.id = {id} AND LOWER(COALESCE(u.unit_code,'roxwood')) = LOWER({unit})"#)
        .select_one().await?.or_abort(404)?;
    let path: String = row.try_get("file_path")?;
    let path = Some(path)
        .filter(|p| {
            (p.starts_with("disciplinary-cases/") || p.starts_with("storage/disciplinary/cases/")) && !p.contains("..")
        })
        .or_abort(404)?;
    storage::response(&path)
}

use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Json, OrAbort, Params};
use laravel::storage::{self, FileResponse};
use serde::Serialize;

use crate::models::UserRh;

#[derive(Serialize)]
struct Indication {
    code: String,
    name: String,
    description: Option<String>,
    points: i32,
    tolerance: String,
}

#[derive(Serialize)]
struct CaseItem {
    name: String,
    points: i32,
    tolerance: String,
    notes: Option<String>,
    description: Option<String>,
}

#[derive(Serialize)]
struct Attachment {
    id: i64,
    name: Option<String>,
    available: bool,
}

#[derive(Serialize)]
struct Case {
    id: i64,
    code: String,
    name: String,
    date: String,
    summary: Option<String>,
    status: String,
    points: i32,
    creator: String,
    tolerable_count: i32,
    non_tolerable_count: i32,
    tolerance: Option<String>,
    letter_status: Option<String>,
    items: Vec<CaseItem>,
    attachments: Vec<Attachment>,
}

#[derive(Serialize)]
struct Reduction {
    kind: String,
    points: i32,
    date: String,
    created: String,
    notes: Option<String>,
    medical_record_id: Option<i32>,
    creator: String,
    case_code: Option<String>,
    case_name: Option<String>,
}

#[derive(Serialize)]
struct Letter {
    id: i64,
    code: String,
    kind: String,
    title: String,
    issued: String,
    effective: Option<String>,
    notes: Option<String>,
    creator: String,
    case_code: String,
    case_name: String,
    attachments: Vec<Attachment>,
}

fn safe_path(path: &str, prefix: &str) -> bool {
    (path.starts_with(prefix)
        || (prefix == "disciplinary-cases/" && path.starts_with("storage/disciplinary/cases/"))
        || (prefix == "disciplinary-letters/" && path.starts_with("storage/disciplinary/warning_letters/")))
        && !path.contains('\\')
        && !path
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
}

pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    let user_id = user.id as i32;
    let indications = db::query!(
        r#"SELECT code,name,description,default_points,tolerance_type FROM disciplinary_indications
        WHERE is_active=1 ORDER BY default_points DESC,name"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Indication> {
        Ok(Indication {
            code: r.try_get("code")?,
            name: r.try_get("name")?,
            description: r.try_get("description")?,
            points: r.try_get("default_points")?,
            tolerance: r.try_get("tolerance_type")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let mut cases = db::query!(
        r#"SELECT c.id,c.case_code,c.case_name,c.case_date::text AS date,c.summary,c.status,c.total_points,
        c.tolerable_count,c.non_tolerable_count,c.tolerance_summary,c.letter_status,u.full_name AS creator
        FROM disciplinary_cases c JOIN user_rh u ON u.id=c.created_by WHERE c.subject_user_id={user_id}
        ORDER BY c.case_date DESC,c.id DESC LIMIT 500"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Case> {
        Ok(Case {
            id: r.try_get("id")?,
            code: r.try_get("case_code")?,
            name: r.try_get("case_name")?,
            date: r.try_get("date")?,
            summary: r.try_get("summary")?,
            status: r.try_get("status")?,
            points: r.try_get("total_points")?,
            creator: r.try_get("creator")?,
            tolerable_count: r.try_get("tolerable_count")?,
            non_tolerable_count: r.try_get("non_tolerable_count")?,
            tolerance: r.try_get("tolerance_summary")?,
            letter_status: r.try_get("letter_status")?,
            items: Vec::new(),
            attachments: Vec::new(),
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let items = db::query!(
        r#"SELECT i.case_id,i.indication_name_snapshot,i.points_snapshot,i.tolerance_type_snapshot,i.notes,d.description
        FROM disciplinary_case_items i JOIN disciplinary_cases c ON c.id=i.case_id
        LEFT JOIN disciplinary_indications d ON d.id=i.indication_id WHERE c.subject_user_id={user_id} ORDER BY i.id"#
    )
    .select()
    .await?;
    for item in items {
        let case_id: i64 = item.try_get("case_id")?;
        if let Some(case) = cases.iter_mut().find(|case| case.id == case_id) {
            case.items.push(CaseItem {
                name: item.try_get("indication_name_snapshot")?,
                points: item.try_get("points_snapshot")?,
                tolerance: item.try_get("tolerance_type_snapshot")?,
                notes: item.try_get("notes")?,
                description: item.try_get("description")?,
            });
        }
    }
    let files = db::query!("SELECT a.id,a.case_id,a.file_name,a.file_path FROM disciplinary_case_attachments a JOIN disciplinary_cases c ON c.id=a.case_id WHERE c.subject_user_id={user_id} ORDER BY a.id")
        .select().await?;
    for file in files {
        let case_id: i64 = file.try_get("case_id")?;
        let path: String = file.try_get("file_path")?;
        if let Some(case) = cases.iter_mut().find(|case| case.id == case_id) {
            case.attachments.push(Attachment {
                id: file.try_get("id")?,
                name: file.try_get("file_name")?,
                available: safe_path(&path, "disciplinary-cases/"),
            });
        }
    }
    let reductions = db::query!(
        r#"SELECT r.reduction_type,r.reduction_points,r.activity_date::text AS date,r.created_at::text AS created,
        r.notes,r.medical_record_id,u.full_name AS creator,c.case_code,c.case_name
        FROM disciplinary_point_reductions r JOIN user_rh u ON u.id=r.created_by
        LEFT JOIN disciplinary_cases c ON c.id=r.related_case_id
        WHERE r.subject_user_id={user_id} ORDER BY r.activity_date DESC,r.id DESC LIMIT 500"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Reduction> {
        Ok(Reduction {
            kind: r.try_get("reduction_type")?,
            points: r.try_get("reduction_points")?,
            date: r.try_get("date")?,
            created: r.try_get("created")?,
            notes: r.try_get("notes")?,
            medical_record_id: r.try_get("medical_record_id")?,
            creator: r.try_get("creator")?,
            case_code: r.try_get("case_code")?,
            case_name: r.try_get("case_name")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let mut letters = db::query!(
        r#"SELECT l.id,l.letter_code,l.letter_type,l.title,l.issued_date::text AS issued,
        l.effective_date::text AS effective,l.body_notes,u.full_name AS creator,c.case_code,c.case_name
        FROM disciplinary_warning_letters l JOIN user_rh u ON u.id=l.created_by
        JOIN disciplinary_cases c ON c.id=l.case_id WHERE l.subject_user_id={user_id}
        ORDER BY l.issued_date DESC,l.id DESC LIMIT 500"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Letter> {
        Ok(Letter {
            id: r.try_get("id")?,
            code: r.try_get("letter_code")?,
            kind: r.try_get("letter_type")?,
            title: r.try_get("title")?,
            issued: r.try_get("issued")?,
            effective: r.try_get("effective")?,
            notes: r.try_get("body_notes")?,
            creator: r.try_get("creator")?,
            case_code: r.try_get("case_code")?,
            case_name: r.try_get("case_name")?,
            attachments: Vec::new(),
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let files = db::query!("SELECT a.id,a.warning_letter_id,a.file_name,a.file_path FROM disciplinary_warning_letter_attachments a JOIN disciplinary_warning_letters l ON l.id=a.warning_letter_id WHERE l.subject_user_id={user_id} ORDER BY a.id")
        .select().await?;
    for file in files {
        let letter_id: i64 = file.try_get("warning_letter_id")?;
        let path: String = file.try_get("file_path")?;
        if let Some(letter) = letters.iter_mut().find(|letter| letter.id == letter_id) {
            letter.attachments.push(Attachment {
                id: file.try_get("id")?,
                name: file.try_get("file_name")?,
                available: safe_path(&path, "disciplinary-letters/"),
            });
        }
    }
    let total_points: i32 = cases.iter().map(|c| c.points).sum();
    let reduced_points: i32 = reductions.iter().map(|r| r.points).sum();
    let active_points = (total_points - reduced_points).max(0);
    let recommendation = crate::http::handlers::disciplinary_cases::recommendation_label(i64::from(active_points));
    let name = user.full_name;
    Ok(inertia::render(
        "DisciplinaryMonitor",
        props! { name, indications, cases, reductions, letters, total_points, reduced_points, active_points, recommendation },
    ))
}

pub async fn attachment(
    Authenticated(user): Authenticated<UserRh>,
    Params((kind, id)): Params<(String, i64)>,
) -> laravel::Result<FileResponse> {
    let user_id = user.id as i32;
    let (row,prefix) = match kind.as_str() {
        "case" => (db::query!("SELECT a.file_path FROM disciplinary_case_attachments a JOIN disciplinary_cases c ON c.id=a.case_id WHERE a.id={id} AND c.subject_user_id={user_id}").select_one().await?, "disciplinary-cases/"),
        "letter" => (db::query!("SELECT a.file_path FROM disciplinary_warning_letter_attachments a JOIN disciplinary_warning_letters l ON l.id=a.warning_letter_id WHERE a.id={id} AND l.subject_user_id={user_id}").select_one().await?, "disciplinary-letters/"),
        _ => { laravel::abort!(404); }
    };
    let path: String = row.or_abort(404)?.try_get("file_path")?;
    let path = Some(path).filter(|path| safe_path(path, prefix)).or_abort(404)?;
    storage::response(&path)
}

async fn preview_attachment(user: &UserRh, kind: &str, id: i64) -> laravel::Result<(String, String)> {
    let user_id = user.id as i32;
    let division: String = db::query!("SELECT coalesce(division,'') AS division FROM user_rh WHERE id={user_id}")
        .select_one()
        .await?
        .or_abort(403)?
        .try_get("division")?;
    let committee = crate::http::middleware::normalize_division(&division) == "disciplinary committee";
    let managed = kind.starts_with("managed-");
    if managed
        && !crate::http::middleware::dashboard_access::Access::new(user, &division, "").permits("disciplinary-cases")
    {
        laravel::abort!(403);
    }
    let unit = user.unit_code.as_deref().unwrap_or("roxwood");
    let (row, prefix) = match kind {
        "case" | "managed-case" => (
            db::query!("SELECT a.file_path,a.file_name FROM disciplinary_case_attachments a JOIN disciplinary_cases c ON c.id=a.case_id JOIN user_rh u ON u.id=c.subject_user_id WHERE a.id={id} AND ((NOT {managed} AND ({committee} OR c.subject_user_id={user_id})) OR ({managed} AND lower(coalesce(u.unit_code,'roxwood'))=lower({unit})))")
                .select_one().await?,
            "disciplinary-cases/",
        ),
        "letter" | "managed-letter" => (
            db::query!("SELECT a.file_path,a.file_name FROM disciplinary_warning_letter_attachments a JOIN disciplinary_warning_letters l ON l.id=a.warning_letter_id JOIN user_rh u ON u.id=l.subject_user_id WHERE a.id={id} AND ((NOT {managed} AND ({committee} OR l.subject_user_id={user_id})) OR ({managed} AND lower(coalesce(u.unit_code,'roxwood'))=lower({unit})))")
                .select_one().await?,
            "disciplinary-letters/",
        ),
        _ => { laravel::abort!(404); }
    };
    let row = row.or_abort(404)?;
    let path: String = row.try_get("file_path")?;
    if !safe_path(&path, prefix) || !storage::exists(&path).await? {
        laravel::abort!(404);
    }
    let name = row
        .try_get::<Option<String>>("file_name")?
        .unwrap_or_else(|| path.clone());
    Ok((path, name))
}

pub async fn preview(
    Authenticated(user): Authenticated<UserRh>,
    Params((kind, id)): Params<(String, i64)>,
) -> laravel::Result<Json<super::secretary_records::AttachmentPreview>> {
    let (path, title) = preview_attachment(&user, &kind, id).await?;
    Ok(Json(super::secretary_records::AttachmentPreview {
        success: true,
        kind: super::secretary_records::preview_type(&path, false)?.to_owned(),
        title,
        src: format!("/dashboard/disciplinary-preview/{kind}/{id}/file"),
        content: None,
    }))
}

pub async fn preview_file(
    Authenticated(user): Authenticated<UserRh>,
    Params((kind, id)): Params<(String, i64)>,
) -> laravel::Result<FileResponse> {
    let (path, _) = preview_attachment(&user, &kind, id).await?;
    super::secretary_records::preview_type(&path, false)?;
    storage::response(&path)
}

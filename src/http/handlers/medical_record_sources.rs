use laravel::OrAbort;
use laravel::auth::Authenticated;
use laravel::db;
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Params, Query, Request};
use laravel::prelude::{Redirect, Valid};
use laravel::storage::{self, FileResponse};
use laravel::validation::invalid;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::models::UserRh;

#[laravel::query]
pub struct SourceFilters {
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
    #[validate(max_length(100))]
    search: Option<String>,
    from: Option<String>,
    to: Option<String>,
    #[validate(min_value(1), max_value(100000))]
    page: Option<i64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct RestoreAttachment {
    #[validate(required, image, max_kilobytes(8192))]
    file: UploadedFile,
    #[validate(required, max_length(500))]
    reason: String,
}

#[derive(Serialize)]
struct SourceRow {
    source_id: i32,
    code: String,
    cells: Vec<String>,
    has_detail: bool,
}

#[derive(Deserialize, Serialize)]
struct SourceDetail {
    cells: Vec<String>,
    #[serde(default)]
    meta: Vec<(String, String)>,
    #[serde(default)]
    info: Vec<(String, String)>,
    #[serde(default)]
    blocks: Vec<(String, String)>,
    #[serde(default)]
    sides: Vec<(String, String)>,
    #[serde(default)]
    documents: Vec<String>,
    #[serde(default)]
    report_html: String,
    #[serde(default)]
    attachments: Vec<SourceAttachment>,
    #[serde(default)]
    team: Vec<SourceTeamMember>,
    detail_error: Option<String>,
}

#[derive(Deserialize, Serialize)]
struct SourceTeamMember {
    role: String,
    name: String,
    #[serde(default)]
    citizen_id: String,
}

#[derive(Deserialize, Serialize)]
struct SourceAttachment {
    label: String,
    status: String,
    #[serde(skip_serializing)]
    path: Option<String>,
    #[serde(default)]
    restored: bool,
}

pub(crate) async fn selected_unit(user: &UserRh, requested: Option<String>) -> laravel::Result<(String, bool)> {
    super::medical_records::record_unit(user, requested.as_deref()).await
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<SourceFilters>,
    request: Request,
) -> laravel::Result<Page> {
    let (unit, can_choose_unit) = selected_unit(&user, filters.unit).await?;
    let search = filters.search.unwrap_or_default();
    let pattern = format!("%{}%", search.trim());
    let date_range_submitted = url::form_urlencoded::parse(request.uri().query().unwrap_or_default().as_bytes())
        .any(|(key, _)| key == "from" || key == "to");
    let valid_date = |value: Option<String>| {
        value
            .filter(|s| {
                chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
                    .is_ok_and(|date| date.format("%Y-%m-%d").to_string() == *s)
            })
            .unwrap_or_default()
    };
    let mut from = valid_date(filters.from);
    let mut to = valid_date(filters.to);
    if !from.is_empty() && !to.is_empty() && from > to {
        std::mem::swap(&mut from, &mut to);
    }
    let default_period = search.trim().is_empty() && !date_range_submitted;
    let page = filters.page.unwrap_or(1);
    let offset = (page - 1) * 50;
    let rows = db::query!(
        r#"SELECT source_id, record_code, (data->'cells')::text AS cells,
        (data->>'detail_error') IS NULL AS has_detail
        FROM medical_record_source_snapshots
        WHERE lower(unit_code)=lower({unit}) AND NOT identity_conflict
          AND ({pattern} = '%%' OR (data->'cells')::text ILIKE {pattern})
          AND ({from} = '' OR source_created_at >= {from}::date)
          AND ({to} = '' OR source_created_at < ({to}::date + INTERVAL '1 day'))
          AND (NOT {default_period} OR source_created_at >= ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - 6))
          AND (NOT {default_period} OR source_created_at < ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date + 1))
        ORDER BY source_created_at DESC, source_id DESC LIMIT 51 OFFSET {offset}"#
    )
    .select()
    .await?;
    let has_next = rows.len() > 50;
    let records = rows
        .into_iter()
        .take(50)
        .map(|row| -> laravel::Result<SourceRow> {
            let cells: String = row.try_get("cells")?;
            Ok(SourceRow {
                source_id: row.try_get("source_id")?,
                code: row.try_get("record_code")?,
                cells: serde_json::from_str(&cells).unwrap_or_default(),
                has_detail: row.try_get("has_detail")?,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;
    Ok(inertia::render(
        "MedicalRecordSources",
        props! { records, unit, can_choose_unit, search, from, to, page, has_next, default_period },
    ))
}

pub async fn show(
    Authenticated(user): Authenticated<UserRh>,
    Params(source_id): Params<i32>,
    Query(filters): Query<SourceFilters>,
) -> laravel::Result<Page> {
    let (unit, _) = selected_unit(&user, filters.unit).await?;
    let row = db::query!("SELECT record_code, data::text AS data, captured_at::text AS captured_at FROM medical_record_source_snapshots WHERE lower(unit_code)=lower({unit}) AND source_id={source_id} AND NOT identity_conflict")
        .select_one().await?.or_abort(404)?;
    let code: String = row.try_get("record_code")?;
    let data: String = row.try_get("data")?;
    let Ok(mut detail) = serde_json::from_str::<SourceDetail>(&data) else {
        laravel::abort!(500);
    };
    let snapshot: serde_json::Value = serde_json::from_str(&data).unwrap_or_default();
    let sections = super::medical_center_records::clinical_sections(&snapshot["clinical_fields"]);
    detail.report_html = crate::http::handlers::medical_records::sanitize_medical_result(&detail.report_html);
    let patient = detail.cells.get(2).cloned().unwrap_or_default();
    let citizen = detail.cells.get(4).cloned().unwrap_or_default();
    let local = db::query!(
        r#"SELECT r.id FROM medical_records r
        LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by
        WHERE r.record_code={code} AND r.patient_name={patient} AND coalesce(nullif(nullif(nullif(btrim(r.patient_citizen_id), '-'), '—'), ''), '')=coalesce(nullif(nullif(nullif(btrim({citizen}), '-'), '—'), ''), '')
          AND coalesce(r.visibility_scope,'standard')='standard'
          AND lower(coalesce(d.unit_code,c.unit_code,'roxwood'))=lower({unit})"#
    )
    .select_one()
    .await?;
    let local_id: Option<i32> = local.map(|r| r.try_get("id")).transpose()?;
    let references = attachment_references(&unit, source_id).await?;
    let restored = restored_attachments(&unit, source_id).await?;
    for (index, attachment) in detail.attachments.iter_mut().enumerate() {
        if attachment.status != "copied" && references.get(index).is_some_and(|hash| restored.contains_key(hash)) {
            attachment.restored = true;
        }
    }
    let can_restore = matches!(user.role.as_str(), "Director" | "Vice Director");
    let captured_at: String = row.try_get("captured_at")?;
    Ok(inertia::render(
        "MedicalRecordSource",
        props! { detail, code, unit, source_id, local_id, captured_at, can_restore, sections },
    ))
}

pub async fn document(
    Authenticated(user): Authenticated<UserRh>,
    Params((source_id, index)): Params<(i32, i32)>,
    Query(filters): Query<SourceFilters>,
) -> laravel::Result<FileResponse> {
    let (unit, _) = selected_unit(&user, filters.unit).await?;
    let row = db::query!("SELECT (data->'attachments')::text AS attachments FROM medical_record_source_snapshots WHERE lower(unit_code)=lower({unit}) AND source_id={source_id} AND NOT identity_conflict")
        .select_one().await?.or_abort(404)?;
    let raw: Option<String> = row.try_get("attachments")?;
    let attachments = raw
        .and_then(|s| serde_json::from_str::<Vec<SourceAttachment>>(&s).ok())
        .unwrap_or_default();
    let references = attachment_references(&unit, source_id).await?;
    let restored = restored_attachments(&unit, source_id).await?;
    if let Some(path) = usize::try_from(index)
        .ok()
        .and_then(|i| references.get(i))
        .and_then(|hash| restored.get(hash))
        .filter(|p| p.starts_with("medical_records/source-restored/") && !p.contains(".."))
    {
        if attachments.get(index as usize).is_some_and(|a| a.status != "copied") {
            return storage::response(path);
        }
    }
    let path = usize::try_from(index)
        .ok()
        .and_then(|i| attachments.get(i))
        .filter(|a| a.status == "copied")
        .and_then(|a| a.path.as_deref())
        .filter(|p| p.starts_with("medical_records/source/") && !p.contains(".."))
        .or_abort(404)?;
    storage::response(path)
}

async fn attachment_references(unit: &str, source_id: i32) -> laravel::Result<Vec<String>> {
    let row = db::query!("SELECT (data->'document_groups')::text AS groups FROM medical_record_source_snapshots WHERE lower(unit_code)=lower({unit}) AND source_id={source_id} AND NOT identity_conflict")
        .select_one().await?.or_abort(404)?;
    let groups: Option<String> = row.try_get("groups")?;
    let groups: Vec<serde_json::Value> = groups.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    Ok(groups
        .iter()
        .filter_map(|g| g["urls"].as_array())
        .flatten()
        .filter_map(|url| url.as_str())
        .map(|url| {
            Sha256::digest(url.as_bytes())
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        })
        .collect())
}

async fn restored_attachments(
    unit: &str,
    source_id: i32,
) -> laravel::Result<std::collections::HashMap<String, String>> {
    let rows = db::query!("SELECT reference_hash,file_path FROM medical_source_attachment_restorations WHERE unit_code=lower({unit}) AND source_id={source_id}")
        .select().await?;
    rows.into_iter()
        .map(|row| Ok((row.try_get("reference_hash")?, row.try_get("file_path")?)))
        .collect()
}

pub async fn restore(
    Authenticated(user): Authenticated<UserRh>,
    Params((source_id, index)): Params<(i32, i32)>,
    Query(filters): Query<SourceFilters>,
    Valid(form): Valid<RestoreAttachment>,
) -> laravel::Result<laravel::prelude::Redirect> {
    if !matches!(user.role.as_str(), "Director" | "Vice Director") {
        laravel::abort!(403);
    }
    if form.reason.trim().is_empty() {
        invalid!(reason => "Keterangan wajib diisi.");
    }
    let (unit, _) = selected_unit(&user, filters.unit).await?;
    let references = attachment_references(&unit, source_id).await?;
    let hash = usize::try_from(index)
        .ok()
        .and_then(|i| references.get(i))
        .or_abort(404)?;
    let row = db::query!("SELECT (data->'attachments')::text AS attachments FROM medical_record_source_snapshots WHERE lower(unit_code)=lower({unit}) AND source_id={source_id} AND NOT identity_conflict")
        .select_one().await?.or_abort(404)?;
    let raw: Option<String> = row.try_get("attachments")?;
    let attachments = raw
        .and_then(|s| serde_json::from_str::<Vec<SourceAttachment>>(&s).ok())
        .unwrap_or_default();
    if attachments.get(index as usize).is_none_or(|a| a.status == "copied") {
        laravel::abort!(404);
    }
    if restored_attachments(&unit, source_id).await?.contains_key(hash) {
        invalid!(file => "Lampiran ini sudah dipulihkan.");
    }
    let path = form.file.store("medical_records/source-restored").await?;
    let actor = user.id as i32;
    let unit = unit.to_lowercase();
    let reason = form.reason.trim();
    db::query!("INSERT INTO medical_source_attachment_restorations (source_id,unit_code,reference_hash,file_path,reason,restored_by) VALUES ({source_id},{unit},{hash},{path},{reason},{actor})")
        .statement().await?;
    Ok(
        Redirect::to(&format!("/dashboard/medical-records/source/{source_id}?unit={unit}"))
            .with("status", "Lampiran berhasil dipulihkan."),
    )
}

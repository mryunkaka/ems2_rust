use laravel::auth::Authenticated;
use laravel::db;
use laravel::prelude::{IntoResponse, Json, OrAbort, Query, Response, StatusCode};
use laravel::storage::{self, FileResponse};
use serde_json::{Value, json};

use super::secretary_records::{self, AttachmentPreview};
use crate::models::UserRh;

#[laravel::query]
pub struct PreviewQuery {
    path: Option<String>,
    name: Option<String>,
}

#[derive(Clone, Copy)]
enum PreviewFailure {
    InvalidPath,
    Forbidden,
    Missing,
    Unsupported,
}

impl PreviewFailure {
    fn response(self) -> Response {
        let (status, message) = match self {
            Self::InvalidPath => (StatusCode::BAD_REQUEST, "Path file tidak valid."),
            Self::Forbidden => (StatusCode::FORBIDDEN, "Akses file tidak diizinkan."),
            Self::Missing => (StatusCode::NOT_FOUND, "File tidak ditemukan."),
            Self::Unsupported => (
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "Tipe file tidak didukung untuk preview.",
            ),
        };
        (status, Json(json!({ "success": false, "message": message }))).into_response()
    }
}

pub(super) fn path_from_query(query: &PreviewQuery) -> laravel::Result<&str> {
    let path = query.path.as_deref().filter(|p| !p.is_empty()).or_abort(400)?;
    if path.contains('\\')
        || path
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
    {
        laravel::abort!(403);
    }
    Ok(path)
}

async fn authorized_preview(
    user: &UserRh,
    query: &PreviewQuery,
    secretary: bool,
) -> laravel::Result<Result<AttachmentPreview, PreviewFailure>> {
    let Some(path) = query.path.as_deref().filter(|path| !path.is_empty()) else {
        return Ok(Err(PreviewFailure::InvalidPath));
    };
    if path.contains('\\')
        || path
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Ok(Err(PreviewFailure::Forbidden));
    }
    let permitted_prefix = if secretary {
        path.starts_with("storage/secretary/file_records/")
            || path.starts_with("storage/general_affair/cooperation_inputs/")
            || path.starts_with("secretary-attachments/")
    } else {
        path.starts_with("storage/disciplinary/cases/")
            || path.starts_with("storage/disciplinary/warning_letters/")
            || path.starts_with("disciplinary-cases/")
            || path.starts_with("disciplinary-letters/")
    };
    if !permitted_prefix {
        return Ok(Err(PreviewFailure::Forbidden));
    }
    if !storage::exists(path).await? {
        return Ok(Err(PreviewFailure::Missing));
    }
    let (row, documents) = if secretary {
        let id = user.id as i32;
        let account = db::query!(
            "SELECT coalesce(division,'') AS division,coalesce(position,'') AS position FROM user_rh WHERE id={id}"
        )
        .select_one()
        .await?
        .or_abort(403)?;
        let raw_division: String = account.try_get("division")?;
        let position: String = account.try_get("position")?;
        let Some(division) = secretary_records::resolved_division(&raw_division, &position) else {
            return Ok(Err(PreviewFailure::Forbidden));
        };
        let division = crate::http::middleware::normalize_division(division);
        let row = db::query!("SELECT a.file_name,a.extracted_text,r.owner_division FROM secretary_file_record_attachments a JOIN secretary_file_records r ON r.id=a.record_id WHERE a.file_path={path} LIMIT 1")
            .select_one().await?;
        let Some(row) = row else {
            return Ok(Err(PreviewFailure::Forbidden));
        };
        let owner: String = row.try_get("owner_division")?;
        if crate::http::middleware::normalize_division(&owner) != division {
            return Ok(Err(PreviewFailure::Forbidden));
        }
        (Some(row), true)
    } else {
        let id = user.id as i32;
        let division: String = db::query!("SELECT coalesce(division,'') AS division FROM user_rh WHERE id={id}")
            .select_one()
            .await?
            .or_abort(403)?
            .try_get("division")?;
        let committee = crate::http::middleware::normalize_division(&division) == "disciplinary committee";
        let row = if path.starts_with("storage/disciplinary/cases/") || path.starts_with("disciplinary-cases/") {
            db::query!("SELECT a.file_name,NULL::text AS extracted_text FROM disciplinary_case_attachments a JOIN disciplinary_cases c ON c.id=a.case_id WHERE a.file_path={path} AND ({committee} OR c.subject_user_id={id}) LIMIT 1")
                .select_one().await?
        } else if path.starts_with("storage/disciplinary/warning_letters/") || path.starts_with("disciplinary-letters/")
        {
            db::query!("SELECT a.file_name,NULL::text AS extracted_text FROM disciplinary_warning_letter_attachments a JOIN disciplinary_warning_letters l ON l.id=a.warning_letter_id WHERE a.file_path={path} AND ({committee} OR l.subject_user_id={id}) LIMIT 1")
                .select_one().await?
        } else {
            return Ok(Err(PreviewFailure::Forbidden));
        };
        (row, false)
    };
    let Some(row) = row else {
        return Ok(Err(PreviewFailure::Forbidden));
    };
    let Some(kind) = secretary_records::preview_kind(path, documents) else {
        return Ok(Err(PreviewFailure::Unsupported));
    };
    let title = query
        .name
        .as_deref()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or(row.try_get::<Option<String>>("file_name")?)
        .unwrap_or_else(|| path.rsplit('/').next().unwrap_or(path).to_owned());
    let endpoint = if secretary {
        "secretary_file_preview.php"
    } else {
        "disciplinary_file_preview.php"
    };
    let encoded = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("path", path)
        .finish();
    Ok(Ok(AttachmentPreview {
        success: true,
        kind: kind.to_owned(),
        title,
        src: format!("/ajax/{endpoint}/file?{encoded}"),
        content: if kind == "doc" {
            secretary_records::preview_content(path, row.try_get("extracted_text")?).await
        } else {
            None
        },
    }))
}

fn legacy_preview(preview: AttachmentPreview, query: &PreviewQuery) -> Value {
    let path = query.path.as_deref().unwrap_or_default();
    let title = query
        .name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| path.rsplit('/').next().unwrap_or(path));
    let src = if path.starts_with("storage/") {
        let encoded = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("path", path)
            .finish();
        format!("/ajax/secure_file.php?{encoded}")
    } else {
        preview.src
    };
    let mut result = json!({"success": true, "type": preview.kind, "title": title, "src": src});
    if preview.kind == "doc" {
        result["content"] = json!(
            preview
                .content
                .as_deref()
                .filter(|text| !text.is_empty())
                .unwrap_or("Preview dokumen tidak tersedia untuk file ini.")
        );
    }
    result
}

pub async fn secretary(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<PreviewQuery>,
) -> laravel::Result<Response> {
    legacy_response(&user, query, true).await
}

pub async fn disciplinary(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<PreviewQuery>,
) -> laravel::Result<Response> {
    legacy_response(&user, query, false).await
}

async fn legacy_response(user: &UserRh, mut query: PreviewQuery, secretary: bool) -> laravel::Result<Response> {
    query.path = query
        .path
        .map(|path| path.trim().replace('\\', "/").trim_start_matches('/').to_owned());
    Ok(match authorized_preview(user, &query, secretary).await? {
        Ok(preview) => Json(legacy_preview(preview, &query)).into_response(),
        Err(failure) => failure.response(),
    })
}

async fn require_preview(user: &UserRh, query: &PreviewQuery, secretary: bool) -> laravel::Result<AttachmentPreview> {
    match authorized_preview(user, query, secretary).await? {
        Ok(preview) => Ok(preview),
        Err(PreviewFailure::InvalidPath) => laravel::abort!(400),
        Err(PreviewFailure::Forbidden) => laravel::abort!(403),
        Err(PreviewFailure::Missing) => laravel::abort!(404),
        Err(PreviewFailure::Unsupported) => laravel::abort!(415),
    }
}

pub async fn secretary_file(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<PreviewQuery>,
) -> laravel::Result<FileResponse> {
    require_preview(&user, &query, true).await?;
    storage::response(path_from_query(&query)?)
}

pub async fn disciplinary_file(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<PreviewQuery>,
) -> laravel::Result<FileResponse> {
    require_preview(&user, &query, false).await?;
    storage::response(path_from_query(&query)?)
}

use std::path::{Component, Path, PathBuf};

use laravel::db;
use laravel::http::File;
use laravel::prelude::*;

use crate::models::User;

#[laravel::query]
pub struct SecureFileQuery {
    path: Option<String>,
}

#[derive(laravel::db::FromRow)]
struct FileScope {
    division_scope: Option<String>,
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<SecureFileQuery>,
) -> laravel::Result<Response> {
    let Some(path) = query.path.map(|path| path.trim().replace('\\', "/")) else {
        return Ok(laravel::abort(400).into_response());
    };
    let relative = path.trim_start_matches('/');
    if !relative.starts_with("storage/letters/")
        || Path::new(relative)
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Ok(laravel::abort(403).into_response());
    }

    let division = normalize_division(user.division.as_deref().unwrap_or_default());
    if !valid_division(&division) {
        return Ok(laravel::abort(403).into_response());
    }

    let mut scopes = Vec::new();
    if table_exists("incoming_letter_attachments").await? && table_exists("incoming_letters").await? {
        scopes.extend(db::query!("SELECT l.division_scope FROM incoming_letter_attachments a INNER JOIN incoming_letters l ON l.id = a.incoming_letter_id WHERE a.file_path = {relative}")
            .select_as::<FileScope>().await?);
    }
    if table_exists("outgoing_letter_attachments").await? && table_exists("outgoing_letters").await? {
        scopes.extend(db::query!("SELECT l.division_scope FROM outgoing_letter_attachments a INNER JOIN outgoing_letters l ON l.id = a.outgoing_letter_id WHERE a.file_path = {relative}")
            .select_as::<FileScope>().await?);
    }
    if table_exists("meeting_minutes_attachments").await? && table_exists("meeting_minutes").await? {
        scopes.extend(db::query!("SELECT m.division_scope FROM meeting_minutes_attachments a INNER JOIN meeting_minutes m ON m.id = a.meeting_minutes_id WHERE a.file_path = {relative}")
            .select_as::<FileScope>().await?);
    }
    if !scopes
        .iter()
        .any(|scope| normalize_scope(scope.division_scope.as_deref()) == division)
    {
        return Ok(laravel::abort(403).into_response());
    }

    let base_path = std::env::var_os("APP_BASE_PATH")
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok());
    let Some(base_path) = base_path else {
        return Ok(laravel::abort(404).into_response());
    };
    let Ok(storage_root) = base_path.join("storage").canonicalize() else {
        return Ok(laravel::abort(404).into_response());
    };
    let Ok(file_path) = base_path.join(relative).canonicalize() else {
        return Ok(laravel::abort(404).into_response());
    };
    if !file_path.starts_with(&storage_root) || !file_path.is_file() {
        return Ok(laravel::abort(403).into_response());
    }

    Ok(File::new(file_path.to_string_lossy().into_owned())
        .into_response()
        .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
        .with_header("pragma", "no-cache")
        .with_header("x-content-type-options", "nosniff"))
}

async fn table_exists(table: &str) -> laravel::Result<bool> {
    let count: i64 = db::query!("SELECT COUNT(*) AS total FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name = {table}")
        .scalar().await?.unwrap_or_default();
    Ok(count > 0)
}

fn normalize_division(value: &str) -> String {
    let raw = value.split_whitespace().collect::<Vec<_>>().join(" ");
    match raw.to_ascii_lowercase().as_str() {
        "medis" | "medical" | "devisi medis" | "divisi medis" | "division medis" => "Medis".to_owned(),
        "executive" | "devisi executive" | "divisi executive" | "division executive" => "Executive".to_owned(),
        "secretary" | "sekertaris" | "sekretaris" | "devisi sekertaris" | "divisi sekertaris"
        | "division secretary" => "Secretary".to_owned(),
        "human capital" | "devisi human capital" | "divisi human capital" | "division human capital" => {
            "Human Capital".to_owned()
        }
        "human resource" | "devisi human resource" | "divisi human resource" | "division human resource" => {
            "Human Resource".to_owned()
        }
        "disciplinary committee"
        | "discipline committee"
        | "disiplin committee"
        | "disiplin committe"
        | "deivisi disiplin committe"
        | "devisi disiplin committe"
        | "divisi disiplin committe"
        | "division disciplinary committee" => "Disciplinary Committee".to_owned(),
        "general affair" | "devisi general affair" | "divisi general affair" | "division general affair" => {
            "General Affair".to_owned()
        }
        "medical affair"
        | "devisi medical affair"
        | "divisi medical affair"
        | "division medical affair"
        | "specialist medical authority"
        | "devisi specialist medical authority"
        | "divisi specialist medical authority"
        | "division specialist medical authority" => "Medical Affair".to_owned(),
        "forensic" | "forensik" | "devisi forensic" | "divisi forensic" | "division forensic" => "Forensic".to_owned(),
        _ => raw,
    }
}

fn valid_division(value: &str) -> bool {
    matches!(
        value,
        "Medis"
            | "Executive"
            | "Secretary"
            | "Human Capital"
            | "Disciplinary Committee"
            | "Human Resource"
            | "General Affair"
            | "Medical Affair"
            | "Forensic"
    )
}

fn normalize_scope(value: Option<&str>) -> String {
    let raw = value
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    match raw.to_ascii_lowercase().as_str() {
        "" | "all" | "all division" | "all divisi" | "semua" | "semua divisi" => "All Divisi".to_owned(),
        "all divisi manajemen" | "all division management" | "semua divisi manajemen" => {
            "All Divisi Manajemen".to_owned()
        }
        _ => {
            let division = normalize_division(&raw);
            if valid_division(&division) {
                division
            } else {
                String::new()
            }
        }
    }
}

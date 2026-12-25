use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use serde::{Deserialize, Serialize};
use std::process::Command;

use crate::models::UserRh;

pub(super) async fn admin(user: &UserRh) -> laravel::Result<()> {
    if !user.is_programmer_roxwood() {
        laravel::abort!(403);
    }
    Ok(())
}
#[derive(Serialize)]
struct Service {
    name: String,
    active: bool,
    substate: String,
    pid: Option<u32>,
    started: String,
}
#[derive(Deserialize, Serialize)]
struct DeploymentEvent {
    timestamp: String,
    result: String,
    detail: String,
}

#[derive(Deserialize, Serialize)]
struct DeploymentHistory {
    timestamp: String,
    result: String,
    branch: String,
    commit: String,
    dirty: bool,
    detail: String,
    events: Vec<DeploymentEvent>,
}

fn deployment_history() -> Option<DeploymentHistory> {
    let file = std::fs::File::open("storage/app/private/deployment-monitor/status.json").ok()?;
    let metadata = file.metadata().ok()?;
    if metadata.len() > 256 * 1024 {
        return None;
    }
    serde_json::from_reader(file).ok()
}

pub async fn deployment_status() -> laravel::prelude::Response {
    use laravel::prelude::{IntoResponse, Json, StatusCode};
    use serde_json::json;

    let commit = Command::new("git")
        .args(["rev-parse", "--verify", "HEAD"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .filter(|hash| (40..=64).contains(&hash.len()) && hash.bytes().all(|b| b.is_ascii_hexdigit()));
    let Some(commit) = commit else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"ok":false,"message":"Commit checkout belum dapat dibaca."})),
        )
            .into_response();
    };
    let branch = Command::new("git")
        .args(["symbolic-ref", "--quiet", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned());
    Json(json!({"ok":true,"branch":branch,"commit":commit}))
        .with_header("cache-control", "no-store")
        .into_response()
}

pub async fn deployment(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    admin(&user).await?;
    let output = Command::new("systemctl")
        .args([
            "--user",
            "show",
            "ems2-rust.service",
            "-p",
            "ActiveState",
            "-p",
            "SubState",
            "-p",
            "MainPID",
            "-p",
            "ExecMainStartTimestamp",
        ])
        .output()
        .ok();
    let text = output
        .as_ref()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    let get = |key: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(&format!("{key}=")))
            .unwrap_or("unknown")
            .to_owned()
    };
    let service = Service {
        name: "ems2-rust.service".into(),
        active: get("ActiveState") == "active",
        substate: get("SubState"),
        pid: get("MainPID").parse::<u32>().ok().filter(|p| *p > 0),
        started: get("ExecMainStartTimestamp"),
    };
    let revision = Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned());
    let dirty = Command::new("git")
        .args(["status", "--porcelain"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| !o.stdout.is_empty());
    Ok(inertia::render(
        "Operations",
        props! {kind => "deployment",service,revision,dirty,history => deployment_history()},
    ))
}

#[derive(Serialize)]
struct StoredFile {
    path: String,
    bytes: u64,
    modified: Option<u64>,
    referenced: bool,
    removable: bool,
}

#[derive(Serialize)]
struct FileReference {
    path: String,
    sources: Vec<String>,
    exists: bool,
}

fn private_path(value: &str) -> Option<String> {
    let value = value.trim().replace('\\', "/");
    let value = value.trim_start_matches('/');
    let value = value
        .strip_prefix("storage/app/private/")
        .or_else(|| value.strip_prefix("app/private/"))
        .or_else(|| value.strip_prefix("storage/"))
        .unwrap_or(value);
    let path = std::path::Path::new(value);
    let valid_prefix = value
        .split('/')
        .next()
        .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'));
    let valid_extension = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| !e.is_empty() && e.len() <= 10 && e.bytes().all(|b| b.is_ascii_alphanumeric()));
    if !value.contains('/')
        || !valid_prefix
        || !valid_extension
        || value.contains(':')
        || value.len() > 1024
        || !path.components().all(|c| matches!(c, std::path::Component::Normal(_)))
    {
        return None;
    }
    Some(value.to_owned())
}

fn managed_file(path: &str) -> bool {
    [
        "letter-registry/",
        "secretary-attachments/",
        "managed-medical-documents/",
        "disciplinary-letters/",
        "disciplinary-cases/",
        "medical_records/",
        "user-documents/",
        "applicant-documents/",
        "cooperation-kta/",
        "reimbursement-receipts/",
        "identity-scans/",
        "documents/",
        "account-academy/",
        "heli-certificates/",
        "restaurant-ktp/",
        "police-partnership/badges/",
    ]
    .iter()
    .any(|prefix| path.starts_with(prefix))
}

fn collect_paths(value: &serde_json::Value, paths: &mut Vec<String>) {
    match value {
        serde_json::Value::String(value) => {
            if let Some(path) = private_path(value) {
                paths.push(path);
            }
        }
        serde_json::Value::Array(values) => values.iter().for_each(|v| collect_paths(v, paths)),
        serde_json::Value::Object(values) => values.values().for_each(|v| collect_paths(v, paths)),
        _ => {}
    }
}
fn walk(
    root: &std::path::Path,
    dir: &std::path::Path,
    files: &mut Vec<(String, u64, Option<u64>)>,
) -> std::io::Result<()> {
    if files.len() >= 10000 {
        return Ok(());
    }
    for item in std::fs::read_dir(dir)? {
        let item = item?;
        let meta = std::fs::symlink_metadata(item.path())?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            walk(root, &item.path(), files)?;
        } else if meta.is_file() {
            let path = item
                .path()
                .strip_prefix(root)
                .unwrap_or(&item.path())
                .to_string_lossy()
                .replace('\\', "/");
            let modified = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs());
            files.push((path, meta.len(), modified));
        }
    }
    Ok(())
}
async fn references() -> laravel::Result<std::collections::BTreeMap<String, Vec<String>>> {
    let cols = db::query!(
        "SELECT table_name,column_name,data_type FROM information_schema.columns
         WHERE table_schema=current_schema() AND data_type IN ('json','jsonb','text','character varying','character')
         AND EXISTS (SELECT 1 FROM information_schema.tables t WHERE t.table_schema=columns.table_schema
             AND t.table_name=columns.table_name AND t.table_type='BASE TABLE')
         ORDER BY table_name,ordinal_position"
    )
    .select()
    .await?;
    let mut tables = std::collections::BTreeMap::<String, Vec<(String, bool)>>::new();
    for row in cols {
        let table: String = row.try_get("table_name")?;
        let col: String = row.try_get("column_name")?;
        let is_json = matches!(row.try_get::<String>("data_type")?.as_str(), "json" | "jsonb");
        if !table
            .bytes()
            .chain(col.bytes())
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        {
            return Err(laravel::Error::msg("Nama kolom audit storage tidak didukung."));
        }
        tables.entry(table).or_default().push((col, is_json));
    }
    let mut refs = std::collections::BTreeMap::<String, Vec<String>>::new();
    let conn = db::default_connection()?;
    for (table, columns) in tables {
        let values = columns
            .iter()
            .map(|(col, is_json)| format!("('{col}',t.\"{col}\"::text,{is_json})"))
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!(
            "SELECT DISTINCT v.column_name,v.path,v.is_json FROM \"{table}\" t
             CROSS JOIN LATERAL (VALUES {values}) v(column_name,path,is_json)
             WHERE v.path IS NOT NULL AND strpos(replace(v.path,chr(92),'/'),'/')>0"
        );
        for row in conn.query(sqlx::AssertSqlSafe(sql)).select().await? {
            let col: String = row.try_get("column_name")?;
            let path: String = row.try_get("path")?;
            let is_json: bool = row.try_get("is_json")?;
            let mut paths = Vec::new();
            if is_json {
                if let Ok(value) = serde_json::from_str(&path) {
                    collect_paths(&value, &mut paths);
                }
            } else if let Some(normalized) = private_path(&path) {
                let value = path.trim().replace('\\', "/");
                let prefixed = value.trim_start_matches('/').starts_with("storage/")
                    || value.trim_start_matches('/').starts_with("app/private/");
                let file_column = col.starts_with("file_") || col.ends_with("_path") || col.starts_with("sertifikat_");
                if prefixed || file_column || managed_file(&normalized) {
                    paths.push(normalized);
                }
            }
            for path in paths {
                let sources = refs.entry(path).or_default();
                let source = format!("{table}.{col}");
                if !sources.contains(&source) {
                    sources.push(source);
                }
            }
        }
    }
    Ok(refs)
}
pub async fn storage(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    admin(&user).await?;
    let refs = references().await?;
    let root = std::path::Path::new("storage/app/private");
    let mut found = Vec::new();
    if root.exists() {
        walk(root, root, &mut found).map_err(laravel::Error::from)?;
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    let files = found
        .into_iter()
        .map(|(path, bytes, modified)| StoredFile {
            referenced: refs.contains_key(&path),
            removable: managed_file(&path) && !refs.contains_key(&path),
            path,
            bytes,
            modified,
        })
        .collect::<Vec<_>>();
    let references = refs
        .into_iter()
        .map(|(path, sources)| FileReference {
            exists: files.iter().any(|f| f.path == path),
            path,
            sources,
        })
        .collect::<Vec<_>>();
    let total_bytes: u64 = files.iter().map(|f| f.bytes).sum();
    let orphan_bytes: u64 = files.iter().filter(|f| !f.referenced).map(|f| f.bytes).sum();
    Ok(inertia::render(
        "Operations",
        props! {kind => "storage",files,references,total_bytes,orphan_bytes},
    ))
}

#[cfg(test)]
mod storage_tests {
    use super::{collect_paths, managed_file, private_path};

    #[test]
    fn storage_paths_are_normalized_without_accepting_traversal_or_urls() {
        assert_eq!(
            private_path("/storage/app/private/medical_records/ktp/a.jpg").as_deref(),
            Some("medical_records/ktp/a.jpg")
        );
        assert!(private_path("storage/../secrets.env").is_none());
        assert!(private_path("https://example.com/a.jpg").is_none());
        assert!(!managed_file("migration-backups/database.dump"));
        assert!(managed_file("medical_records/ktp/a.jpg"));
        let mut paths = Vec::new();
        collect_paths(
            &serde_json::json!({"attachments":[{"path":"storage/user-documents/a.png"}]}),
            &mut paths,
        );
        assert_eq!(paths, ["user-documents/a.png"]);
    }
}

async fn referenced_paths(paths: &[String]) -> laravel::Result<std::collections::HashSet<String>> {
    let mut referenced = std::collections::HashSet::new();
    if paths.is_empty() {
        return Ok(referenced);
    }
    let encoded = serde_json::to_string(paths).map_err(|e| laravel::Error::msg(e.to_string()))?;
    let tables = db::query!(
        "SELECT table_name FROM information_schema.tables WHERE table_schema=current_schema() AND table_type='BASE TABLE'"
    )
    .select()
    .await?;
    let conn = db::default_connection()?;
    for row in tables {
        let table: String = row.try_get("table_name")?;
        if !table
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        {
            return Ok(paths.iter().cloned().collect());
        }
        let sql = format!(
            "SELECT p.path FROM jsonb_array_elements_text($1::jsonb) AS p(path) WHERE EXISTS(SELECT 1 FROM \"{table}\" t WHERE strpos(replace(replace(to_jsonb(t)::text,chr(92)||chr(92),'/'),chr(92),'/'),p.path)>0)"
        );
        let rows = conn.query(sqlx::AssertSqlSafe(sql)).bind(&encoded).select().await?;
        for row in rows {
            referenced.insert(row.try_get::<String>("path")?);
        }
        if referenced.len() == paths.len() {
            break;
        }
    }
    Ok(referenced)
}

async fn referenced_anywhere(path: &str) -> laravel::Result<bool> {
    Ok(referenced_paths(&[path.to_owned()]).await?.contains(path))
}

fn safe_stored_file(path: &str) -> bool {
    if !managed_file(path) || private_path(path).as_deref() != Some(path) {
        return false;
    }
    let root = std::path::Path::new("storage/app/private");
    let mut current = root.to_path_buf();
    for component in std::path::Path::new(path).components() {
        current.push(component);
        if std::fs::symlink_metadata(&current).is_ok_and(|m| m.file_type().is_symlink()) {
            return false;
        }
    }
    let full = root.join(path);
    root.canonicalize()
        .ok()
        .zip(full.canonicalize().ok())
        .is_some_and(|(root, full)| full.starts_with(root))
        && std::fs::symlink_metadata(full).is_ok_and(|m| m.is_file() && !m.file_type().is_symlink())
}

#[laravel::input]
#[validate(authenticated)]
pub struct DeleteFile {
    #[validate(required, max_length(255))]
    path: String,
}
pub async fn remove_file(
    Authenticated(user): Authenticated<UserRh>,
    laravel::prelude::Valid(f): laravel::prelude::Valid<DeleteFile>,
) -> laravel::Result<laravel::prelude::Redirect> {
    delete_stored_file(&user, &f.path).await?;
    Ok(laravel::prelude::Redirect::to("/dashboard/storage-audit").with("status", "File tanpa referensi dihapus."))
}

async fn delete_stored_file(user: &UserRh, file: &str) -> laravel::Result<()> {
    admin(user).await?;
    let path = std::path::Path::new(file);
    if !managed_file(file)
        || file.contains('\\')
        || !path.components().all(|c| matches!(c, std::path::Component::Normal(_)))
        || referenced_anywhere(file).await?
    {
        laravel::abort!(403);
    }
    if !safe_stored_file(file) {
        laravel::abort!(404);
    }
    laravel::storage::disk("local")?.delete(file).await?;
    Ok(())
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyStorageAction {
    #[validate(required, one_of("delete_orphan_file", "delete_all_orphan_files"))]
    action: String,
    relative_path: Option<String>,
}

pub async fn legacy_storage_action(
    Authenticated(user): Authenticated<UserRh>,
    laravel::prelude::Valid(form): laravel::prelude::Valid<LegacyStorageAction>,
) -> laravel::Result<laravel::prelude::Redirect> {
    admin(&user).await?;
    if form.action == "delete_orphan_file" {
        let Some(path) = form
            .relative_path
            .as_deref()
            .and_then(|p| p.trim().strip_prefix("storage/"))
        else {
            laravel::abort!(422);
        };
        delete_stored_file(&user, path).await?;
        return Ok(
            laravel::prelude::Redirect::to("/dashboard/storage-audit").with("status", "File tanpa referensi dihapus.")
        );
    }
    let root = std::path::Path::new("storage/app/private");
    let mut files = Vec::new();
    if root.exists() {
        walk(root, root, &mut files).map_err(laravel::Error::from)?;
    }
    if files.len() >= 10000 {
        laravel::abort!(413);
    }
    let paths = files
        .into_iter()
        .map(|f| f.0)
        .filter(|p| safe_stored_file(p))
        .collect::<Vec<_>>();
    let disk = laravel::storage::disk("local")?;
    let mut deleted = 0;
    for batch in paths.chunks(500) {
        let referenced = referenced_paths(batch).await?;
        for path in batch {
            if !referenced.contains(path) && safe_stored_file(path) {
                disk.delete(path).await?;
                deleted += 1;
            }
        }
    }
    Ok(laravel::prelude::Redirect::to("/dashboard/storage-audit")
        .with("status", format!("{deleted} file tanpa referensi dihapus.")))
}

#[laravel::input]
#[validate(authenticated)]
pub struct DeleteFiles {
    paths: Vec<String>,
    #[validate(required)]
    confirmation: String,
}

pub async fn remove_files(
    Authenticated(user): Authenticated<UserRh>,
    laravel::prelude::Valid(form): laravel::prelude::Valid<DeleteFiles>,
) -> laravel::Result<laravel::prelude::Redirect> {
    admin(&user).await?;
    if form.confirmation != "HAPUS FILE" || form.paths.is_empty() || form.paths.len() > 500 {
        laravel::abort!(422);
    }
    let paths = form
        .paths
        .into_iter()
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .filter(|path| safe_stored_file(path))
        .collect::<Vec<_>>();
    let referenced = referenced_paths(&paths).await?;
    let mut deleted = 0;
    for path in &paths {
        if !referenced.contains(path) && safe_stored_file(path) {
            laravel::storage::disk("local")?.delete(path).await?;
            deleted += 1;
        }
    }
    let message = format!(
        "{deleted} file tanpa referensi dihapus. {} file masih direferensikan.",
        referenced.len()
    );
    Ok(laravel::prelude::Redirect::to("/dashboard/storage-audit").with("status", message))
}

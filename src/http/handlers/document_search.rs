use laravel::auth::Auth;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

use crate::models::User;

#[laravel::query]
pub struct DocumentSearchQuery {
    q: Option<String>,
    unit: Option<String>,
}

#[derive(laravel::db::FromRow)]
struct DocumentHit {
    id: i64,
    folder_id: i64,
    title: String,
    division: String,
    file_ext: Option<String>,
    extracted_text: Option<String>,
}

#[derive(laravel::db::FromRow)]
struct FolderRow {
    id: i64,
    parent_id: Option<i64>,
    name: String,
}

#[derive(Serialize)]
struct DocumentSearchItem {
    id: i64,
    title: String,
    division: String,
    breadcrumb: String,
    ext: String,
    snippet: String,
}

pub async fn search(
    auth: Auth<User>,
    Query(query): Query<DocumentSearchQuery>,
    session: Session,
    request: Request,
) -> Response {
    let Ok(Some(user)) = auth.user().await else {
        return Json(serde_json::json!({ "success": false, "message": "Unauthorized" }))
            .into_response()
            .with_status(StatusCode::UNAUTHORIZED);
    };
    let key = format!("ems2:request:document_search:user:{}:ip:{}", user.id, request.ip());
    let limit = Limit::per(40, Duration::from_secs(60));
    match rate_limit::attempt(&key, limit).await {
        Ok(Ok(_)) => {}
        Ok(Err(blocked)) => {
            let retry_after: Duration = blocked.retry_after().into();
            let retry_after = retry_after.as_secs().max(1);
            return Json(serde_json::json!({
                "success": false,
                "message": "Pencarian terlalu sering. Coba lagi nanti.",
                "retry_after": retry_after,
            }))
            .into_response()
            .with_status(StatusCode::TOO_MANY_REQUESTS)
            .with_header("retry-after", retry_after.to_string());
        }
        Err(_) => {
            tracing::error!("Document search rate-limit check failed; details redacted.");
            return Json(serde_json::json!({ "success": false, "message": "Pencarian sementara tidak tersedia." }))
                .into_response()
                .with_status(StatusCode::SERVICE_UNAVAILABLE);
        }
    }

    let unit = if user.can_view_all_units.unwrap_or(false) {
        if let Some(requested) = query.unit.as_deref().filter(|unit| !unit.trim().is_empty()) {
            let normalized = crate::http::handlers::auth::normalize_unit(requested);
            session.put("ems_active_unit", normalized.to_owned());
            normalized
        } else {
            session
                .get::<String>("ems_active_unit")
                .map(|unit| crate::http::handlers::auth::normalize_unit(&unit))
                .unwrap_or_else(|| {
                    crate::http::handlers::auth::normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood"))
                })
        }
    } else {
        crate::http::handlers::auth::normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood"))
    };

    let search = query.q.unwrap_or_default().trim().to_owned();
    if search.chars().count() < 2 {
        return Json(serde_json::json!({ "items": [] }))
            .into_response()
            .with_header("cache-control", "private, no-store, max-age=0, must-revalidate");
    }
    if !table_exists("document_files").await.unwrap_or(false)
        || !table_exists("document_folders").await.unwrap_or(false)
    {
        return Json(serde_json::json!({ "items": [] }))
            .into_response()
            .with_header("cache-control", "private, no-store, max-age=0, must-revalidate");
    }

    let rows = search_documents(unit, &search).await;
    let rows = match rows {
        Ok(rows) => rows,
        Err(error) => {
            tracing::error!(error = %error, "Document search failed; details redacted.");
            return Json(serde_json::json!({ "success": false, "message": "Pencarian dokumen gagal." }))
                .into_response()
                .with_status(StatusCode::SERVICE_UNAVAILABLE);
        }
    };
    let folders: Vec<FolderRow> = match laravel::db::query!(
        "SELECT id, parent_id, name FROM document_folders WHERE unit_code = {unit} ORDER BY division ASC, sort_order ASC, name ASC"
    )
    .select_as()
    .await
    {
        Ok(folders) => folders,
        Err(error) => {
            tracing::error!(error = %error, "Document folder lookup failed; details redacted.");
            return Json(serde_json::json!({ "success": false, "message": "Pencarian dokumen gagal." }))
                .into_response()
                .with_status(StatusCode::SERVICE_UNAVAILABLE);
        }
    };
    let folders_by_id: HashMap<i64, FolderRow> = folders.into_iter().map(|folder| (folder.id, folder)).collect();
    let items = rows
        .into_iter()
        .map(|row| DocumentSearchItem {
            id: row.id,
            title: row.title,
            division: row.division.clone(),
            breadcrumb: folder_breadcrumb(&folders_by_id, row.folder_id).unwrap_or(row.division),
            ext: row.file_ext.unwrap_or_default(),
            snippet: build_snippet(row.extracted_text.as_deref().unwrap_or_default(), &search),
        })
        .collect::<Vec<_>>();
    Json(serde_json::json!({ "items": items }))
        .into_response()
        .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
}

async fn table_exists(table: &str) -> laravel::Result<bool> {
    let count: i64 = laravel::db::query!(
        "SELECT COUNT(*) FROM information_schema.TABLES WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = {table}"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    Ok(count > 0)
}

async fn search_documents(unit: &str, search: &str) -> laravel::Result<Vec<DocumentHit>> {
    let words = search.split_whitespace().collect::<Vec<_>>();
    let mut rows = Vec::new();
    if words.len() >= 2 {
        let phrase = clean_boolean(search);
        if !phrase.is_empty() {
            let expr = format!("\"{phrase}\"");
            rows = fulltext_search(unit, &expr).await.unwrap_or_default();
        }
    }
    if rows.is_empty() {
        let terms = words
            .iter()
            .map(|word| clean_boolean(word))
            .filter(|word| !word.is_empty())
            .map(|word| format!("+{word}*"))
            .collect::<Vec<_>>()
            .join(" ");
        if !terms.is_empty() {
            rows = fulltext_search(unit, &terms).await.unwrap_or_default();
        }
    }
    let mut seen: HashSet<i64> = rows.iter().map(|row| row.id).collect();
    let pattern = format!("%{search}%");
    let mut fallback: Vec<DocumentHit> = laravel::db::query!(
        "SELECT id, folder_id, title, division, file_ext, extracted_text, 0.0 AS relevance FROM document_files WHERE unit_code = {unit} AND extraction_status IN ('done', 'manual') AND (title LIKE {pattern} OR tags LIKE {pattern} OR extracted_text LIKE {pattern}) ORDER BY updated_at DESC, created_at DESC LIMIT 20"
    )
    .select_as()
    .await?;
    for row in fallback.drain(..) {
        if seen.insert(row.id) {
            rows.push(row);
            if rows.len() >= 20 {
                break;
            }
        }
    }
    rows.truncate(20);
    Ok(rows)
}

async fn fulltext_search(unit: &str, expression: &str) -> laravel::Result<Vec<DocumentHit>> {
    laravel::db::query!(
        "SELECT id, folder_id, title, division, file_ext, extracted_text, MATCH(title, tags, extracted_text) AGAINST ({expression} IN BOOLEAN MODE) AS relevance FROM document_files WHERE unit_code = {unit} AND extraction_status IN ('done', 'manual') AND MATCH(title, tags, extracted_text) AGAINST ({expression} IN BOOLEAN MODE) ORDER BY relevance DESC, created_at DESC LIMIT 20"
    )
    .select_as()
    .await
}

fn clean_boolean(value: &str) -> String {
    value
        .chars()
        .map(|character| {
            if matches!(character, '+' | '-' | '<' | '>' | '(' | ')' | '~' | '*' | '"' | '@') {
                ' '
            } else {
                character
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn folder_breadcrumb(folders: &HashMap<i64, FolderRow>, folder_id: i64) -> Option<String> {
    let mut parts = Vec::new();
    let mut current = folders.get(&folder_id);
    let mut guard = 0;
    while let Some(folder) = current {
        parts.push(folder.name.clone());
        current = folder.parent_id.and_then(|parent| folders.get(&parent));
        guard += 1;
        if guard >= 50 {
            break;
        }
    }
    parts.reverse();
    let breadcrumb = parts.join(" / ");
    (!breadcrumb.is_empty()).then_some(breadcrumb)
}

fn build_snippet(text: &str, query: &str) -> String {
    let text = text.trim();
    if text.is_empty() {
        return String::new();
    }
    let terms = query.split_whitespace().collect::<Vec<_>>();
    let anchor = if terms.len() >= 2 {
        find_case_insensitive(text, query)
    } else {
        None
    }
    .or_else(|| terms.iter().find_map(|term| find_case_insensitive(text, term)));
    let chars: Vec<char> = text.chars().collect();
    let (start, end) = match anchor {
        Some(byte_index) => {
            let char_index = text[..byte_index].chars().count();
            let start = char_index.saturating_sub(160);
            (start, (start + 320).min(chars.len()))
        }
        None => (0, 320.min(chars.len())),
    };
    let snippet = chars[start..end].iter().collect::<String>();
    let mut output = highlight(&snippet, query);
    if start > 0 {
        output.insert(0, '…');
    }
    if end < chars.len() {
        output.push('…');
    }
    output
}

fn find_case_insensitive(text: &str, query: &str) -> Option<usize> {
    find_matches(text, query).into_iter().next().map(|range| range.0)
}

fn highlight(text: &str, query: &str) -> String {
    let terms = query.split_whitespace().collect::<Vec<_>>();
    let mut ranges = if terms.len() >= 2 {
        find_matches(text, query)
    } else {
        Vec::new()
    };
    if ranges.is_empty() {
        for term in terms {
            ranges.extend(find_matches(text, term));
        }
    }
    ranges.sort_unstable();
    ranges.dedup();
    let mut output = String::new();
    let mut cursor = 0;
    for (start, end) in ranges {
        if start < cursor {
            continue;
        }
        output.push_str(&escape_html(&text[cursor..start]));
        output.push_str("<mark>");
        output.push_str(&escape_html(&text[start..end]));
        output.push_str("</mark>");
        cursor = end;
    }
    output.push_str(&escape_html(&text[cursor..]));
    output
}

fn find_matches(text: &str, needle: &str) -> Vec<(usize, usize)> {
    if needle.is_empty() {
        return Vec::new();
    }
    let needle_lower = needle.to_lowercase();
    let needle_char_count = needle.chars().count();
    let boundaries = text.char_indices().map(|(index, _)| index).collect::<Vec<_>>();
    let mut matches = Vec::new();
    let mut consumed_until = 0;
    for start in boundaries {
        if start < consumed_until {
            continue;
        }
        let suffix = &text[start..];
        let end = suffix
            .char_indices()
            .nth(needle_char_count)
            .map(|(index, _)| start + index)
            .unwrap_or(text.len());
        if text[start..end].to_lowercase() == needle_lower {
            matches.push((start, end));
            consumed_until = end;
        }
    }
    matches
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#039;")
}

use laravel::OrAbort;
use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Params, Query};
use laravel::session::Session;
use laravel::storage::{self, FileResponse};
use serde::Serialize;

use crate::models::UserRh;

#[laravel::query]
pub struct LibraryFilters {
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
    folder: Option<i32>,
    #[validate(max_length(100))]
    q: Option<String>,
}

#[derive(Serialize)]
struct Folder {
    id: i32,
    parent: Option<i32>,
    division: String,
    name: String,
}

#[derive(Serialize)]
struct Document {
    id: i32,
    folder: i32,
    title: String,
    division: String,
    filename: String,
    snippet: Option<String>,
}

#[derive(Serialize)]
struct LibraryFile {
    id: i32,
    folder: i32,
    title: String,
    extension: Option<String>,
    size_bytes: i32,
    uploader: Option<String>,
}

#[derive(Serialize)]
struct DocumentDetail {
    id: i32,
    folder: i32,
    title: String,
    division: String,
    filename: String,
    breadcrumb: String,
    uploader: Option<String>,
    created: String,
    extension: Option<String>,
    size_bytes: i32,
    tags: Option<String>,
    text: Option<String>,
    status: String,
    available: bool,
    can_edit: bool,
    sheets: Option<Vec<super::document_management::extraction::SheetPreview>>,
}

pub(super) async fn access(user: &UserRh, session: &Session) -> laravel::Result<(String, bool, Option<String>)> {
    let division = db::query!("SELECT division FROM user_rh WHERE id={user.id}::bigint")
        .select_one()
        .await?
        .and_then(|r| r.try_get::<Option<String>>("division").ok().flatten());
    let executive = division
        .as_deref()
        .is_some_and(|d| crate::http::middleware::normalize_division(d) == "executive");
    let (unit, _) = crate::http::unit_scope::selected_in_session(user, None, session, false).await?;
    Ok((unit, executive, division))
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<LibraryFilters>,
    session: Session,
) -> laravel::Result<Page> {
    let (unit, _) =
        crate::http::unit_scope::selected_in_session(&user, filters.unit.as_deref(), &session, true).await?;
    let folders = db::query!(
        r#"SELECT id,parent_id,division,name FROM document_folders
      WHERE lower(unit_code)=lower({unit})
      ORDER BY division,sort_order,name,id"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Folder> {
        Ok(Folder {
            id: r.try_get("id")?,
            parent: r.try_get("parent_id")?,
            division: r.try_get("division")?,
            name: r.try_get("name")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let files = db::query!(
        r#"SELECT id,folder_id,title,file_ext,file_size_bytes,uploaded_by_name_snapshot
        FROM document_files WHERE lower(unit_code)=lower({unit}) ORDER BY title,id"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| -> laravel::Result<LibraryFile> {
        Ok(LibraryFile {
            id: row.try_get("id")?,
            folder: row.try_get("folder_id")?,
            title: row.try_get("title")?,
            extension: row.try_get("file_ext")?,
            size_bytes: row.try_get("file_size_bytes")?,
            uploader: row.try_get("uploaded_by_name_snapshot")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let q = filters.q.unwrap_or_default().trim().to_owned();
    let folder = filters.folder;
    let docs = if q.chars().count() >= 2 {
        search_documents(&unit, &q)
            .await?
            .into_iter()
            .map(|doc| Document {
                id: doc.id,
                folder: doc.folder,
                title: doc.title,
                division: doc.division,
                filename: doc.filename,
                snippet: Some(plain_snippet(&doc.text, &q)),
            })
            .collect()
    } else if let Some(folder) = folder {
        db::query!(
            r#"SELECT id,folder_id,title,division,original_filename FROM document_files
          WHERE lower(unit_code)=lower({unit})
          AND folder_id={folder} ORDER BY title,id LIMIT 200"#
        )
        .select()
        .await?
        .into_iter()
        .map(|r| -> laravel::Result<Document> {
            Ok(Document {
                id: r.try_get("id")?,
                folder: r.try_get("folder_id")?,
                title: r.try_get("title")?,
                division: r.try_get("division")?,
                filename: r.try_get("original_filename")?,
                snippet: None,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?
    } else {
        Vec::new()
    };
    let can_manage = super::document_management::is_manager(&user);
    Ok(inertia::render(
        "DocumentLibrary",
        props! { folders, files, docs, q, folder, can_manage },
    ))
}

pub(super) fn local_path(path: &str) -> Option<&str> {
    ((path.starts_with("documents/") || path.starts_with("storage/documents/"))
        && !path
            .split('/')
            .any(|part| part == ".." || part == "." || part.is_empty())
        && !path.contains('\\'))
    .then_some(path)
}

async fn document(user: &UserRh, id: i32, session: &Session) -> laravel::Result<laravel::db::AnyRow> {
    let (unit, _, _) = access(user, session).await?;
    let row = db::query!(
        r#"SELECT id,folder_id,title,division,original_filename,extracted_text,extraction_status,file_path,
        uploaded_by_name_snapshot, to_char(created_at,'DD Mon YYYY HH24:MI') AS created_display,
        file_ext,file_size_bytes,tags
      FROM document_files WHERE id={id} AND lower(unit_code)=lower({unit})
      "#
    )
    .select_one()
    .await?;
    let Some(row) = row else {
        laravel::abort!(404);
    };
    Ok(row)
}

pub async fn show(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    session: Session,
) -> laravel::Result<Page> {
    let row = document(&user, id, &session).await?;
    let path: String = row.try_get("file_path")?;
    let available = match local_path(&path) {
        Some(path) => storage::exists(path).await?,
        None => false,
    };
    let (unit, _, division) = access(&user, &session).await?;
    let document_division: String = row.try_get("division")?;
    let can_edit = super::document_management::can_edit_document(&user, division.as_deref(), &document_division);
    let filename: String = row.try_get("original_filename")?;
    let folder: i32 = row.try_get("folder_id")?;
    let breadcrumb = db::query!(
        r#"WITH RECURSIVE parents AS (
          SELECT id,parent_id,name,ARRAY[id] AS visited,0 AS depth FROM document_folders
          WHERE id={folder} AND lower(unit_code)=lower({unit})
          UNION ALL
          SELECT f.id,f.parent_id,f.name,p.visited||f.id,p.depth+1 FROM document_folders f
          JOIN parents p ON f.id=p.parent_id
          WHERE lower(f.unit_code)=lower({unit}) AND NOT f.id=ANY(p.visited) AND p.depth<49
        ) SELECT coalesce(string_agg(name,' / ' ORDER BY depth DESC),'') AS breadcrumb FROM parents"#
    )
    .select_one()
    .await?
    .or_abort(500)?
    .try_get::<String>("breadcrumb")?;
    let extension = filename.rsplit_once('.').map(|(_, ext)| ext.to_ascii_lowercase());
    let sheets = if available && matches!(extension.as_deref(), Some("xls" | "xlsx")) {
        let bytes = storage::disk("local")?.get(local_path(&path).unwrap()).await.ok();
        match bytes {
            Some(bytes) => tokio::task::spawn_blocking(move || {
                super::document_management::extraction::spreadsheet_preview(extension.as_deref().unwrap(), &bytes)
            })
            .await
            .ok()
            .flatten(),
            None => None,
        }
    } else {
        None
    };
    let detail = DocumentDetail {
        id,
        folder,
        title: row.try_get("title")?,
        division: row.try_get("division")?,
        filename,
        breadcrumb,
        uploader: row.try_get("uploaded_by_name_snapshot")?,
        created: row.try_get("created_display")?,
        extension: row.try_get("file_ext")?,
        size_bytes: row.try_get("file_size_bytes")?,
        tags: row.try_get("tags")?,
        text: row.try_get("extracted_text")?,
        status: row.try_get("extraction_status")?,
        available,
        can_edit,
        sheets,
    };
    Ok(inertia::render("DocumentDetail", props! { detail }))
}

pub async fn file(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    session: Session,
) -> laravel::Result<FileResponse> {
    let row = document(&user, id, &session).await?;
    let path: String = row.try_get("file_path")?;
    let Some(path) = local_path(&path) else {
        laravel::abort!(404);
    };
    if !storage::exists(path).await? {
        laravel::abort!(404);
    }
    storage::response(path)
}

fn html_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#039;")
}

fn search_snippet(text: &str, query: &str) -> String {
    use regex::RegexBuilder;
    let text = text.trim();
    if text.is_empty() {
        return String::new();
    }
    let pattern = |value: &str| {
        RegexBuilder::new(&regex::escape(value))
            .case_insensitive(true)
            .build()
            .ok()
    };
    let words = query.split_whitespace().collect::<Vec<_>>();
    let phrase = pattern(query);
    let word_patterns = words.iter().filter_map(|word| pattern(word)).collect::<Vec<_>>();
    let anchor = phrase
        .as_ref()
        .and_then(|p| p.find(text))
        .or_else(|| word_patterns.iter().find_map(|p| p.find(text)))
        .map(|m| m.start())
        .unwrap_or(0);
    let anchor_chars = text[..anchor].chars().count();
    let start = anchor_chars.saturating_sub(160);
    let snippet: String = text.chars().skip(start).take(320).collect();
    let has_more = text.chars().skip(start + 320).next().is_some();
    let phrase_in_snippet = phrase.as_ref().is_some_and(|p| p.is_match(&snippet));
    let mut ranges = Vec::new();
    if phrase_in_snippet {
        if let Some(p) = phrase {
            ranges.extend(p.find_iter(&snippet).map(|m| (m.start(), m.end())));
        }
    } else {
        for p in word_patterns {
            ranges.extend(p.find_iter(&snippet).map(|m| (m.start(), m.end())));
        }
    }
    ranges.sort_unstable();
    let mut result = if start > 0 { "…".to_owned() } else { String::new() };
    let mut offset = 0;
    for (first, last) in ranges {
        if first < offset {
            continue;
        }
        result.push_str(&html_escape(&snippet[offset..first]));
        result.push_str("<mark>");
        result.push_str(&html_escape(&snippet[first..last]));
        result.push_str("</mark>");
        offset = last;
    }
    result.push_str(&html_escape(&snippet[offset..]));
    if has_more {
        result.push('…');
    }
    result
}

struct SearchDocument {
    id: i32,
    folder: i32,
    title: String,
    division: String,
    filename: String,
    ext: String,
    text: String,
}

fn plain_snippet(text: &str, query: &str) -> String {
    use regex::RegexBuilder;
    let text = text.trim();
    let find = |term: &str| {
        RegexBuilder::new(&regex::escape(term))
            .case_insensitive(true)
            .build()
            .ok()
            .and_then(|re| re.find(text).map(|m| m.start()))
    };
    let anchor = find(query)
        .or_else(|| query.split_whitespace().find_map(find))
        .unwrap_or(0);
    let start = text[..anchor].chars().count().saturating_sub(160);
    let mut snippet = if start > 0 { "…".to_owned() } else { String::new() };
    snippet.extend(text.chars().skip(start).take(320));
    if text.chars().skip(start + 320).next().is_some() {
        snippet.push('…');
    }
    snippet
}

async fn search_documents(unit: &str, q: &str) -> laravel::Result<Vec<SearchDocument>> {
    let phrase = q.split_whitespace().count() > 1;
    let mut ids = std::collections::HashSet::new();
    let mut matches = Vec::new();
    for mode in ["phrase", "prefix", "substring"] {
        if mode == "phrase" && !phrase || mode == "prefix" && !matches.is_empty() {
            continue;
        }
        let rows = db::query!(
            r#"WITH query AS (
            SELECT ems_document_fulltext_tokens({q}) AS terms
          ), term_stats AS (
            SELECT term, coalesce((SELECT greatest(1,source_estimated_rows +
                (SELECT count(*) FROM document_files)-source_rows)
                FROM document_search_statistics WHERE id=1),count(*)) AS total,
              count(*) FILTER (WHERE strpos(' '||fulltext_tokens||' ', ' '||term||
                CASE WHEN {mode}='phrase' THEN ' ' ELSE '' END)>0) AS frequency
            FROM document_files CROSS JOIN query
            CROSS JOIN LATERAL unnest(string_to_array(nullif(terms,''),' ')) term
            GROUP BY term
          ), docs AS (
            SELECT id,folder_id,title,division,original_filename,file_ext,tags,extracted_text,
              created_at,updated_at,fulltext_tokens
            FROM document_files WHERE lower(unit_code)=lower({unit})
              AND extraction_status IN ('done','manual')
          )
          SELECT docs.*, CASE WHEN {mode}='substring' THEN 0 ELSE coalesce((
            SELECT sum(regexp_count(' '||docs.fulltext_tokens||' ', ' '||term||
              CASE WHEN {mode}='phrase' THEN '(?= )' ELSE '' END)
              * power(ln(greatest(1,total)::float8/greatest(1,frequency)),2)) FROM term_stats
          ),0) END AS rank FROM docs CROSS JOIN query
          WHERE CASE WHEN {mode}='substring' THEN
              strpos(lower(title),lower({q}))>0 OR strpos(lower(coalesce(extracted_text,'')),lower({q}))>0
              OR strpos(lower(coalesce(tags,'')),lower({q}))>0
            WHEN {mode}='phrase' THEN terms<>'' AND strpos(' '||fulltext_tokens||' ',' '||terms||' ')>0
            ELSE terms<>'' AND NOT EXISTS (
              SELECT 1 FROM term_stats WHERE strpos(' '||docs.fulltext_tokens,' '||term)=0
            ) END
          ORDER BY rank DESC,
            CASE WHEN {mode}='substring' THEN updated_at END DESC NULLS LAST,created_at DESC,id ASC LIMIT 20"#
        )
        .select()
        .await?;
        for row in rows {
            let id: i32 = row.try_get("id")?;
            if ids.insert(id) && matches.len() < 20 {
                matches.push(SearchDocument {
                    id,
                    folder: row.try_get("folder_id")?,
                    title: row.try_get("title")?,
                    division: row.try_get("division")?,
                    filename: row.try_get("original_filename")?,
                    ext: row.try_get::<Option<String>>("file_ext")?.unwrap_or_default(),
                    text: row.try_get::<Option<String>>("extracted_text")?.unwrap_or_default(),
                });
            }
        }
    }
    Ok(matches)
}

pub async fn search(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<LibraryFilters>,
    session: Session,
) -> laravel::Result<laravel::prelude::Json<serde_json::Value>> {
    use laravel::prelude::Json;
    use serde_json::json;
    let q = filters.q.unwrap_or_default().trim().to_owned();
    if q.chars().count() < 2 {
        return Ok(Json(json!({"items":[]})));
    }
    let (unit, _, _) = access(&user, &session).await?;
    let matches = search_documents(&unit, &q).await?;
    let folders = db::query!("SELECT id,parent_id,name FROM document_folders WHERE lower(unit_code)=lower({unit})")
        .select()
        .await?;
    let mut by_id = std::collections::HashMap::new();
    for folder in folders {
        by_id.insert(
            folder.try_get::<i32>("id")?,
            (
                folder.try_get::<Option<i32>>("parent_id")?,
                folder.try_get::<String>("name")?,
            ),
        );
    }
    let items = matches
        .into_iter()
        .map(|doc| {
            let SearchDocument {
                id,
                folder,
                title,
                division,
                ext,
                text,
                ..
            } = doc;
            let mut current = Some(folder);
            let mut parts = Vec::new();
            for _ in 0..50 {
                let Some((parent, name)) = current.and_then(|id| by_id.get(&id)) else {
                    break;
                };
                parts.push(name.clone());
                current = *parent;
            }
            parts.reverse();
            let breadcrumb = if parts.is_empty() {
                division.clone()
            } else {
                parts.join(" / ")
            };
            json!({"id":id,"title":title,"division":division,"breadcrumb":breadcrumb,"ext":ext,
            "snippet":search_snippet(&text,&q)})
        })
        .collect::<Vec<_>>();
    Ok(Json(json!({"items":items})))
}

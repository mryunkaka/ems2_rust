pub(crate) mod extraction;
mod legacy_word;

use laravel::auth::Authenticated;
use laravel::db;
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Params, Redirect, Valid};
use laravel::session::Session;
use laravel::storage;
use laravel::validation::invalid;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::http::handlers::document_library::{access, local_path};
use crate::models::UserRh;

#[laravel::input]
#[validate(authenticated)]
pub struct UploadDocument {
    #[validate(required, min_value(1))]
    folder_id: i32,
    #[validate(required, max_length(255))]
    title: String,
    #[validate(max_length(255))]
    tags: Option<String>,
    #[validate(max_length(100000))]
    manual_content: Option<String>,
    #[validate(required, max_kilobytes(10240))]
    document: UploadedFile,
}

#[laravel::input]
#[validate(authenticated)]
pub struct EditDocument {
    #[validate(required, max_length(255))]
    title: String,
    #[validate(max_length(255))]
    tags: Option<String>,
    #[validate(max_length(100000))]
    manual_content: Option<String>,
    #[validate(max_kilobytes(10240))]
    document: Option<UploadedFile>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct FolderInput {
    #[validate(required, max_length(150))]
    name: String,
    parent_id: Option<i32>,
    #[validate(max_length(60))]
    division: Option<String>,
    #[validate(max_length(255))]
    description: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct MoveFolder {
    parent_id: Option<i32>,
    #[validate(max_length(60))]
    division: Option<String>,
}

#[derive(Serialize)]
struct Folder {
    id: i32,
    parent: Option<i32>,
    division: String,
    name: String,
}
#[derive(Serialize)]
struct ManagedDocument {
    id: i32,
    folder: i32,
    division: String,
    title: String,
    tags: Option<String>,
    status: String,
    manual: Option<String>,
}
#[derive(Serialize)]
struct Activity {
    action: String,
    note: Option<String>,
    actor: Option<String>,
    date: String,
}

pub(super) fn is_manager(user: &UserRh) -> bool {
    matches!(
        crate::http::middleware::normalize_role(&user.role).as_str(),
        "probation manager" | "assisten manager" | "lead manager" | "head manager" | "vice director" | "director"
    )
}

pub(super) fn can_edit_document(user: &UserRh, own_division: Option<&str>, document_division: &str) -> bool {
    if !is_manager(user) {
        return false;
    }
    let own = crate::http::middleware::normalize_division(own_division.unwrap_or_default());
    own == "executive" || own == crate::http::middleware::normalize_division(document_division)
}

async fn management_access(user: &UserRh, session: &Session) -> laravel::Result<(String, bool, Option<String>)> {
    if !is_manager(user) {
        laravel::abort!(403);
    }
    access(user, session).await
}

async fn executive_access(user: &UserRh, session: &Session) -> laravel::Result<(String, bool, Option<String>)> {
    let access = management_access(user, session).await?;
    if !access.1 {
        laravel::abort!(403);
    }
    Ok(access)
}

async fn folder_division(id: i32, unit: &str, all: bool, division: Option<&str>) -> laravel::Result<Option<String>> {
    let row = db::query!(
        r#"SELECT division FROM document_folders WHERE id={id} AND lower(unit_code)=lower({unit})
      AND ({all} OR lower(division)=lower({division}::text))"#
    )
    .select_one()
    .await?;
    Ok(row.and_then(|r| r.try_get("division").ok()))
}

#[laravel::query]
pub struct ManagementFilters {
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
    browse_folder: Option<i32>,
    edit: Option<i32>,
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    laravel::prelude::Query(filters): laravel::prelude::Query<ManagementFilters>,
    session: Session,
) -> laravel::Result<Page> {
    let (_, all, division) = management_access(&user, &session).await?;
    let (unit, _) =
        crate::http::unit_scope::selected_in_session(&user, filters.unit.as_deref(), &session, true).await?;
    let folders = db::query!(
        r#"SELECT id,parent_id,division,name FROM document_folders
      WHERE lower(unit_code)=lower({unit}) AND ({all} OR lower(division)=lower({division}::text))
      ORDER BY division,sort_order,name"#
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
    let documents = db::query!(
        r#"SELECT id,folder_id,division,title,tags,extraction_status,
      CASE WHEN extraction_status='manual' THEN extracted_text ELSE NULL END AS manual
      FROM document_files WHERE lower(unit_code)=lower({unit}) AND ({all} OR lower(division)=lower({division}::text))
      ORDER BY division,created_at DESC,id DESC"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<ManagedDocument> {
        Ok(ManagedDocument {
            id: r.try_get("id")?,
            folder: r.try_get("folder_id")?,
            division: r.try_get("division")?,
            title: r.try_get("title")?,
            tags: r.try_get("tags")?,
            status: r.try_get("extraction_status")?,
            manual: r.try_get("manual")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let activity = db::query!(
        r#"SELECT action,note,actor_name_snapshot,created_at::text AS date FROM document_activity_logs
      WHERE lower(unit_code)=lower({unit}) AND ({all} OR lower(division)=lower({division}::text))
      ORDER BY created_at DESC,id DESC LIMIT 100"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Activity> {
        Ok(Activity {
            action: r.try_get("action")?,
            note: r.try_get("note")?,
            actor: r.try_get("actor_name_snapshot")?,
            date: r.try_get("date")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let divisions = db::query!(
        r#"SELECT division FROM (
          SELECT division FROM document_folders WHERE lower(unit_code)=lower({unit})
          UNION SELECT division FROM user_rh WHERE lower(coalesce(unit_code,'roxwood'))=lower({unit})
        ) d WHERE nullif(trim(division),'') IS NOT NULL ORDER BY division"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| r.try_get::<String>("division"))
    .collect::<Result<Vec<_>, _>>()?;
    let edit = filters.edit.filter(|id| documents.iter().any(|doc| doc.id == *id));
    let browse_folder = filters
        .browse_folder
        .filter(|id| folders.iter().any(|folder| folder.id == *id));
    let divisions = if all { divisions } else { division.into_iter().collect() };
    Ok(inertia::render(
        "DocumentManagement",
        props! { folders, documents, activity, divisions, all, browse_folder, edit },
    ))
}

struct Prepared {
    path: String,
    name: String,
    ext: String,
    mime: String,
    size: i64,
    hash: String,
    text: Option<String>,
    status: String,
}

async fn prepare(file: UploadedFile, manual: Option<&str>) -> laravel::Result<Prepared> {
    let name = file
        .client_name()
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("document")
        .chars()
        .filter(|c| !c.is_control())
        .take(255)
        .collect::<String>();
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    let bytes = match file.bytes().await {
        Ok(b) => b,
        Err(_) => {
            laravel::abort!(422);
        }
    };
    if bytes.len() > 10 * 1024 * 1024 {
        invalid!(document => "Ukuran dokumen maksimal 10 MB.");
    }
    let (valid, mime) = match ext.as_str() {
        "pdf" => (bytes.starts_with(b"%PDF-"), "application/pdf"),
        "doc" | "xls" => (bytes.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]), "application/octet-stream"),
        "docx" | "xlsx" | "odt" => (bytes.starts_with(b"PK\x03\x04"), "application/zip"),
        "txt" | "md" | "csv" | "json" | "xml" | "log" | "ini" => {
            (!bytes.contains(&0) && std::str::from_utf8(&bytes).is_ok(), "text/plain")
        }
        _ => (false, ""),
    };
    if !valid {
        invalid!(document => "Format dokumen tidak didukung atau isi file tidak sesuai.");
    }
    let is_text = matches!(ext.as_str(), "txt" | "md" | "csv" | "json" | "xml" | "log" | "ini");
    let manual = manual.map(str::trim).filter(|s| !s.is_empty());
    let (bytes, extracted) = if is_text {
        let extracted = extraction::extract(&ext, &bytes);
        (bytes, extracted)
    } else {
        let extension = ext.clone();
        match tokio::task::spawn_blocking(move || {
            let extracted = extraction::extract(&extension, &bytes);
            (bytes, extracted)
        })
        .await
        {
            Ok(result) => result,
            Err(_) => {
                laravel::abort!(500);
            }
        }
    };
    let status = if extracted.is_some() {
        "done"
    } else if manual.is_some() {
        "manual"
    } else {
        "failed"
    };
    let text = extracted.or_else(|| manual.map(str::to_owned));
    let mut random = [0u8; 16];
    if getrandom::fill(&mut random).is_err() {
        laravel::abort!(500);
    }
    let hash = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let token = random.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let path = format!("documents/{token}.{ext}");
    storage::disk("local")?.put(&path, bytes.as_slice()).await?;
    Ok(Prepared {
        path,
        name,
        ext,
        mime: mime.into(),
        size: bytes.len() as i64,
        hash,
        text,
        status: status.into(),
    })
}

async fn log(
    unit: &str,
    division: &str,
    doc: Option<i32>,
    folder: Option<i32>,
    action: &str,
    note: &str,
    user: &UserRh,
) -> laravel::Result<()> {
    db::query!(
        r#"INSERT INTO document_activity_logs
      (unit_code,division,document_id,folder_id,action,note,actor_user_id,actor_name_snapshot)
      VALUES ({unit},{division},{doc},{folder},{action},{note},{user.id}::bigint,{user.full_name})"#
    )
    .statement()
    .await?;
    Ok(())
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Valid(form): Valid<UploadDocument>,
) -> laravel::Result<Redirect> {
    store_for(&user, &session, form).await
}

async fn store_for(user: &UserRh, session: &Session, form: UploadDocument) -> laravel::Result<Redirect> {
    let (unit, all, division) = management_access(&user, &session).await?;
    let Some(division) = folder_division(form.folder_id, &unit, all, division.as_deref()).await? else {
        laravel::abort!(403);
    };
    let file = prepare(form.document, form.manual_content.as_deref()).await?;
    let result=db::query!(r#"INSERT INTO document_files
      (unit_code,folder_id,division,title,original_filename,file_path,file_ext,mime_type,file_size_bytes,
        source_file_sha256,tags,extracted_text,extraction_status,uploaded_by,uploaded_by_name_snapshot)
      VALUES ({unit},{form.folder_id},{division},{form.title},{file.name},{file.path},{file.ext},{file.mime},{file.size},
        {file.hash},{form.tags},{file.text},{file.status},{user.id}::bigint,{user.full_name}) RETURNING id"#).select_one().await;
    let row = match result {
        Ok(Some(row)) => row,
        Ok(None) => {
            let _ = storage::disk("local")?.delete(&file.path).await;
            laravel::abort!(500);
        }
        Err(error) => {
            let _ = storage::disk("local")?.delete(&file.path).await;
            return Err(error);
        }
    };
    let id: i32 = row.try_get("id")?;
    log(
        &unit,
        &division,
        Some(id),
        Some(form.folder_id),
        "uploaded",
        &form.title,
        &user,
    )
    .await?;
    let message = if matches!(file.status.as_str(), "failed" | "unsupported") {
        "Dokumen berhasil diunggah, tetapi teks belum dapat diekstrak. Isi dokumen manual agar dapat dicari."
    } else {
        "Dokumen berhasil diunggah."
    };
    Ok(Redirect::to("/dashboard/document-management").with("status", message))
}

async fn managed_document(user: &UserRh, session: &Session, id: i32) -> laravel::Result<laravel::db::AnyRow> {
    let (unit, all, division) = management_access(user, session).await?;
    let row = db::query!(
        r#"SELECT id,folder_id,division,file_path,file_ext,extracted_text,extraction_status FROM document_files
      WHERE id={id} AND lower(unit_code)=lower({unit}) AND ({all} OR lower(division)=lower({division}::text))"#
    )
    .select_one()
    .await?;
    let Some(row) = row else {
        laravel::abort!(404);
    };
    Ok(row)
}

pub async fn extract_text(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    session: Session,
) -> laravel::Result<Redirect> {
    let row = managed_document(&user, &session, id).await?;
    let path: String = row.try_get("file_path")?;
    let extension: Option<String> = row.try_get("file_ext")?;
    let Some(path) = local_path(&path) else {
        laravel::abort!(404);
    };
    let extension = extension
        .or_else(|| path.rsplit_once('.').map(|(_, ext)| ext.to_ascii_lowercase()))
        .unwrap_or_default();
    let bytes = match storage::disk("local")?.get(path).await {
        Ok(bytes) => bytes,
        Err(_) => {
            return Ok(Redirect::to("/dashboard/document-management").with("status", "Berkas dokumen tidak tersedia."));
        }
    };
    let extracted = tokio::task::spawn_blocking(move || extraction::extract(&extension, &bytes))
        .await
        .ok()
        .flatten();
    let Some(text) = extracted else {
        return Ok(Redirect::to("/dashboard/document-management")
            .with("status", "Teks tidak dapat diekstrak. Isi manual tetap disimpan."));
    };
    db::query!(
        "UPDATE document_files SET extracted_text={text},extraction_status='done',updated_at=CURRENT_TIMESTAMP WHERE id={id}"
    )
    .statement()
    .await?;
    let (unit, _, _) = management_access(&user, &session).await?;
    let division: String = row.try_get("division")?;
    let folder: i32 = row.try_get("folder_id")?;
    log(
        &unit,
        &division,
        Some(id),
        Some(folder),
        "edited",
        "Ekstraksi teks",
        &user,
    )
    .await?;
    Ok(Redirect::to("/dashboard/document-management").with("status", "Teks dokumen berhasil diperbarui."))
}

pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    session: Session,
    Valid(form): Valid<EditDocument>,
) -> laravel::Result<Redirect> {
    update_for(&user, &session, id, form).await
}

async fn update_for(user: &UserRh, session: &Session, id: i32, form: EditDocument) -> laravel::Result<Redirect> {
    let row = managed_document(user, session, id).await?;
    let (unit, _, _) = management_access(user, session).await?;
    let division: String = row.try_get("division")?;
    let folder: i32 = row.try_get("folder_id")?;
    let old: String = row.try_get("file_path")?;
    let old_status: String = row.try_get("extraction_status")?;
    if matches!(old_status.as_str(), "failed" | "unsupported")
        && form.manual_content.as_deref().is_none_or(|s| s.trim().is_empty())
    {
        invalid!(manual_content => "Isi dokumen manual wajib diisi karena ekstraksi sebelumnya gagal.");
    }
    let replacement = match form.document {
        Some(file) => Some(prepare(file, form.manual_content.as_deref()).await?),
        None => None,
    };
    let path = replacement.as_ref().map(|f| f.path.as_str()).unwrap_or(&old);
    let name = replacement.as_ref().map(|f| f.name.as_str());
    let ext = replacement.as_ref().map(|f| f.ext.as_str());
    let mime = replacement.as_ref().map(|f| f.mime.as_str());
    let size = replacement.as_ref().map(|f| f.size);
    let hash = replacement.as_ref().map(|f| f.hash.as_str());
    let text = replacement
        .as_ref()
        .and_then(|f| f.text.as_deref())
        .or_else(|| form.manual_content.as_deref().filter(|s| !s.trim().is_empty()));
    let status = if let Some(f) = &replacement {
        Some(f.status.as_str())
    } else if text.is_some() {
        Some("manual")
    } else {
        None
    };
    let replacing = replacement.is_some();
    let result=db::query!(r#"UPDATE document_files SET title={form.title},tags={form.tags},file_path={path},
      original_filename=coalesce({name},original_filename),file_ext=coalesce({ext},file_ext),mime_type=coalesce({mime},mime_type),
      file_size_bytes=coalesce({size},file_size_bytes),source_file_sha256=coalesce({hash},source_file_sha256),
      extracted_text=CASE WHEN {replacing} THEN {text} ELSE coalesce({text},extracted_text) END,
      extraction_status=coalesce({status},extraction_status),updated_at=CURRENT_TIMESTAMP WHERE id={id}"#).statement().await;
    if let Err(error) = result {
        if let Some(file) = replacement {
            let _ = storage::disk("local")?.delete(&file.path).await;
        }
        return Err(error);
    }
    if replacement.is_some()
        && let Some(path) = local_path(&old)
    {
        let _ = storage::disk("local")?.delete(path).await;
    }
    log(
        &unit,
        &division,
        Some(id),
        Some(folder),
        if replacement.is_some() { "replaced" } else { "edited" },
        &form.title,
        &user,
    )
    .await?;
    Ok(Redirect::to("/dashboard/document-management").with("status", "Dokumen berhasil diperbarui."))
}

pub async fn destroy(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    session: Session,
) -> laravel::Result<Redirect> {
    destroy_for(&user, &session, id).await
}

async fn destroy_for(user: &UserRh, session: &Session, id: i32) -> laravel::Result<Redirect> {
    let row = managed_document(user, session, id).await?;
    let (unit, _, _) = management_access(user, session).await?;
    let division: String = row.try_get("division")?;
    let folder: i32 = row.try_get("folder_id")?;
    let path: String = row.try_get("file_path")?;
    db::query!("DELETE FROM document_files WHERE id={id}")
        .statement()
        .await?;
    log(
        &unit,
        &division,
        Some(id),
        Some(folder),
        "deleted",
        "Dokumen dihapus",
        &user,
    )
    .await?;
    if let Some(path) = local_path(&path) {
        let _ = storage::disk("local")?.delete(path).await;
    }
    Ok(Redirect::to("/dashboard/document-management").with("status", "Dokumen berhasil dihapus."))
}

async fn target_division(
    unit: &str,
    all: bool,
    own: Option<&str>,
    parent: Option<i32>,
    requested: Option<&str>,
) -> laravel::Result<Option<String>> {
    if let Some(parent) = parent.filter(|id| *id > 0) {
        return folder_division(parent, unit, all, own).await;
    }
    let chosen = if all { requested } else { own };
    let Some(chosen) = chosen.filter(|s| !s.trim().is_empty()) else {
        return Ok(None);
    };
    if !all {
        return Ok(Some(chosen.to_owned()));
    }
    let row = db::query!(
        r#"SELECT division FROM (
      SELECT division FROM document_folders WHERE lower(unit_code)=lower({unit})
      UNION SELECT division FROM user_rh WHERE lower(coalesce(unit_code,'roxwood'))=lower({unit})
      ) d WHERE lower(division)=lower({chosen}) LIMIT 1"#
    )
    .select_one()
    .await?;
    Ok(row.and_then(|r| r.try_get("division").ok()))
}

pub async fn create_folder(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Valid(form): Valid<FolderInput>,
) -> laravel::Result<Redirect> {
    create_folder_for(&user, &session, form).await
}

async fn create_folder_for(user: &UserRh, session: &Session, form: FolderInput) -> laravel::Result<Redirect> {
    let (unit, all, own) = executive_access(&user, &session).await?;
    let parent = form.parent_id.filter(|id| *id > 0);
    let Some(division) = target_division(&unit, all, own.as_deref(), parent, form.division.as_deref()).await? else {
        laravel::abort!(403);
    };
    let row = db::query!(
        r#"INSERT INTO document_folders (unit_code,division,parent_id,name,description,created_by,created_by_name_snapshot)
      VALUES ({unit},{division},{parent},{form.name},{form.description},{user.id}::bigint,{user.full_name}) RETURNING id"#
    )
    .select_one()
    .await?;
    let Some(row) = row else {
        laravel::abort!(500);
    };
    let id: i32 = row.try_get("id")?;
    log(&unit, &division, None, Some(id), "folder_created", &form.name, &user).await?;
    Ok(Redirect::to("/dashboard/document-management").with("status", "Folder berhasil dibuat."))
}

pub async fn rename_folder(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    session: Session,
    Valid(form): Valid<FolderInput>,
) -> laravel::Result<Redirect> {
    rename_folder_for(&user, &session, id, form).await
}

async fn rename_folder_for(user: &UserRh, session: &Session, id: i32, form: FolderInput) -> laravel::Result<Redirect> {
    let (unit, all, own) = executive_access(&user, &session).await?;
    let Some(division) = folder_division(id, &unit, all, own.as_deref()).await? else {
        laravel::abort!(404);
    };
    db::query!("UPDATE document_folders SET name={form.name} WHERE id={id}")
        .statement()
        .await?;
    log(&unit, &division, None, Some(id), "folder_renamed", &form.name, &user).await?;
    Ok(Redirect::to("/dashboard/document-management").with("status", "Nama folder diperbarui."))
}

pub async fn move_folder(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    session: Session,
    Valid(form): Valid<MoveFolder>,
) -> laravel::Result<Redirect> {
    move_folder_for(&user, &session, id, form).await
}

async fn move_folder_for(user: &UserRh, session: &Session, id: i32, form: MoveFolder) -> laravel::Result<Redirect> {
    let (unit, all, own) = executive_access(&user, &session).await?;
    let Some(_) = folder_division(id, &unit, all, own.as_deref()).await? else {
        laravel::abort!(404);
    };
    let parent = form.parent_id.filter(|id| *id > 0);
    let Some(division) = target_division(&unit, all, own.as_deref(), parent, form.division.as_deref()).await? else {
        laravel::abort!(403);
    };
    let changed = db::transaction(async |tx| {
        db::query!(
            tx,
            "SELECT id FROM document_folders WHERE lower(unit_code)=lower({unit}) ORDER BY id FOR UPDATE"
        )
        .select()
        .await?;
        let invalid = db::query!(
            tx,
            r#"WITH RECURSIVE subtree AS (
          SELECT id FROM document_folders WHERE id={id}
          UNION SELECT f.id FROM document_folders f JOIN subtree s ON f.parent_id=s.id
          WHERE lower(f.unit_code)=lower({unit}))
          SELECT id FROM subtree WHERE id={parent}::integer"#
        )
        .select_one()
        .await?;
        if invalid.is_some() {
            return Ok(false);
        }
        db::query!(tx, "UPDATE document_folders SET parent_id={parent} WHERE id={id}")
            .statement()
            .await?;
        db::query!(
            tx,
            r#"WITH RECURSIVE subtree AS (SELECT id FROM document_folders WHERE id={id}
          UNION SELECT f.id FROM document_folders f JOIN subtree s ON f.parent_id=s.id
          WHERE lower(f.unit_code)=lower({unit}))
          UPDATE document_folders SET division={division} WHERE id IN (SELECT id FROM subtree)"#
        )
        .statement()
        .await?;
        db::query!(
            tx,
            r#"WITH RECURSIVE subtree AS (SELECT id FROM document_folders WHERE id={id}
          UNION SELECT f.id FROM document_folders f JOIN subtree s ON f.parent_id=s.id
          WHERE lower(f.unit_code)=lower({unit}))
          UPDATE document_files SET division={division} WHERE folder_id IN (SELECT id FROM subtree)
          AND lower(unit_code)=lower({unit})"#
        )
        .statement()
        .await?;
        Ok(true)
    })
    .await?;
    if !changed {
        invalid!(parent_id => "Folder tidak dapat dipindahkan ke dirinya atau turunannya.");
    }
    log(
        &unit,
        &division,
        None,
        Some(id),
        "folder_moved",
        "Folder dipindahkan",
        &user,
    )
    .await?;
    Ok(Redirect::to("/dashboard/document-management").with("status", "Folder berhasil dipindahkan."))
}

pub async fn delete_folder(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    session: Session,
) -> laravel::Result<Redirect> {
    delete_folder_for(&user, &session, id, false).await
}

async fn delete_folder_for(user: &UserRh, session: &Session, id: i32, force: bool) -> laravel::Result<Redirect> {
    let (unit, _, _) = executive_access(user, session).await?;
    let result = db::transaction(async |tx| {
        db::query!(tx, "SELECT id FROM document_folders WHERE lower(unit_code)=lower({unit}) ORDER BY id FOR UPDATE")
            .select().await?;
        let rows = db::query!(tx, r#"WITH RECURSIVE subtree AS (
            SELECT id,0 AS depth,ARRAY[id] AS visited FROM document_folders WHERE id={id} AND lower(unit_code)=lower({unit})
            UNION ALL SELECT f.id,s.depth+1,s.visited||f.id FROM document_folders f JOIN subtree s ON f.parent_id=s.id
            WHERE lower(f.unit_code)=lower({unit}) AND NOT f.id=ANY(s.visited))
            SELECT id,depth FROM subtree ORDER BY depth DESC,id"#).select().await?;
        if rows.is_empty() {
            laravel::abort!(404);
        }
        let mut ids = Vec::new();
        for row in rows {
            ids.push(row.try_get::<i32>("id")?);
        }
        let mut paths = Vec::new();
        let mut division = String::new();
        for folder in &ids {
            let row = db::query!(tx, "SELECT division FROM document_folders WHERE id={folder}").select_one().await?.unwrap();
            division = row.try_get("division")?;
            let docs = db::query!(tx, "SELECT file_path FROM document_files WHERE folder_id={folder} AND lower(unit_code)=lower({unit})").select().await?;
            if !force && (ids.len() > 1 || !docs.is_empty()) {
                invalid!(name => "Folder tidak kosong. Gunakan hapus paksa untuk menghapus seluruh isinya.");
            }
            for doc in docs {
                paths.push(doc.try_get::<String>("file_path")?);
            }
            db::query!(tx, "DELETE FROM document_files WHERE folder_id={folder} AND lower(unit_code)=lower({unit})").statement().await?;
            db::query!(tx, "DELETE FROM document_folders WHERE id={folder} AND lower(unit_code)=lower({unit})").statement().await?;
        }
        let note = format!("Folder dihapus: {} folder, {} dokumen.", ids.len(), paths.len());
        db::query!(tx, "INSERT INTO document_activity_logs (unit_code,division,folder_id,action,note,actor_user_id,actor_name_snapshot) VALUES ({unit},{division},{id},'folder_deleted',{note},{user.id}::bigint,{user.full_name})").statement().await?;
        Ok(paths)
    }).await?;
    let disk = storage::disk("local")?;
    for path in result {
        if let Some(path) = local_path(&path) {
            let _ = disk.delete(path).await;
        }
    }
    Ok(Redirect::to("/dashboard/document-management").with("status", "Folder berhasil dihapus."))
}

async fn move_document_for(user: &UserRh, session: &Session, id: i32, target: i32) -> laravel::Result<Redirect> {
    let (unit, _, _) = executive_access(user, session).await?;
    managed_document(user, session, id).await?;
    let changed = db::transaction(async |tx| {
        let target_row = db::query!(tx, "SELECT division FROM document_folders WHERE id={target} AND lower(unit_code)=lower({unit}) FOR UPDATE").select_one().await?;
        let Some(target_row) = target_row else { return Ok(false); };
        let division: String = target_row.try_get("division")?;
        let updated = db::query!(tx, "UPDATE document_files SET folder_id={target},division={division},updated_at=CURRENT_TIMESTAMP WHERE id={id} AND lower(unit_code)=lower({unit}) RETURNING id").select_one().await?;
        if updated.is_none() { return Ok(false); }
        db::query!(tx, "INSERT INTO document_activity_logs (unit_code,division,document_id,folder_id,action,note,actor_user_id,actor_name_snapshot) VALUES ({unit},{division},{id},{target},'moved','Dokumen dipindahkan',{user.id}::bigint,{user.full_name})").statement().await?;
        Ok(true)
    }).await?;
    if !changed {
        laravel::abort!(404);
    }
    Ok(Redirect::to("/dashboard/document-management").with("status", "Dokumen berhasil dipindahkan."))
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyDocumentAction {
    #[validate(required, max_length(40))]
    action: String,
    document_id: Option<i32>,
    folder_id: Option<i32>,
    parent_id: Option<i32>,
    target_folder_id: Option<i32>,
    target_parent_id: Option<i32>,
    force: Option<i32>,
    #[validate(max_length(255))]
    title: Option<String>,
    #[validate(max_length(255))]
    tags: Option<String>,
    #[validate(max_length(100000))]
    manual_content: Option<String>,
    #[validate(max_length(150))]
    name: Option<String>,
    #[validate(max_length(255))]
    description: Option<String>,
    #[validate(max_length(60))]
    division: Option<String>,
    #[validate(max_kilobytes(10240))]
    document: Option<UploadedFile>,
}

pub async fn legacy_action(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Valid(form): Valid<LegacyDocumentAction>,
) -> laravel::Result<Redirect> {
    management_access(&user, &session).await?;
    match form.action.as_str() {
        "upload" => {
            let Some(folder_id) = form.folder_id.filter(|id| *id > 0) else {
                invalid!(folder_id => "Folder tujuan wajib dipilih.");
            };
            let Some(document) = form.document else {
                invalid!(document => "File dokumen wajib dipilih.");
            };
            let Some(title) = form.title.filter(|s| !s.trim().is_empty()) else {
                invalid!(title => "Judul dokumen wajib diisi.");
            };
            store_for(
                &user,
                &session,
                UploadDocument {
                    folder_id,
                    title,
                    tags: form.tags,
                    manual_content: form.manual_content,
                    document,
                },
            )
            .await
        }
        "edit_document" => {
            let Some(id) = form.document_id.filter(|id| *id > 0) else {
                invalid!(document_id => "ID dokumen tidak valid.");
            };
            let Some(title) = form.title.filter(|s| !s.trim().is_empty()) else {
                invalid!(title => "Judul dokumen wajib diisi.");
            };
            update_for(
                &user,
                &session,
                id,
                EditDocument {
                    title,
                    tags: form.tags,
                    manual_content: form.manual_content,
                    document: form.document,
                },
            )
            .await
        }
        "delete_document" => {
            let Some(id) = form.document_id.filter(|id| *id > 0) else {
                invalid!(document_id => "ID dokumen tidak valid.");
            };
            destroy_for(&user, &session, id).await
        }
        "move_document" => {
            let (Some(id), Some(target)) = (
                form.document_id.filter(|id| *id > 0),
                form.target_folder_id.filter(|id| *id > 0),
            ) else {
                invalid!(document_id => "Dokumen dan folder tujuan wajib dipilih.");
            };
            move_document_for(&user, &session, id, target).await
        }
        "create_folder" | "rename_folder" | "move_folder" => {
            let name = form.name.unwrap_or_default();
            if name.trim().is_empty() && action_needs_name(&form.action) {
                invalid!(name => "Nama folder wajib diisi.");
            }
            let folder = FolderInput {
                name,
                parent_id: form.parent_id,
                division: form.division.clone(),
                description: form.description,
            };
            match form.action.as_str() {
                "create_folder" => create_folder_for(&user, &session, folder).await,
                "rename_folder" => {
                    let Some(id) = form.folder_id.filter(|id| *id > 0) else {
                        invalid!(folder_id => "ID folder tidak valid.");
                    };
                    rename_folder_for(&user, &session, id, folder).await
                }
                _ => {
                    let Some(id) = form.folder_id.filter(|id| *id > 0) else {
                        invalid!(folder_id => "ID folder tidak valid.");
                    };
                    move_folder_for(
                        &user,
                        &session,
                        id,
                        MoveFolder {
                            parent_id: form.target_parent_id,
                            division: form.division,
                        },
                    )
                    .await
                }
            }
        }
        "delete_folder" => {
            let Some(id) = form.folder_id.filter(|id| *id > 0) else {
                invalid!(folder_id => "ID folder tidak valid.");
            };
            delete_folder_for(&user, &session, id, form.force == Some(1)).await
        }
        _ => {
            invalid!(action => "Aksi dokumen tidak dikenal.");
        }
    }
}

fn action_needs_name(action: &str) -> bool {
    matches!(action, "create_folder" | "rename_folder")
}

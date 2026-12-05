use laravel::prelude::*;
use serde::Serialize;
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::http::handlers::secure_files::{native_forensic_access, normalize_division};
use crate::models::User;

#[derive(laravel::db::FromRow, Serialize)]
struct ArchiveRow {
    id: i64,
    archive_code: String,
    private_patient_id: Option<i64>,
    visum_result_id: Option<i64>,
    archive_title: String,
    document_type: String,
    retention_until: Option<String>,
    status: String,
    notes: Option<String>,
    case_code: Option<String>,
    visum_code: Option<String>,
    created_by: i64,
    created_at: String,
    can_edit: bool,
    can_delete: bool,
}

#[derive(laravel::db::FromRow)]
struct ArchiveLog {
    medical_record_id: i64,
    action: String,
    actor_name_snapshot: Option<String>,
    notes: Option<String>,
    created_at: String,
}

#[derive(Serialize)]
struct ArchiveHistory {
    action: String,
    actor_name_snapshot: Option<String>,
    notes: Option<String>,
    created_at: String,
}

#[derive(laravel::db::FromRow)]
struct ArchiveGrant {
    archive_view_all: i64,
    archive_view_own: i64,
    archive_create: i64,
    archive_edit: i64,
    archive_delete: i64,
    patients_view_all: i64,
    patients_view_own: i64,
    patients_create: i64,
    patients_edit: i64,
    patients_delete: i64,
    visum_view_all: i64,
    visum_view_own: i64,
    visum_create: i64,
    visum_edit: i64,
    visum_delete: i64,
}

#[derive(laravel::db::FromRow, Serialize)]
struct ArchiveCaseOption {
    id: i64,
    case_code: String,
    patient_name: String,
}

#[derive(laravel::db::FromRow, Serialize)]
struct ArchiveVisumOption {
    id: i64,
    visum_code: String,
    case_code: String,
}

#[derive(laravel::db::FromRow)]
struct ArchiveRelation {
    archive_code: String,
    archive_title: String,
    private_patient_id: Option<i64>,
    visum_result_id: Option<i64>,
}

#[derive(laravel::db::FromRow)]
struct VisumParent {
    private_patient_id: i64,
}

#[laravel::input]
pub struct ArchiveAction {
    action: String,
    archive_id: Option<i64>,
    private_patient_id: Option<i64>,
    visum_result_id: Option<i64>,
    archive_title: Option<String>,
    document_type: Option<String>,
    retention_until: Option<String>,
    status: Option<String>,
    notes: Option<String>,
}

#[derive(Clone, Copy)]
struct Permissions {
    view_all: bool,
    view_own: bool,
    create: bool,
    edit: bool,
    delete: bool,
    patient_all: bool,
    patient_own: bool,
    visum_all: bool,
    visum_own: bool,
    visum_create: bool,
    visum_edit: bool,
    visum_delete: bool,
    can_view_history: bool,
}

impl Permissions {
    fn any(self) -> bool {
        self.view_all || self.view_own || self.create || self.edit || self.delete
    }

    fn can_view_visum(self) -> bool {
        self.visum_all || self.visum_own || self.visum_create || self.visum_edit || self.visum_delete
    }
}

pub async fn index(Authenticated(user): Authenticated<User>) -> Response {
    let permissions = match permissions(&user).await {
        Ok(value) => value,
        Err(_) => return unavailable(),
    };
    if !permissions.any() {
        return denied();
    }
    let archive_all = permissions.view_all;
    let patient_all = permissions.patient_all;
    let patient_own = permissions.patient_own;
    let patient_user_id = user.id;
    let visum_all = permissions.visum_all;
    let visum_user_id = user.id;
    let can_view_visum = permissions.can_view_visum();
    let user_id = user.id;
    let can_edit = permissions.edit;
    let can_delete = permissions.delete;
    let rows: Vec<ArchiveRow> = match laravel::db::query!(
        "SELECT a.id, a.archive_code, a.private_patient_id, a.visum_result_id, a.archive_title, a.document_type, DATE_FORMAT(a.retention_until, '%Y-%m-%d') AS retention_until, a.status, a.notes, p.case_code, v.visum_code, a.created_by, DATE_FORMAT(a.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, ({can_edit} = 1 AND ({archive_all} = 1 OR a.created_by = {user_id})) AS can_edit, ({can_delete} = 1 AND ({archive_all} = 1 OR a.created_by = {user_id})) AS can_delete FROM forensic_archives a LEFT JOIN forensic_private_patients p ON p.id = a.private_patient_id LEFT JOIN forensic_visum_results v ON v.id = a.visum_result_id LEFT JOIN forensic_private_patients vp ON vp.id = v.private_patient_id WHERE ({archive_all} = 1 OR a.created_by = {user_id}) AND (a.private_patient_id IS NULL OR {patient_all} = 1 OR ({patient_own} = 1 AND p.created_by = {patient_user_id})) AND (a.visum_result_id IS NULL OR ({can_view_visum} = 1 AND ({visum_all} = 1 OR v.created_by = {visum_user_id}) AND ({patient_all} = 1 OR ({patient_own} = 1 AND vp.created_by = {patient_user_id})))) AND (a.private_patient_id IS NULL OR a.visum_result_id IS NULL OR v.private_patient_id = a.private_patient_id) ORDER BY a.created_at DESC, a.id DESC LIMIT 250"
    )
    .select_as()
    .await
    {
        Ok(rows) => rows,
        Err(_) => return unavailable(),
    };

    let mut history_by_archive: HashMap<i64, Vec<ArchiveHistory>> = HashMap::new();
    if permissions.can_view_history {
        let logs: Vec<ArchiveLog> = match laravel::db::query!("SELECT l.medical_record_id, l.action, l.actor_name_snapshot, l.notes, DATE_FORMAT(l.created_at, '%Y-%m-%d %H:%i:%s') AS created_at FROM forensic_private_record_logs l JOIN forensic_archives a ON a.id = l.medical_record_id WHERE l.resource_type = 'archive' ORDER BY l.created_at DESC, l.id DESC")
            .select_as().await {
            Ok(logs) => logs,
            Err(_) => return unavailable(),
        };
        for log in logs {
            history_by_archive
                .entry(log.medical_record_id)
                .or_default()
                .push(ArchiveHistory {
                    action: log.action,
                    actor_name_snapshot: log.actor_name_snapshot,
                    notes: log.notes,
                    created_at: log.created_at,
                });
        }
    }
    let mut rows_value = serde_json::to_value(rows).unwrap_or_else(|_| serde_json::Value::Array(Vec::new()));
    if let Some(rows) = rows_value.as_array_mut() {
        for row in rows {
            let id = row.get("id").and_then(serde_json::Value::as_i64).unwrap_or_default();
            row["history"] = serde_json::to_value(history_by_archive.remove(&id).unwrap_or_default())
                .unwrap_or_else(|_| serde_json::Value::Array(Vec::new()));
        }
    }

    let cases = if permissions.create && (permissions.patient_all || permissions.patient_own) {
        match laravel::db::query!("SELECT id, case_code, patient_name FROM forensic_private_patients WHERE ({patient_all} = 1 OR ({patient_own} = 1 AND created_by = {patient_user_id})) ORDER BY incident_date DESC, id DESC LIMIT 250")
            .select_as::<ArchiveCaseOption>().await {
            Ok(rows) => rows,
            Err(_) => return unavailable(),
        }
    } else {
        Vec::new()
    };
    let visum_options = if permissions.create && permissions.can_view_visum() {
        match laravel::db::query!("SELECT v.id, v.visum_code, p.case_code FROM forensic_visum_results v JOIN forensic_private_patients p ON p.id = v.private_patient_id WHERE ({visum_all} = 1 OR v.created_by = {visum_user_id}) AND ({patient_all} = 1 OR ({patient_own} = 1 AND p.created_by = {patient_user_id})) ORDER BY v.examination_date DESC, v.id DESC LIMIT 250")
            .select_as::<ArchiveVisumOption>().await {
            Ok(rows) => rows,
            Err(_) => return unavailable(),
        }
    } else {
        Vec::new()
    };
    Json(serde_json::json!({"rows": rows_value, "cases": cases, "visums": visum_options, "can_create": permissions.create, "can_view_history": permissions.can_view_history}))
        .into_response()
        .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
}

pub async fn store(Authenticated(user): Authenticated<User>, request: Request) -> Response {
    let input: ArchiveAction = match request.parse() {
        Ok(value) => value,
        Err(_) => return validation_error("Data arsip forensic tidak valid."),
    };
    let permissions = match permissions(&user).await {
        Ok(value) => value,
        Err(_) => return unavailable(),
    };
    match input.action.trim() {
        "save_archive" => create(input, &user, permissions).await,
        "update_archive_status" => update_status(input, &user, permissions).await,
        "delete_archive" => delete(input, &user, permissions).await,
        _ => validation_error("Aksi arsip forensic tidak dikenal."),
    }
}

async fn create(input: ArchiveAction, user: &User, permissions: Permissions) -> Response {
    if !permissions.create {
        return denied();
    }
    let case_id = input.private_patient_id.filter(|id| *id > 0);
    let visum_id = input.visum_result_id.filter(|id| *id > 0);
    if case_id.is_none() && visum_id.is_none() {
        return validation_error("Arsip harus terkait ke kasus atau hasil visum.");
    }
    let archive_title = input.archive_title.unwrap_or_default().trim().to_owned();
    let document_type = input.document_type.unwrap_or_default().trim().to_owned();
    let retention_until = input.retention_until.unwrap_or_default().trim().to_owned();
    let retention_until = if retention_until.is_empty() {
        None
    } else if valid_date(&retention_until) {
        Some(retention_until)
    } else {
        return validation_error("Tanggal retensi arsip tidak valid.");
    };
    let status = input.status.unwrap_or_else(|| "stored".to_owned());
    let notes = input.notes.unwrap_or_default().trim().to_owned();
    if archive_title.is_empty()
        || archive_title.chars().count() > 180
        || document_type.is_empty()
        || document_type.chars().count() > 100
        || notes.chars().count() > 20_000
        || !valid_status(&status)
    {
        return validation_error("Judul, tipe, catatan, atau status arsip tidak valid.");
    }
    let notes = (!notes.is_empty()).then_some(notes.as_str());
    if let Some(case_id) = case_id
        && !case_visible(user, case_id, permissions.patient_all, permissions.patient_own).await
    {
        return denied();
    }
    if let Some(visum_id) = visum_id {
        if !permissions.can_view_visum() {
            return denied();
        }
        let visum_all = permissions.visum_all;
        let user_id = user.id;
        let visum: Option<VisumParent> = match laravel::db::query!("SELECT private_patient_id FROM forensic_visum_results WHERE id = {visum_id} AND ({visum_all} = 1 OR created_by = {user_id}) LIMIT 1").select_one_as().await {
            Ok(value) => value,
            Err(_) => return unavailable(),
        };
        let Some(visum) = visum else {
            return denied();
        };
        if !case_visible(
            user,
            visum.private_patient_id,
            permissions.patient_all,
            permissions.patient_own,
        )
        .await
        {
            return denied();
        }
        if case_id.is_some_and(|case_id| case_id != visum.private_patient_id) {
            return validation_error("Kasus dan hasil visum yang dipilih tidak saling terkait.");
        }
    }
    let code = format!(
        "FAR-{:X}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    );
    let actor_id = user.id;
    let actor_name = user.full_name.trim();
    let result = laravel::db::transaction(async |tx| {
        laravel::db::query!(tx, "INSERT INTO forensic_archives (archive_code, private_patient_id, visum_result_id, archive_title, document_type, retention_until, status, notes, created_by) VALUES ({code}, {case_id}, {visum_id}, {archive_title}, {document_type}, {retention_until}, {status}, {notes}, {actor_id})").insert().await?;
        let id: i64 = laravel::db::query!(tx, "SELECT LAST_INSERT_ID() AS id").scalar().await?.unwrap_or_default();
        let action = "created";
        let resource_type = "archive";
        laravel::db::query!(tx, "INSERT INTO forensic_private_record_logs (medical_record_id, resource_type, action, actor_user_id, actor_name_snapshot, notes) VALUES ({id}, {resource_type}, {action}, {actor_id}, {actor_name}, '')").insert().await?;
        Ok::<i64, laravel::Error>(id)
    }).await;
    match result {
        Ok(id) => Json(serde_json::json!({"success": true, "message": "Arsip forensic berhasil disimpan.", "id": id}))
            .into_response()
            .with_header("cache-control", "private, no-store, max-age=0, must-revalidate"),
        Err(_) => unavailable(),
    }
}

async fn update_status(input: ArchiveAction, user: &User, permissions: Permissions) -> Response {
    if !permissions.edit {
        return denied();
    }
    let Some(id) = input.archive_id.filter(|id| *id > 0) else {
        return validation_error("Arsip forensic tidak valid.");
    };
    let status = input.status.unwrap_or_else(|| "stored".to_owned());
    if !valid_status(&status) {
        return validation_error("Status arsip tidak valid.");
    }
    let all = permissions.view_all;
    let user_id = user.id;
    let row: Option<ArchiveRelation> = match laravel::db::query!("SELECT archive_code, archive_title, private_patient_id, visum_result_id FROM forensic_archives WHERE id = {id} AND ({all} = 1 OR created_by = {user_id}) LIMIT 1").select_one_as().await { Ok(value) => value, Err(_) => return unavailable() };
    let Some(row) = row else {
        return denied();
    };
    if !archive_parents_visible(user, &row, permissions).await {
        return denied();
    }
    let actor_id = user.id;
    let actor_name = user.full_name.trim();
    let note = format!("Status diubah menjadi {status}.");
    let action = "edited";
    let resource_type = "archive";
    let result = laravel::db::transaction(async |tx| {
        laravel::db::query!(tx, "UPDATE forensic_archives SET status = {status}, updated_by = {actor_id} WHERE id = {id}").update().await?;
        laravel::db::query!(tx, "INSERT INTO forensic_private_record_logs (medical_record_id, resource_type, action, actor_user_id, actor_name_snapshot, notes) VALUES ({id}, {resource_type}, {action}, {actor_id}, {actor_name}, {note})").insert().await?;
        Ok::<(), laravel::Error>(())
    }).await;
    match result {
        Ok(()) => Json(serde_json::json!({"success": true, "message": "Status arsip forensic diperbarui."}))
            .into_response()
            .with_header("cache-control", "private, no-store, max-age=0, must-revalidate"),
        Err(_) => unavailable(),
    }
}

async fn delete(input: ArchiveAction, user: &User, permissions: Permissions) -> Response {
    if !permissions.delete {
        return denied();
    }
    let Some(id) = input.archive_id.filter(|id| *id > 0) else {
        return validation_error("Arsip forensic tidak valid.");
    };
    let all = permissions.view_all;
    let user_id = user.id;
    let row: Option<ArchiveRelation> = match laravel::db::query!("SELECT archive_code, archive_title, private_patient_id, visum_result_id FROM forensic_archives WHERE id = {id} AND ({all} = 1 OR created_by = {user_id}) LIMIT 1").select_one_as().await { Ok(value) => value, Err(_) => return unavailable() };
    let Some(row) = row else {
        return denied();
    };
    if !archive_parents_visible(user, &row, permissions).await {
        return denied();
    }
    let actor_id = user.id;
    let actor_name = user.full_name.trim();
    let note = format!("Arsip {} ({}) dihapus.", row.archive_code, row.archive_title);
    let action = "deleted";
    let resource_type = "archive";
    let result = laravel::db::transaction(async |tx| {
        laravel::db::query!(tx, "INSERT INTO forensic_private_record_logs (medical_record_id, resource_type, action, actor_user_id, actor_name_snapshot, notes) VALUES ({id}, {resource_type}, {action}, {actor_id}, {actor_name}, {note})").insert().await?;
        laravel::db::query!(tx, "DELETE FROM forensic_archives WHERE id = {id}").delete().await?;
        Ok::<(), laravel::Error>(())
    }).await;
    match result {
        Ok(()) => Json(serde_json::json!({"success": true, "message": "Arsip forensic berhasil dihapus permanen."}))
            .into_response()
            .with_header("cache-control", "private, no-store, max-age=0, must-revalidate"),
        Err(_) => unavailable(),
    }
}

async fn permissions(user: &User) -> laravel::Result<Permissions> {
    let division = normalize_division(user.division.as_deref().unwrap_or_default());
    if native_forensic_access(user, &division) {
        return Ok(Permissions {
            view_all: true,
            view_own: true,
            create: true,
            edit: true,
            delete: true,
            patient_all: true,
            patient_own: true,
            visum_all: true,
            visum_own: true,
            visum_create: true,
            visum_edit: true,
            visum_delete: true,
            can_view_history: true,
        });
    }
    let grant: Option<ArchiveGrant> = laravel::db::query!("SELECT archive_view_all, archive_view_own, archive_create, archive_edit, archive_delete, patients_view_all, patients_view_own, patients_create, patients_edit, patients_delete, visum_view_all, visum_view_own, visum_create, visum_edit, visum_delete FROM forensic_private_access_grants WHERE medic_user_id = {user.id} LIMIT 1").select_one_as().await?;
    let Some(grant) = grant else {
        return Ok(Permissions {
            view_all: false,
            view_own: false,
            create: false,
            edit: false,
            delete: false,
            patient_all: false,
            patient_own: false,
            visum_all: false,
            visum_own: false,
            visum_create: false,
            visum_edit: false,
            visum_delete: false,
            can_view_history: false,
        });
    };
    let view_all = grant.archive_view_all != 0;
    let create = grant.archive_create != 0;
    let edit = grant.archive_edit != 0;
    let delete = grant.archive_delete != 0;
    let patient_all = grant.patients_view_all != 0;
    let patient_own = grant.patients_view_own != 0
        || patient_all
        || grant.patients_create != 0
        || grant.patients_edit != 0
        || grant.patients_delete != 0;
    let visum_all = grant.visum_view_all != 0;
    let visum_own = grant.visum_view_own != 0
        || visum_all
        || grant.visum_create != 0
        || grant.visum_edit != 0
        || grant.visum_delete != 0;
    Ok(Permissions {
        view_all,
        view_own: grant.archive_view_own != 0 || view_all || create || edit || delete,
        create,
        edit,
        delete,
        patient_all,
        patient_own,
        visum_all,
        visum_own,
        visum_create: grant.visum_create != 0,
        visum_edit: grant.visum_edit != 0,
        visum_delete: grant.visum_delete != 0,
        can_view_history: false,
    })
}

async fn case_visible(user: &User, case_id: i64, all: bool, own: bool) -> bool {
    if !all && !own {
        return false;
    }
    let user_id = user.id;
    matches!(laravel::db::query!("SELECT id FROM forensic_private_patients WHERE id = {case_id} AND ({all} = 1 OR ({own} = 1 AND created_by = {user_id})) LIMIT 1").scalar::<i64>().await, Ok(Some(_)))
}

async fn archive_parents_visible(user: &User, row: &ArchiveRelation, permissions: Permissions) -> bool {
    if let Some(case_id) = row.private_patient_id
        && !case_visible(user, case_id, permissions.patient_all, permissions.patient_own).await
    {
        return false;
    }
    if let Some(visum_id) = row.visum_result_id {
        let visum_all = permissions.visum_all;
        let user_id = user.id;
        let visum: Option<VisumParent> = match laravel::db::query!("SELECT private_patient_id FROM forensic_visum_results WHERE id = {visum_id} AND ({visum_all} = 1 OR created_by = {user_id}) LIMIT 1").select_one_as().await { Ok(value) => value, Err(_) => return false };
        let Some(visum) = visum else {
            return false;
        };
        if !case_visible(
            user,
            visum.private_patient_id,
            permissions.patient_all,
            permissions.patient_own,
        )
        .await
        {
            return false;
        }
        if row.private_patient_id.is_some_and(|id| id != visum.private_patient_id) {
            return false;
        }
    }
    true
}

fn valid_date(value: &str) -> bool {
    time::Date::parse(
        value,
        &time::format_description::parse_borrowed::<2>("[year]-[month]-[day]").expect("valid date format"),
    )
    .is_ok()
}

fn valid_status(value: &str) -> bool {
    matches!(value, "stored" | "sealed" | "released")
}

fn denied() -> Response {
    Json(serde_json::json!({"success": false, "message": "Akses ditolak."}))
        .into_response()
        .with_status(StatusCode::FORBIDDEN)
        .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
}
fn validation_error(message: &str) -> Response {
    Json(serde_json::json!({"success": false, "message": message}))
        .into_response()
        .with_status(StatusCode::UNPROCESSABLE_ENTITY)
        .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
}
fn unavailable() -> Response {
    Json(serde_json::json!({"success": false, "message": "Data arsip forensic belum tersedia."}))
        .into_response()
        .with_status(StatusCode::SERVICE_UNAVAILABLE)
        .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
}

pub(crate) async fn can_view_page(user: &User) -> bool {
    permissions(user).await.is_ok_and(Permissions::any)
}

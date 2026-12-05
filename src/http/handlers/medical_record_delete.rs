use laravel::prelude::*;
use laravel::validation::ValidRequest;
use std::path::PathBuf;

use crate::http::handlers::{auth, medical_records, secure_files};
use crate::models::User;

#[derive(laravel::db::FromRow)]
struct MedicalRecordToDelete {
    created_by: Option<i64>,
    visibility_scope: String,
    source_provider: Option<String>,
    ktp_file_path: Option<String>,
    mri_file_path: Option<String>,
    visum_letter_file_path: Option<String>,
}

#[derive(laravel::db::FromRow)]
struct SupportingFile {
    file_path: String,
}

#[laravel::input]
#[serde(rename_all = "camelCase")]
#[validate(anyone)]
pub struct DeleteMedicalRecordInput {
    mode: String,
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params(record_id): Params<i64>,
    input: ValidRequest<DeleteMedicalRecordInput>,
) -> Response {
    let (input, _) = input.into_parts();
    let mode = input.mode.trim();
    if record_id <= 0 || !matches!(mode, "standard" | "forensic_private") {
        return fail("Data rekam medis tidak valid", 422);
    }
    match auth::user_is_on_cuti(user.id).await {
        Ok(true) => return fail("Akses rekam medis ditutup selama masa cuti", 403),
        Ok(false) => {}
        Err(_) => return unavailable(),
    }
    let Some(record) = (match laravel::db::query!(
        "SELECT created_by, COALESCE(visibility_scope, 'standard') AS visibility_scope, source_provider, ktp_file_path, mri_file_path, visum_letter_file_path FROM medical_records WHERE id = {record_id} LIMIT 1"
    )
    .select_one_as::<MedicalRecordToDelete>()
    .await
    {
        Ok(record) => record,
        Err(_) => return unavailable(),
    }) else {
        return not_found();
    };
    let private_mode = mode == "forensic_private";
    if (private_mode && record.visibility_scope != "forensic_private")
        || (!private_mode && record.visibility_scope == "forensic_private")
    {
        return not_found();
    }
    if !private_mode && record.source_provider.as_deref() == Some("medical_center") {
        return fail(
            "Rekam medis Medical Center hanya dapat dihapus dari Medical Center",
            403,
        );
    }

    let division = secure_files::normalize_division(user.division.as_deref().unwrap_or_default());
    let admin = crate::authorization::is_programmer_roxwood(Some(&user.full_name)) || division == "Executive";
    if private_mode {
        let permissions = match medical_records::private_permissions(&user).await {
            Ok(Some(value)) => value,
            Ok(None) => return fail("Akses Rekam Medis Private ditolak", 403),
            Err(_) => return unavailable(),
        };
        if !permissions.3 || (!permissions.0 && record.created_by != Some(user.id)) {
            return fail("Anda tidak memiliki izin untuk menghapus rekam medis private ini", 403);
        }
    } else if !admin && record.created_by != Some(user.id) {
        return fail("Hanya pembuat rekam medis yang dapat menghapus data ini", 403);
    }

    let support_table = match table_exists("medical_record_supporting_images").await {
        Ok(exists) => exists,
        Err(_) => return unavailable(),
    };
    let mut files = vec![
        record.ktp_file_path.clone(),
        record.mri_file_path.clone(),
        record.visum_letter_file_path.clone(),
    ]
    .into_iter()
    .flatten()
    .filter(|path| !path.trim().is_empty())
    .collect::<Vec<_>>();
    if support_table {
        let supporting: Vec<SupportingFile> = match laravel::db::query!(
            "SELECT file_path FROM medical_record_supporting_images WHERE medical_record_id = {record_id}"
        )
        .select_as()
        .await
        {
            Ok(files) => files,
            Err(_) => return unavailable(),
        };
        files.extend(
            supporting
                .into_iter()
                .map(|file| file.file_path)
                .filter(|path| !path.trim().is_empty()),
        );
    }
    files.sort();
    files.dedup();

    let actor_id = user.id;
    let actor_name = user.full_name.trim().to_owned();
    let result = laravel::db::transaction(async |tx| {
        if support_table {
            laravel::db::query!(tx, "DELETE FROM medical_record_supporting_images WHERE medical_record_id = {record_id}")
                .delete().await?;
        }
        laravel::db::query!(tx, "DELETE FROM medical_record_assistants WHERE medical_record_id = {record_id}")
            .delete().await?;
        if private_mode {
            let resource_type = "rekam_medis_private";
            let action = "deleted";
            // Keep a minimal audit event. Do not copy patient names or record codes into notes.
            laravel::db::query!(tx, "INSERT INTO forensic_private_record_logs (medical_record_id, resource_type, action, actor_user_id, actor_name_snapshot, notes) VALUES ({record_id}, {resource_type}, {action}, {actor_id}, {actor_name}, '')")
                .insert().await?;
        }
        laravel::db::query!(tx, "DELETE FROM medical_records WHERE id = {record_id}")
            .delete().await?;
        Ok::<(), laravel::Error>(())
    })
    .await;
    if result.is_err() {
        return unavailable();
    }
    for path in files {
        remove_if_unreferenced(&path, support_table).await;
    }
    Json(serde_json::json!({"success": true, "message": "Rekam medis berhasil dihapus."}))
        .into_response()
        .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
}

async fn table_exists(table: &str) -> laravel::Result<bool> {
    let count: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name = {table}")
        .scalar().await?.unwrap_or_default();
    Ok(count > 0)
}

async fn remove_if_unreferenced(relative: &str, support_table: bool) {
    if !["ktp", "mri", "visum_letter"]
        .iter()
        .any(|folder| relative.starts_with(&format!("storage/medical_records/{folder}/")))
    {
        return;
    }
    let references: i64 = if support_table {
        match laravel::db::query!("SELECT (SELECT COUNT(*) FROM medical_records WHERE ktp_file_path = {relative} OR mri_file_path = {relative} OR visum_letter_file_path = {relative}) + (SELECT COUNT(*) FROM medical_record_supporting_images WHERE file_path = {relative}) AS total")
            .scalar().await { Ok(Some(count)) => count, _ => return }
    } else {
        match laravel::db::query!("SELECT COUNT(*) AS total FROM medical_records WHERE ktp_file_path = {relative} OR mri_file_path = {relative} OR visum_letter_file_path = {relative}")
            .scalar().await { Ok(Some(count)) => count, _ => return }
    };
    if references != 0 {
        return;
    }
    let Some(base) = std::env::var_os("APP_BASE_PATH")
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
    else {
        return;
    };
    let Ok(storage_root) = base.join("storage").canonicalize() else {
        return;
    };
    let Ok(path) = base.join(relative).canonicalize() else {
        return;
    };
    if path.starts_with(storage_root) && path.is_file() {
        let _ = std::fs::remove_file(path);
    }
}

fn fail(message: &str, status: u16) -> Response {
    Json(serde_json::json!({"success": false, "message": message}))
        .into_response()
        .with_status(status)
}

fn unavailable() -> Response {
    fail("Penghapusan rekam medis sementara tidak tersedia", 503)
}

fn not_found() -> Response {
    fail("Rekam medis tidak ditemukan", 404)
}

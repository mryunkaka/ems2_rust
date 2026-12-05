use laravel::prelude::*;
use serde::Serialize;

use crate::authorization::is_programmer_roxwood;
use crate::http::handlers::secure_files::normalize_division;
use crate::models::User;

#[derive(laravel::db::FromRow, Serialize)]
struct ForensicGrant {
    medic_user_id: i64,
    medic_name: String,
    medic_position: Option<String>,
    medic_division: Option<String>,
    granted_by_name_snapshot: Option<String>,
    updated_at: String,
    can_view_forensic_medics: bool,
    can_view_all: bool,
    can_view_own: bool,
    can_create: bool,
    can_edit: bool,
    can_delete: bool,
    patients_view_all: bool,
    patients_view_own: bool,
    patients_create: bool,
    patients_edit: bool,
    patients_delete: bool,
    visum_view_all: bool,
    visum_view_own: bool,
    visum_create: bool,
    visum_edit: bool,
    visum_delete: bool,
    archive_view_all: bool,
    archive_view_own: bool,
    archive_create: bool,
    archive_edit: bool,
    archive_delete: bool,
}

#[laravel::input]
pub struct ForensicGrantInput {
    action: String,
    medic_user_id: i64,
    #[serde(default)]
    can_view_forensic_medics: bool,
    #[serde(default)]
    can_view_all: bool,
    #[serde(default)]
    can_view_own: bool,
    #[serde(default)]
    can_create: bool,
    #[serde(default)]
    can_edit: bool,
    #[serde(default)]
    can_delete: bool,
    #[serde(default)]
    patients_view_all: bool,
    #[serde(default)]
    patients_view_own: bool,
    #[serde(default)]
    patients_create: bool,
    #[serde(default)]
    patients_edit: bool,
    #[serde(default)]
    patients_delete: bool,
    #[serde(default)]
    visum_view_all: bool,
    #[serde(default)]
    visum_view_own: bool,
    #[serde(default)]
    visum_create: bool,
    #[serde(default)]
    visum_edit: bool,
    #[serde(default)]
    visum_delete: bool,
    #[serde(default)]
    archive_view_all: bool,
    #[serde(default)]
    archive_view_own: bool,
    #[serde(default)]
    archive_create: bool,
    #[serde(default)]
    archive_edit: bool,
    #[serde(default)]
    archive_delete: bool,
}

pub async fn index(Authenticated(user): Authenticated<User>) -> laravel::Result<Response> {
    if !can_manage_access(&user) {
        return Ok(access_denied());
    }
    let grants: Vec<ForensicGrant> = laravel::db::query!(
        "SELECT g.medic_user_id, COALESCE(NULLIF(u.full_name, ''), g.medic_name_snapshot, '-') AS medic_name, u.position AS medic_position, u.division AS medic_division, g.granted_by_name_snapshot, DATE_FORMAT(g.updated_at, '%Y-%m-%d %H:%i:%s') AS updated_at, g.can_view_forensic_medics, g.can_view_all, g.can_view_own, g.can_create, g.can_edit, g.can_delete, g.patients_view_all, g.patients_view_own, g.patients_create, g.patients_edit, g.patients_delete, g.visum_view_all, g.visum_view_own, g.visum_create, g.visum_edit, g.visum_delete, g.archive_view_all, g.archive_view_own, g.archive_create, g.archive_edit, g.archive_delete FROM forensic_private_access_grants g LEFT JOIN user_rh u ON u.id = g.medic_user_id ORDER BY g.updated_at DESC"
    )
    .select_as()
    .await?;
    Ok(Json(serde_json::json!({"grants": grants}))
        .into_response()
        .with_header("cache-control", "private, no-store, max-age=0, must-revalidate"))
}

pub async fn store(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    if !can_manage_access(&user) {
        return Ok(access_denied());
    }
    let input: ForensicGrantInput = request.parse()?;
    if input.medic_user_id <= 0 {
        return Ok(validation_error("Pilih nama medis terlebih dahulu."));
    }
    if input.action != "save" && input.action != "revoke" {
        return Ok(validation_error("Aksi tidak dikenali."));
    }

    if input.action == "revoke" {
        laravel::db::query!("DELETE FROM forensic_private_access_grants WHERE medic_user_id = {input.medic_user_id}")
            .delete()
            .await?;
        return Ok(
            Json(serde_json::json!({"success": true, "message": "Izin akses grup Forensic berhasil dicabut."}))
                .into_response(),
        );
    }

    let permissions = [
        input.can_view_forensic_medics,
        input.can_view_all,
        input.can_view_own,
        input.can_create,
        input.can_edit,
        input.can_delete,
        input.patients_view_all,
        input.patients_view_own,
        input.patients_create,
        input.patients_edit,
        input.patients_delete,
        input.visum_view_all,
        input.visum_view_own,
        input.visum_create,
        input.visum_edit,
        input.visum_delete,
        input.archive_view_all,
        input.archive_view_own,
        input.archive_create,
        input.archive_edit,
        input.archive_delete,
    ];
    if !permissions.into_iter().any(|permission| permission) {
        return Ok(validation_error("Pilih minimal satu izin/halaman untuk medis ini."));
    }

    let medic_user_id = input.medic_user_id;
    let medic_name: Option<String> =
        laravel::db::query!("SELECT full_name FROM user_rh WHERE id = {medic_user_id} LIMIT 1")
            .scalar()
            .await?;
    let Some(medic_name) = medic_name.filter(|name| !name.trim().is_empty()) else {
        return Ok(validation_error("User medis tidak ditemukan."));
    };
    let granted_by = user.id;
    let granted_by_name = user.full_name.trim();
    laravel::db::query!("INSERT INTO forensic_private_access_grants (medic_user_id, medic_name_snapshot, can_view_forensic_medics, can_view_all, can_view_own, can_create, can_edit, can_delete, patients_view_all, patients_view_own, patients_create, patients_edit, patients_delete, visum_view_all, visum_view_own, visum_create, visum_edit, visum_delete, archive_view_all, archive_view_own, archive_create, archive_edit, archive_delete, granted_by, granted_by_name_snapshot) VALUES ({medic_user_id}, {medic_name}, {input.can_view_forensic_medics}, {input.can_view_all}, {input.can_view_own}, {input.can_create}, {input.can_edit}, {input.can_delete}, {input.patients_view_all}, {input.patients_view_own}, {input.patients_create}, {input.patients_edit}, {input.patients_delete}, {input.visum_view_all}, {input.visum_view_own}, {input.visum_create}, {input.visum_edit}, {input.visum_delete}, {input.archive_view_all}, {input.archive_view_own}, {input.archive_create}, {input.archive_edit}, {input.archive_delete}, {granted_by}, {granted_by_name}) ON DUPLICATE KEY UPDATE medic_name_snapshot = VALUES(medic_name_snapshot), can_view_forensic_medics = VALUES(can_view_forensic_medics), can_view_all = VALUES(can_view_all), can_view_own = VALUES(can_view_own), can_create = VALUES(can_create), can_edit = VALUES(can_edit), can_delete = VALUES(can_delete), patients_view_all = VALUES(patients_view_all), patients_view_own = VALUES(patients_view_own), patients_create = VALUES(patients_create), patients_edit = VALUES(patients_edit), patients_delete = VALUES(patients_delete), visum_view_all = VALUES(visum_view_all), visum_view_own = VALUES(visum_view_own), visum_create = VALUES(visum_create), visum_edit = VALUES(visum_edit), visum_delete = VALUES(visum_delete), archive_view_all = VALUES(archive_view_all), archive_view_own = VALUES(archive_view_own), archive_create = VALUES(archive_create), archive_edit = VALUES(archive_edit), archive_delete = VALUES(archive_delete), granted_by = VALUES(granted_by), granted_by_name_snapshot = VALUES(granted_by_name_snapshot)")
        .insert()
        .await?;
    Ok(
        Json(serde_json::json!({"success": true, "message": "Izin akses grup Forensic berhasil disimpan."}))
            .into_response(),
    )
}

pub(crate) fn can_manage_access(user: &User) -> bool {
    let division = normalize_division(user.division.as_deref().unwrap_or_default());
    let role = user
        .role
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    (division == "Forensic" && matches!(role.as_str(), "head manager" | "manager"))
        || matches!(role.as_str(), "director" | "vice director")
        || division == "Executive"
        || is_programmer_roxwood(Some(&user.full_name))
}

fn access_denied() -> Response {
    Json(serde_json::json!({"success": false, "message": "Anda tidak memiliki akses untuk mengelola izin grup Forensic."}))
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

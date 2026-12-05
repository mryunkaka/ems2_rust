use laravel::prelude::*;
use serde::Serialize;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::http::handlers::secure_files::{native_forensic_access, normalize_division};
use crate::models::User;

#[derive(laravel::db::FromRow, Serialize)]
struct VisumRow {
    id: i64,
    visum_code: String,
    private_patient_id: i64,
    case_code: String,
    patient_name: String,
    case_type: String,
    examination_date: String,
    doctor_user_id: i64,
    doctor_name: String,
    requesting_party: String,
    finding_summary: String,
    conclusion_text: Option<String>,
    recommendation_text: Option<String>,
    status: String,
    created_by: i64,
    created_by_name: String,
    created_at: String,
    can_edit: bool,
    can_delete: bool,
}

#[derive(laravel::db::FromRow)]
struct VisumGrant {
    visum_view_all: i64,
    visum_view_own: i64,
    visum_create: i64,
    visum_edit: i64,
    visum_delete: i64,
}

#[derive(laravel::db::FromRow)]
struct VisumRelation {
    visum_code: String,
    private_patient_id: i64,
}

#[derive(laravel::db::FromRow, Serialize)]
struct CaseOption {
    id: i64,
    case_code: String,
    patient_name: String,
    case_type: String,
}

#[laravel::input]
pub struct VisumAction {
    action: String,
    visum_id: Option<i64>,
    private_patient_id: Option<i64>,
    doctor_user_id: Option<i64>,
    examination_date: Option<String>,
    requesting_party: Option<String>,
    finding_summary: Option<String>,
    conclusion_text: Option<String>,
    recommendation_text: Option<String>,
    status: Option<String>,
}

#[derive(Clone, Copy)]
struct Permissions {
    view_all: bool,
    view_own: bool,
    create: bool,
    edit: bool,
    delete: bool,
}

impl Permissions {
    fn any(self) -> bool {
        self.view_all || self.view_own || self.create || self.edit || self.delete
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
    let view_all = permissions.view_all;
    let patient_all = patient_view_all(&user).await.unwrap_or(false);
    let can_edit = permissions.edit;
    let can_delete = permissions.delete;
    let user_id = user.id;
    let rows = laravel::db::query!(
        "SELECT v.id, v.visum_code, v.private_patient_id, p.case_code, p.patient_name, p.case_type, DATE_FORMAT(v.examination_date, '%Y-%m-%d') AS examination_date, v.doctor_user_id, COALESCE(d.full_name, '') AS doctor_name, v.requesting_party, v.finding_summary, v.conclusion_text, v.recommendation_text, v.status, v.created_by, COALESCE(c.full_name, '') AS created_by_name, DATE_FORMAT(v.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, ({can_edit} = 1 AND ({view_all} = 1 OR v.created_by = {user_id})) AS can_edit, ({can_delete} = 1 AND ({view_all} = 1 OR v.created_by = {user_id})) AS can_delete FROM forensic_visum_results v JOIN forensic_private_patients p ON p.id = v.private_patient_id JOIN user_rh d ON d.id = v.doctor_user_id JOIN user_rh c ON c.id = v.created_by WHERE ({view_all} = 1 OR v.created_by = {user_id}) AND ({patient_all} = 1 OR p.created_by = {user_id}) ORDER BY v.examination_date DESC, v.id DESC LIMIT 250"
    )
    .select_as::<VisumRow>()
    .await;
    match rows {
        Ok(rows) => {
            let cases = if permissions.create {
                match laravel::db::query!("SELECT id, case_code, patient_name, case_type FROM forensic_private_patients WHERE ({patient_all} = 1 OR created_by = {user_id}) ORDER BY incident_date DESC, id DESC LIMIT 250")
                    .select_as::<CaseOption>().await {
                    Ok(cases) => cases,
                    Err(_) => return unavailable(),
                }
            } else {
                Vec::new()
            };
            Json(serde_json::json!({"rows": rows, "cases": cases, "can_create": permissions.create}))
                .into_response()
                .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
        }
        Err(_) => unavailable(),
    }
}

pub async fn store(Authenticated(user): Authenticated<User>, request: Request) -> Response {
    let input: VisumAction = match request.parse() {
        Ok(value) => value,
        Err(_) => return validation_error("Data hasil visum tidak valid."),
    };
    let permissions = match permissions(&user).await {
        Ok(value) => value,
        Err(_) => return unavailable(),
    };
    match input.action.trim() {
        "save_visum" => create(input, &user, permissions).await,
        "update_visum_status" => update_status(input, &user, permissions).await,
        "delete_visum" => delete(input, &user, permissions).await,
        _ => validation_error("Aksi hasil visum tidak dikenal."),
    }
}

async fn create(input: VisumAction, user: &User, permissions: Permissions) -> Response {
    if !permissions.create {
        return denied();
    }
    let Some(case_id) = input.private_patient_id.filter(|id| *id > 0) else {
        return validation_error("Pilih kasus forensic terlebih dahulu.");
    };
    let Some(doctor_id) = input.doctor_user_id.filter(|id| *id > 0) else {
        return validation_error("Pilih dokter pemeriksa.");
    };
    let examination_date = input.examination_date.unwrap_or_default().trim().to_owned();
    let requesting_party = input.requesting_party.unwrap_or_default().trim().to_owned();
    let finding_summary = input.finding_summary.unwrap_or_default().trim().to_owned();
    let conclusion_text = input.conclusion_text.unwrap_or_default().trim().to_owned();
    let recommendation_text = input.recommendation_text.unwrap_or_default().trim().to_owned();
    let status = input.status.unwrap_or_else(|| "draft".to_owned());
    if !valid_date(&examination_date)
        || requesting_party.is_empty()
        || requesting_party.chars().count() > 180
        || finding_summary.is_empty()
        || finding_summary.chars().count() > 20_000
        || conclusion_text.chars().count() > 20_000
        || recommendation_text.chars().count() > 20_000
        || !valid_status(&status)
    {
        return validation_error("Tanggal, pihak peminta, temuan, atau status visum tidak valid.");
    }
    let patient_view_all = patient_view_all(user).await.unwrap_or(false);
    let user_id = user.id;
    let patient: Option<i64> = laravel::db::query!("SELECT id FROM forensic_private_patients WHERE id = {case_id} AND ({patient_view_all} = 1 OR created_by = {user_id}) LIMIT 1").scalar().await.unwrap_or_default();
    if patient.is_none() {
        return denied();
    }
    let doctor: Option<i64> =
        laravel::db::query!("SELECT id FROM user_rh WHERE id = {doctor_id} AND is_active = 1 LIMIT 1")
            .scalar()
            .await
            .unwrap_or_default();
    if doctor.is_none() {
        return validation_error("Dokter pemeriksa tidak ditemukan atau tidak aktif.");
    }
    let code = format!(
        "FVR-{:X}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    );
    let actor_id = user.id;
    let actor_name = user.full_name.trim();
    let result = laravel::db::transaction(async |tx| {
        laravel::db::query!(tx, "INSERT INTO forensic_visum_results (visum_code, private_patient_id, examination_date, doctor_user_id, requesting_party, finding_summary, conclusion_text, recommendation_text, status, created_by) VALUES ({code}, {case_id}, {examination_date}, {doctor_id}, {requesting_party}, {finding_summary}, {conclusion_text}, {recommendation_text}, {status}, {actor_id})").insert().await?;
        let id: i64 = laravel::db::query!(tx, "SELECT LAST_INSERT_ID() AS id").scalar().await?.unwrap_or_default();
        let action = "created";
        let resource_type = "visum_results";
        laravel::db::query!(tx, "INSERT INTO forensic_private_record_logs (medical_record_id, resource_type, action, actor_user_id, actor_name_snapshot, notes) VALUES ({id}, {resource_type}, {action}, {actor_id}, {actor_name}, '')").insert().await?;
        Ok::<i64, laravel::Error>(id)
    }).await;
    match result {
        Ok(id) => Json(serde_json::json!({"success": true, "message": "Hasil visum berhasil disimpan.", "id": id}))
            .into_response()
            .with_header("cache-control", "private, no-store, max-age=0, must-revalidate"),
        Err(_) => unavailable(),
    }
}

async fn update_status(input: VisumAction, user: &User, permissions: Permissions) -> Response {
    if !permissions.edit {
        return denied();
    }
    let Some(id) = input.visum_id.filter(|id| *id > 0) else {
        return validation_error("Data visum tidak valid.");
    };
    let status = input.status.unwrap_or_default();
    if !valid_status(&status) {
        return validation_error("Status visum tidak valid.");
    }
    let all = permissions.view_all;
    let user_id = user.id;
    let row: Option<VisumRelation> = match laravel::db::query!("SELECT visum_code, private_patient_id FROM forensic_visum_results WHERE id = {id} AND ({all} = 1 OR created_by = {user_id}) LIMIT 1").select_one_as().await { Ok(v) => v, Err(_) => return unavailable() };
    let Some(row) = row else {
        return denied();
    };
    if !case_visible(user, row.private_patient_id).await {
        return denied();
    }
    let actor_id = user.id;
    let actor_name = user.full_name.trim();
    let note = format!("Status diubah menjadi {status}.");
    let action = "edited";
    let resource_type = "visum_results";
    let result = laravel::db::transaction(async |tx| {
        laravel::db::query!(tx, "UPDATE forensic_visum_results SET status = {status}, updated_by = {actor_id} WHERE id = {id}").update().await?;
        laravel::db::query!(tx, "INSERT INTO forensic_private_record_logs (medical_record_id, resource_type, action, actor_user_id, actor_name_snapshot, notes) VALUES ({id}, {resource_type}, {action}, {actor_id}, {actor_name}, {note})").insert().await?;
        Ok::<(), laravel::Error>(())
    }).await;
    match result {
        Ok(()) => Json(serde_json::json!({"success": true, "message": "Status visum diperbarui."}))
            .into_response()
            .with_header("cache-control", "private, no-store, max-age=0, must-revalidate"),
        Err(_) => unavailable(),
    }
}

async fn delete(input: VisumAction, user: &User, permissions: Permissions) -> Response {
    if !permissions.delete {
        return denied();
    }
    let Some(id) = input.visum_id.filter(|id| *id > 0) else {
        return validation_error("Data visum tidak valid.");
    };
    let all = permissions.view_all;
    let user_id = user.id;
    let row: Option<VisumRelation> = match laravel::db::query!("SELECT visum_code, private_patient_id FROM forensic_visum_results WHERE id = {id} AND ({all} = 1 OR created_by = {user_id}) LIMIT 1").select_one_as().await { Ok(v) => v, Err(_) => return unavailable() };
    let Some(row) = row else {
        return denied();
    };
    if !case_visible(user, row.private_patient_id).await {
        return denied();
    }
    let actor_id = user.id;
    let actor_name = user.full_name.trim();
    let action = "deleted";
    let resource_type = "visum_results";
    let note = format!("Visum {} dihapus.", row.visum_code);
    let result = laravel::db::transaction(async |tx| {
        laravel::db::query!(tx, "INSERT INTO forensic_private_record_logs (medical_record_id, resource_type, action, actor_user_id, actor_name_snapshot, notes) VALUES ({id}, {resource_type}, {action}, {actor_id}, {actor_name}, {note})").insert().await?;
        laravel::db::query!(tx, "DELETE FROM forensic_visum_results WHERE id = {id}").delete().await?;
        Ok::<(), laravel::Error>(())
    }).await;
    match result {
        Ok(()) => Json(serde_json::json!({"success": true, "message": "Hasil visum berhasil dihapus permanen."}))
            .into_response()
            .with_header("cache-control", "private, no-store, max-age=0, must-revalidate"),
        Err(_) => unavailable(),
    }
}

async fn permissions(user: &User) -> laravel::Result<Permissions> {
    let division = normalize_division(user.division.as_deref().unwrap_or_default());
    let native = native_forensic_access(user, &division);
    if native {
        return Ok(Permissions {
            view_all: true,
            view_own: true,
            create: true,
            edit: true,
            delete: true,
        });
    }
    let grant: Option<VisumGrant> = laravel::db::query!("SELECT visum_view_all, visum_view_own, visum_create, visum_edit, visum_delete FROM forensic_private_access_grants WHERE medic_user_id = {user.id} LIMIT 1").select_one_as().await?;
    let Some(grant) = grant else {
        return Ok(Permissions {
            view_all: false,
            view_own: false,
            create: false,
            edit: false,
            delete: false,
        });
    };
    let view_all = grant.visum_view_all != 0;
    let create = grant.visum_create != 0;
    let edit = grant.visum_edit != 0;
    let delete = grant.visum_delete != 0;
    Ok(Permissions {
        view_all,
        view_own: grant.visum_view_own != 0 || view_all || create || edit || delete,
        create,
        edit,
        delete,
    })
}

async fn patient_view_all(user: &User) -> laravel::Result<bool> {
    let division = normalize_division(user.division.as_deref().unwrap_or_default());
    if native_forensic_access(user, &division) {
        return Ok(true);
    }
    let value: Option<i64> = laravel::db::query!(
        "SELECT patients_view_all FROM forensic_private_access_grants WHERE medic_user_id = {user.id} LIMIT 1"
    )
    .scalar()
    .await?;
    Ok(value.unwrap_or_default() != 0)
}

async fn case_visible(user: &User, case_id: i64) -> bool {
    let all = match patient_view_all(user).await {
        Ok(value) => value,
        Err(_) => return false,
    };
    let user_id = user.id;
    matches!(laravel::db::query!("SELECT id FROM forensic_private_patients WHERE id = {case_id} AND ({all} = 1 OR created_by = {user_id}) LIMIT 1").scalar::<i64>().await, Ok(Some(_)))
}

fn valid_date(value: &str) -> bool {
    time::Date::parse(
        value,
        &time::format_description::parse_borrowed::<2>("[year]-[month]-[day]").expect("valid format"),
    )
    .is_ok()
}

fn valid_status(value: &str) -> bool {
    matches!(value, "draft" | "issued" | "revised" | "archived")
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
    Json(serde_json::json!({"success": false, "message": "Data hasil visum belum tersedia."}))
        .into_response()
        .with_status(StatusCode::SERVICE_UNAVAILABLE)
        .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
}

pub(crate) async fn can_view_page(user: &User) -> bool {
    permissions(user).await.is_ok_and(Permissions::any)
}

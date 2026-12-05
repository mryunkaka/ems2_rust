use laravel::prelude::*;
use serde::Serialize;

use crate::http::handlers::secure_files::{native_forensic_access, normalize_division};
use crate::models::User;

#[laravel::query]
pub struct PrivatePatientListQuery {
    page: Option<i64>,
}

#[derive(laravel::db::FromRow, Serialize)]
struct PrivatePatientRow {
    id: i64,
    case_code: String,
    patient_name: String,
    medical_record_no: Option<String>,
    case_type: String,
    incident_date: String,
    incident_location: String,
    confidentiality_level: String,
    status: String,
    notes: Option<String>,
    created_by: i64,
    created_by_name: String,
    created_at: String,
    linked_record_code: Option<String>,
    linked_record_name: Option<String>,
    linked_record_citizen_id: Option<String>,
}

#[derive(laravel::db::FromRow)]
struct PrivatePatientSummary {
    total: i64,
    active: i64,
    sealed: i64,
    archived: i64,
}

#[derive(laravel::db::FromRow)]
struct PatientPermissionsGrant {
    patients_view_all: i64,
    patients_view_own: i64,
    patients_create: i64,
    patients_edit: i64,
    patients_delete: i64,
}

#[derive(laravel::db::FromRow)]
struct MedicalRecordSnapshot {
    record_code: Option<String>,
    patient_name: Option<String>,
    patient_citizen_id: Option<String>,
    patient_dob: Option<String>,
    patient_gender: Option<String>,
}

#[derive(laravel::db::FromRow)]
struct ExistingPatientCase {
    case_code: String,
}

#[derive(laravel::db::FromRow, Serialize)]
struct PatientHistoryEntry {
    action: String,
    actor_name_snapshot: Option<String>,
    notes: Option<String>,
    created_at: String,
}

#[laravel::input]
pub struct PrivatePatientAction {
    action: String,
    medical_record_id: Option<i64>,
    case_id: Option<i64>,
    case_type: Option<String>,
    incident_date: Option<String>,
    incident_location: Option<String>,
    confidentiality_level: Option<String>,
    status: Option<String>,
    notes: Option<String>,
}

#[derive(Clone, Copy)]
struct PatientPermissions {
    can_view_all: bool,
    can_view_own: bool,
    can_create: bool,
    can_edit: bool,
    can_delete: bool,
    can_view_history: bool,
}

pub async fn index(Authenticated(user): Authenticated<User>, Query(query): Query<PrivatePatientListQuery>) -> Response {
    let permissions = match permissions(&user).await {
        Ok(permissions) => permissions,
        Err(_) => return unavailable(),
    };
    if !permissions.has_any_access() {
        return denied();
    }

    let page = query.page.unwrap_or(1).max(1);
    let per_page = 50_i64;
    let offset = page.saturating_sub(1).saturating_mul(per_page);
    let can_view_all = permissions.can_view_all;
    let user_id = user.id;
    let summary: PrivatePatientSummary = match laravel::db::query!(
        "SELECT COUNT(*) AS total, COALESCE(SUM(status = 'active'), 0) AS active, COALESCE(SUM(confidentiality_level = 'sealed'), 0) AS sealed, COALESCE(SUM(status = 'archived'), 0) AS archived FROM forensic_private_patients WHERE ({can_view_all} = 1 OR created_by = {user_id})"
    )
    .select_one_as()
    .await
    {
        Ok(Some(summary)) => summary,
        Ok(None) => return unavailable(),
        Err(_) => return unavailable(),
    };
    let cases: Vec<PrivatePatientRow> = match laravel::db::query!(
        "SELECT fpp.id, fpp.case_code, fpp.patient_name, fpp.medical_record_no, fpp.case_type, DATE_FORMAT(fpp.incident_date, '%Y-%m-%d') AS incident_date, fpp.incident_location, fpp.confidentiality_level, fpp.status, fpp.notes, fpp.created_by, creator.full_name AS created_by_name, DATE_FORMAT(fpp.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, mr.record_code AS linked_record_code, mr.patient_name AS linked_record_name, mr.patient_citizen_id AS linked_record_citizen_id FROM forensic_private_patients fpp INNER JOIN user_rh creator ON creator.id = fpp.created_by LEFT JOIN medical_records mr ON mr.id = fpp.medical_record_id WHERE ({can_view_all} = 1 OR fpp.created_by = {user_id}) ORDER BY fpp.incident_date DESC, fpp.id DESC LIMIT {per_page} OFFSET {offset}"
    )
    .select_as()
    .await
    {
        Ok(cases) => cases,
        Err(_) => return unavailable(),
    };

    Json(serde_json::json!({
        "summary": {"total": summary.total, "active": summary.active, "sealed": summary.sealed, "archived": summary.archived},
        "cases": cases,
        "page": page,
        "per_page": per_page,
        "can_view_all": permissions.can_view_all,
        "can_create": permissions.can_create,
        "can_edit": permissions.can_edit,
        "can_delete": permissions.can_delete,
    }))
    .into_response()
    .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
}

pub async fn show(Authenticated(user): Authenticated<User>, Params(case_id): Params<i64>) -> Response {
    let permissions = match permissions(&user).await {
        Ok(permissions) => permissions,
        Err(_) => return unavailable(),
    };
    if !permissions.has_any_access() {
        return denied();
    }
    let can_view_all = permissions.can_view_all;
    let user_id = user.id;
    let case: Option<PrivatePatientRow> = match laravel::db::query!(
        "SELECT fpp.id, fpp.case_code, fpp.patient_name, fpp.medical_record_no, fpp.case_type, DATE_FORMAT(fpp.incident_date, '%Y-%m-%d') AS incident_date, fpp.incident_location, fpp.confidentiality_level, fpp.status, fpp.notes, fpp.created_by, creator.full_name AS created_by_name, DATE_FORMAT(fpp.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, mr.record_code AS linked_record_code, mr.patient_name AS linked_record_name, mr.patient_citizen_id AS linked_record_citizen_id FROM forensic_private_patients fpp INNER JOIN user_rh creator ON creator.id = fpp.created_by LEFT JOIN medical_records mr ON mr.id = fpp.medical_record_id WHERE fpp.id = {case_id} AND ({can_view_all} = 1 OR fpp.created_by = {user_id}) LIMIT 1"
    )
    .select_one_as()
    .await
    {
        Ok(case) => case,
        Err(_) => return unavailable(),
    };
    let Some(case) = case else {
        return Json(serde_json::json!({"success": false, "message": "Kasus tidak ditemukan."}))
            .into_response()
            .with_status(StatusCode::NOT_FOUND)
            .with_header("cache-control", "private, no-store, max-age=0, must-revalidate");
    };
    let history = if permissions.can_view_history {
        let record_id = case.id;
        match laravel::db::query!(
            "SELECT action, actor_name_snapshot, notes, DATE_FORMAT(created_at, '%Y-%m-%d %H:%i:%s') AS created_at FROM forensic_private_record_logs WHERE medical_record_id = {record_id} AND resource_type = 'private_patients' ORDER BY created_at DESC, id DESC"
        )
        .select_as::<PatientHistoryEntry>()
        .await
        {
            Ok(history) => history,
            Err(_) => return unavailable(),
        }
    } else {
        Vec::new()
    };
    Json(serde_json::json!({
        "case": case,
        "history": history,
        "can_view_history": permissions.can_view_history,
        "can_edit": permissions.can_edit,
        "can_delete": permissions.can_delete,
    }))
    .into_response()
    .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
}

pub async fn store(Authenticated(user): Authenticated<User>, request: Request) -> Response {
    let input: PrivatePatientAction = match request.parse() {
        Ok(input) => input,
        Err(_) => return validation_error("Data kasus forensic tidak valid."),
    };
    let permissions = match permissions(&user).await {
        Ok(permissions) => permissions,
        Err(_) => return unavailable(),
    };
    match input.action.trim() {
        "save_private_patient" => create(input, &user, permissions).await,
        "update_case_status" => update_status(input, &user, permissions).await,
        "delete_private_patient" => delete(input, &user, permissions).await,
        _ => validation_error("Aksi kasus forensic tidak dikenali."),
    }
}

async fn create(input: PrivatePatientAction, user: &User, permissions: PatientPermissions) -> Response {
    if !permissions.can_create {
        return denied();
    }
    let Some(medical_record_id) = input.medical_record_id.filter(|id| *id > 0) else {
        return validation_error("Pilih rekam medis private terlebih dahulu.");
    };
    let case_type = input.case_type.unwrap_or_default().trim().to_owned();
    let incident_location = input.incident_location.unwrap_or_default().trim().to_owned();
    let notes_value = input.notes.unwrap_or_default().trim().to_owned();
    let notes = (!notes_value.is_empty()).then_some(notes_value.as_str());
    let incident_date = input.incident_date.unwrap_or_default().trim().to_owned();
    let confidentiality = input.confidentiality_level.unwrap_or_else(|| "confidential".to_owned());
    let status = input.status.unwrap_or_else(|| "draft".to_owned());
    if case_type.is_empty()
        || case_type.chars().count() > 120
        || incident_location.is_empty()
        || incident_location.chars().count() > 180
        || notes_value.chars().count() > 10_000
    {
        return validation_error("Jenis kasus, lokasi, atau catatan tidak valid.");
    }
    if !valid_date(&incident_date) {
        return validation_error("Format tanggal tidak valid.");
    }
    if !matches!(confidentiality.as_str(), "restricted" | "confidential" | "sealed") {
        return validation_error("Level kerahasiaan tidak valid.");
    }
    if !valid_case_status(&status) {
        return validation_error("Status kasus tidak valid.");
    }

    let snapshot: Option<MedicalRecordSnapshot> = match laravel::db::query!(
        "SELECT record_code, patient_name, patient_citizen_id, DATE_FORMAT(patient_dob, '%Y-%m-%d') AS patient_dob, patient_gender FROM medical_records WHERE id = {medical_record_id} AND COALESCE(visibility_scope, 'standard') = 'forensic_private' LIMIT 1"
    )
    .select_one_as()
    .await
    {
        Ok(snapshot) => snapshot,
        Err(_) => return unavailable(),
    };
    let Some(snapshot) = snapshot else {
        return validation_error("Rekam medis private tidak ditemukan.");
    };
    let patient_name = snapshot.patient_name.unwrap_or_default().trim().to_owned();
    if patient_name.is_empty() || snapshot.patient_dob.as_deref().is_some_and(|date| !valid_date(date)) {
        return validation_error("Data pasien pada rekam medis private tidak valid.");
    }
    let medical_record_no = snapshot
        .record_code
        .map(|code| code.trim().to_owned())
        .filter(|code| !code.is_empty())
        .unwrap_or_else(|| format!("MR-{medical_record_id:06}"));
    let identity_number = snapshot
        .patient_citizen_id
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    let gender = match snapshot.patient_gender.as_deref() {
        Some("Laki-laki") => "male",
        Some("Perempuan") => "female",
        _ => "unknown",
    };
    let case_code = match private_case_code() {
        Some(code) => code,
        None => return unavailable(),
    };
    let actor_id = user.id;
    let actor_name = user.full_name.trim();
    let result = laravel::db::transaction(async |tx| {
        laravel::db::query!(tx, "INSERT INTO forensic_private_patients (case_code, patient_name, medical_record_no, medical_record_id, identity_number, birth_date, gender, case_type, incident_date, incident_location, confidentiality_level, status, notes, created_by) VALUES ({case_code}, {patient_name}, {medical_record_no}, {medical_record_id}, {identity_number}, {snapshot.patient_dob}, {gender}, {case_type}, {incident_date}, {incident_location}, {confidentiality}, {status}, {notes}, {actor_id})")
            .insert()
            .await?;
        let case_id: i64 = laravel::db::query!(tx, "SELECT LAST_INSERT_ID() AS id").scalar().await?.unwrap_or_default();
        let action = "created";
        let resource_type = "private_patients";
        laravel::db::query!(tx, "INSERT INTO forensic_private_record_logs (medical_record_id, resource_type, action, actor_user_id, actor_name_snapshot, notes) VALUES ({case_id}, {resource_type}, {action}, {actor_id}, {actor_name}, '')")
            .insert()
            .await?;
        Ok::<i64, laravel::Error>(case_id)
    })
    .await;
    match result {
        Ok(case_id) => Json(
            serde_json::json!({"success": true, "message": "Kasus forensic berhasil disimpan.", "case_id": case_id}),
        )
        .into_response()
        .with_header("cache-control", "private, no-store, max-age=0, must-revalidate"),
        Err(_) => unavailable(),
    }
}

async fn update_status(input: PrivatePatientAction, user: &User, permissions: PatientPermissions) -> Response {
    if !permissions.can_edit {
        return denied();
    }
    let Some(case_id) = input.case_id.filter(|id| *id > 0) else {
        return validation_error("Kasus forensic tidak valid.");
    };
    let status = input.status.unwrap_or_else(|| "draft".to_owned());
    if !valid_case_status(&status) {
        return validation_error("Status kasus tidak valid.");
    }
    let existing = match find_owned_case(case_id, user.id, permissions.can_view_all).await {
        Ok(Some(existing)) => existing,
        Ok(None) => return not_found(),
        Err(_) => return unavailable(),
    };
    let actor_id = user.id;
    let actor_name = user.full_name.trim();
    let action = "edited";
    let resource_type = "private_patients";
    let note = format!("Status diubah menjadi {status}.");
    let result = laravel::db::transaction(async |tx| {
        laravel::db::query!(tx, "UPDATE forensic_private_patients SET status = {status}, updated_by = {actor_id} WHERE id = {case_id}")
            .update()
            .await?;
        laravel::db::query!(tx, "INSERT INTO forensic_private_record_logs (medical_record_id, resource_type, action, actor_user_id, actor_name_snapshot, notes) VALUES ({case_id}, {resource_type}, {action}, {actor_id}, {actor_name}, {note})")
            .insert()
            .await?;
        Ok::<(), laravel::Error>(())
    })
    .await;
    match result {
        Ok(()) => Json(serde_json::json!({"success": true, "message": "Status kasus forensic diperbarui.", "case_code": existing.case_code}))
            .into_response()
            .with_header("cache-control", "private, no-store, max-age=0, must-revalidate"),
        Err(_) => unavailable(),
    }
}

async fn delete(input: PrivatePatientAction, user: &User, permissions: PatientPermissions) -> Response {
    if !permissions.can_delete {
        return denied();
    }
    let Some(case_id) = input.case_id.filter(|id| *id > 0) else {
        return validation_error("Kasus forensic tidak valid.");
    };
    let existing = match find_owned_case(case_id, user.id, permissions.can_view_all).await {
        Ok(Some(existing)) => existing,
        Ok(None) => return not_found(),
        Err(_) => return unavailable(),
    };
    let actor_id = user.id;
    let actor_name = user.full_name.trim();
    let action = "deleted";
    let resource_type = "private_patients";
    let note = format!("Kasus {} dihapus.", existing.case_code);
    let result = laravel::db::transaction(async |tx| {
        laravel::db::query!(tx, "INSERT INTO forensic_private_record_logs (medical_record_id, resource_type, action, actor_user_id, actor_name_snapshot, notes) VALUES ({case_id}, {resource_type}, {action}, {actor_id}, {actor_name}, {note})")
            .insert()
            .await?;
        laravel::db::query!(tx, "DELETE FROM forensic_private_patients WHERE id = {case_id}")
            .delete()
            .await?;
        Ok::<(), laravel::Error>(())
    })
    .await;
    match result {
        Ok(()) => Json(serde_json::json!({"success": true, "message": "Kasus forensic berhasil dihapus permanen."}))
            .into_response()
            .with_header("cache-control", "private, no-store, max-age=0, must-revalidate"),
        Err(_) => unavailable(),
    }
}

async fn permissions(user: &User) -> laravel::Result<PatientPermissions> {
    let division = normalize_division(user.division.as_deref().unwrap_or_default());
    let can_view_history = native_forensic_access(user, &division);
    if can_view_history {
        return Ok(PatientPermissions {
            can_view_all: true,
            can_view_own: true,
            can_create: true,
            can_edit: true,
            can_delete: true,
            can_view_history: true,
        });
    }
    let grant: Option<PatientPermissionsGrant> = laravel::db::query!(
        "SELECT patients_view_all, patients_view_own, patients_create, patients_edit, patients_delete FROM forensic_private_access_grants WHERE medic_user_id = {user.id} LIMIT 1"
    )
    .select_one_as()
    .await?;
    let Some(grant) = grant else {
        return Ok(PatientPermissions {
            can_view_all: false,
            can_view_own: false,
            can_create: false,
            can_edit: false,
            can_delete: false,
            can_view_history: false,
        });
    };
    let can_view_all = grant.patients_view_all != 0;
    let can_create = grant.patients_create != 0;
    let can_edit = grant.patients_edit != 0;
    let can_delete = grant.patients_delete != 0;
    let can_view_own = grant.patients_view_own != 0 || can_view_all || can_create || can_edit || can_delete;
    Ok(PatientPermissions {
        can_view_all,
        can_view_own,
        can_create,
        can_edit,
        can_delete,
        can_view_history: false,
    })
}

pub(crate) async fn can_view_page(user: &User) -> bool {
    permissions(user).await.is_ok_and(PatientPermissions::has_any_access)
}

impl PatientPermissions {
    fn has_any_access(self) -> bool {
        self.can_view_all || self.can_view_own || self.can_create || self.can_edit || self.can_delete
    }
}

async fn find_owned_case(
    case_id: i64,
    user_id: i64,
    can_view_all: bool,
) -> laravel::Result<Option<ExistingPatientCase>> {
    laravel::db::query!(
        "SELECT case_code FROM forensic_private_patients WHERE id = {case_id} AND ({can_view_all} = 1 OR created_by = {user_id}) LIMIT 1"
    )
    .select_one_as()
    .await
}

fn private_case_code() -> Option<String> {
    let timestamp = laravel::now().in_tz("Asia/Jakarta").ok()?.format("%Y%m%d-%H%M%S");
    let mut random = [0_u8; 2];
    getrandom::fill(&mut random).ok()?;
    Some(format!("FCP-{timestamp}-{:02X}{:02X}", random[0], random[1]))
}

fn valid_date(value: &str) -> bool {
    let Ok(format) = time::format_description::parse_borrowed::<1>("[year]-[month]-[day]") else {
        return false;
    };
    time::Date::parse(value, &format)
        .ok()
        .and_then(|date| date.format(&format).ok())
        .is_some_and(|formatted| formatted == value)
}

fn valid_case_status(value: &str) -> bool {
    matches!(value, "draft" | "active" | "closed" | "archived")
}

fn denied() -> Response {
    Json(serde_json::json!({"success": false, "message": "Akses Data Pasien Private ditolak."}))
        .into_response()
        .with_status(StatusCode::FORBIDDEN)
        .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
}

fn not_found() -> Response {
    Json(serde_json::json!({"success": false, "message": "Kasus tidak ditemukan."}))
        .into_response()
        .with_status(StatusCode::NOT_FOUND)
        .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
}

fn validation_error(message: &str) -> Response {
    Json(serde_json::json!({"success": false, "message": message}))
        .into_response()
        .with_status(StatusCode::UNPROCESSABLE_ENTITY)
        .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
}

fn unavailable() -> Response {
    tracing::error!("Forensic private-patient operation failed; sensitive details redacted.");
    Json(serde_json::json!({"success": false, "message": "Data Pasien Private belum dapat diproses."}))
        .into_response()
        .with_status(StatusCode::SERVICE_UNAVAILABLE)
        .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
}

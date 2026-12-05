use laravel::prelude::*;
use serde::Serialize;

use crate::http::handlers::secure_files::{native_forensic_access, normalize_division};
use crate::models::User;

#[laravel::query]
pub struct PrivateMedicalSearchQuery {
    q: Option<String>,
}

#[derive(laravel::db::FromRow)]
struct PrivateSearchGrant {
    can_view_all: i64,
    can_create: i64,
}

#[derive(laravel::db::FromRow, Serialize)]
struct PrivateMedicalRecordHit {
    id: i64,
    record_code: Option<String>,
    patient_name: Option<String>,
    patient_citizen_id: Option<String>,
    patient_dob: Option<String>,
}

pub async fn search(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<PrivateMedicalSearchQuery>,
) -> Response {
    let division = normalize_division(user.division.as_deref().unwrap_or_default());
    let can_view_all = if native_forensic_access(&user, &division) {
        true
    } else {
        let grant: Option<PrivateSearchGrant> = match laravel::db::query!("SELECT can_view_all, can_create FROM forensic_private_access_grants WHERE medic_user_id = {user.id} LIMIT 1")
            .select_one_as()
            .await
        {
            Ok(grant) => grant,
            Err(_) => {
                tracing::error!("forensic private search permission query failed");
                return search_failed();
            }
        };
        let Some(grant) = grant else {
            return permission_denied();
        };
        if grant.can_create == 0 {
            return permission_denied();
        }
        grant.can_view_all != 0
    };

    let search = query.q.unwrap_or_default().trim().to_owned();
    if search.len() < 2 {
        return Json(Vec::<PrivateMedicalRecordHit>::new())
            .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
            .with_header("pragma", "no-cache")
            .into_response();
    }
    let user_id = user.id;
    let rows: Vec<PrivateMedicalRecordHit> = match laravel::db::query!(
        "SELECT id, record_code, patient_name, patient_citizen_id, DATE_FORMAT(patient_dob, '%Y-%m-%d') AS patient_dob FROM medical_records WHERE visibility_scope = 'forensic_private' AND ({can_view_all} = 1 OR created_by = {user_id}) AND (LOWER(patient_name) LIKE LOWER(CONCAT('%', {search}, '%')) OR LOWER(COALESCE(patient_citizen_id, '')) LIKE LOWER(CONCAT('%', {search}, '%')) OR LOWER(COALESCE(record_code, '')) LIKE LOWER(CONCAT('%', {search}, '%'))) ORDER BY created_at DESC, id DESC LIMIT 10"
    )
    .select_as()
    .await
    {
        Ok(rows) => rows,
        Err(_) => {
            tracing::error!("forensic private medical record search query failed");
            return Json(Vec::<PrivateMedicalRecordHit>::new())
                .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
                .with_header("pragma", "no-cache")
                .into_response();
        }
    };
    Json(rows)
        .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
        .with_header("pragma", "no-cache")
        .into_response()
}

fn permission_denied() -> Response {
    Json(serde_json::json!({"error": "Akses Rekam Medis Private ditolak."}))
        .with_status(403)
        .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
        .into_response()
}

fn search_failed() -> Response {
    Json(serde_json::json!({"error": "Pencarian rekam medis tidak tersedia saat ini."}))
        .with_status(500)
        .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
        .into_response()
}

use laravel::prelude::*;
use serde::Serialize;

use crate::http::handlers::{auth, secure_files};
use crate::models::User;

#[laravel::query]
pub struct MedicalRecordListQuery {
    mode: Option<String>,
    search: Option<String>,
    date_from: Option<String>,
    date_to: Option<String>,
    page: Option<i64>,
}

#[laravel::query]
pub struct MedicalRecordDetailQuery {
    mode: Option<String>,
}

#[derive(laravel::db::FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
struct MedicalRecordListItem {
    id: i64,
    record_code: Option<String>,
    patient_name: String,
    patient_occupation: Option<String>,
    patient_dob: Option<String>,
    patient_gender: Option<String>,
    jenis_operasi: Option<String>,
    operasi_type: Option<String>,
    doctor_name: Option<String>,
    assistant_name: Option<String>,
    created_at: String,
    source_provider: Option<String>,
    can_edit: bool,
    can_delete: bool,
}

#[derive(laravel::db::FromRow)]
struct GrantColumns {
    column_name: String,
}

#[derive(laravel::db::FromRow)]
struct MedicalRecordSupportingImage {
    file_path: String,
}

#[derive(laravel::db::FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
struct MedicalRecordTeamMember {
    id: i64,
    full_name: Option<String>,
    position: Option<String>,
}

#[derive(laravel::db::FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
struct MedicalRecordAttachment {
    label: String,
    path: String,
}

#[derive(laravel::db::FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
struct MedicalRecordHistory {
    action: String,
    actor_name_snapshot: Option<String>,
    notes: Option<String>,
    created_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MedicalRecordDetail {
    id: i64,
    doctor_id: Option<i64>,
    assistant_ids: Vec<i64>,
    assistant_members: Vec<MedicalRecordTeamMember>,
    record_code: String,
    patient_name: String,
    patient_citizen_id: Option<String>,
    patient_occupation: Option<String>,
    patient_dob: Option<String>,
    patient_phone: Option<String>,
    patient_gender: Option<String>,
    patient_blood_type: Option<String>,
    patient_address: Option<String>,
    patient_status: Option<String>,
    medical_result_text: String,
    jenis_operasi: Option<String>,
    operasi_type: String,
    doctor_name: Option<String>,
    assistant_names: Option<String>,
    created_by_name: Option<String>,
    created_at: String,
    source_provider: Option<String>,
    visibility_scope: String,
    can_edit: bool,
    can_delete: bool,
    attachments: Vec<MedicalRecordAttachment>,
    history: Vec<MedicalRecordHistory>,
    remote: Option<RemoteMedicalRecordDetail>,
}

#[derive(laravel::db::FromRow)]
struct MedicalRecordDetailRow {
    id: i64,
    doctor_id: Option<i64>,
    assistant_id: Option<i64>,
    record_code: Option<String>,
    patient_name: String,
    patient_citizen_id: Option<String>,
    patient_occupation: Option<String>,
    patient_dob: Option<String>,
    patient_phone: Option<String>,
    patient_gender: Option<String>,
    patient_blood_type: Option<String>,
    patient_address: Option<String>,
    patient_status: Option<String>,
    medical_result_text: Option<String>,
    jenis_operasi: Option<String>,
    operasi_type: Option<String>,
    doctor_name: Option<String>,
    assistant_names: Option<String>,
    created_by_name: Option<String>,
    created_at: String,
    source_provider: Option<String>,
    visibility_scope: String,
    created_by: Option<i64>,
    ktp_file_path: Option<String>,
    mri_file_path: Option<String>,
    visum_letter_file_path: Option<String>,
}

#[derive(laravel::db::FromRow)]
struct MedicalCenterDetailRow {
    remote_record_number: Option<String>,
    remote_location: Option<String>,
    remote_anamnesis: Option<String>,
    remote_diagnosis: Option<String>,
    remote_past_medical_history: Option<String>,
    remote_family_history: Option<String>,
    remote_allergy_history: Option<String>,
    remote_medication_history: Option<String>,
    remote_general_condition: Option<String>,
    remote_gcs: Option<String>,
    remote_blood_pressure: Option<String>,
    remote_pulse: Option<String>,
    remote_respiratory_rate: Option<String>,
    remote_temperature: Option<String>,
    remote_oxygen_saturation: Option<String>,
    remote_operation_name: Option<String>,
    remote_operation_start_at: Option<String>,
    remote_operation_end_at: Option<String>,
    remote_operation_steps: Option<String>,
    remote_operation_result: Option<String>,
    remote_anesthesia_type: Option<String>,
    remote_anesthesia_officer: Option<String>,
    remote_preop_medications: Option<String>,
    remote_postop_medications: Option<String>,
    remote_aldrete: Option<String>,
    remote_laboratory_result: Option<String>,
    remote_radiology_result: Option<String>,
    remote_postop_advice: Option<String>,
    remote_photos_json: Option<String>,
    remote_dpjp_json: Option<String>,
    remote_assistants_json: Option<String>,
    remote_payload_json: Option<String>,
    remote_medical_details_json: Option<String>,
    updated_at: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MedicalRecordDetailField {
    label: String,
    value: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MedicalRecordDetailSection {
    title: String,
    fields: Vec<MedicalRecordDetailField>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MedicalRecordPerson {
    name: String,
    identifier: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RemoteMedicalRecordDetail {
    record_number: Option<String>,
    location: Option<String>,
    dpjp: MedicalRecordPerson,
    assistants: Vec<MedicalRecordPerson>,
    created_by: Option<String>,
    updated_at: Option<String>,
    sections: Vec<MedicalRecordDetailSection>,
    photos: Vec<String>,
}

pub async fn index(Authenticated(user): Authenticated<User>, Query(query): Query<MedicalRecordListQuery>) -> Response {
    if user.id <= 0 {
        return fail("Unauthorized", 401);
    }
    match auth::user_is_on_cuti(user.id).await {
        Ok(true) => return fail("Akses rekam medis ditutup selama masa cuti", 403),
        Ok(false) => {}
        Err(_) => {
            tracing::error!("Medical-record list cuti check failed; details redacted");
            return unavailable();
        }
    }

    let mode = query.mode.as_deref().unwrap_or("standard");
    if !matches!(mode, "standard" | "forensic_private") {
        return fail("Mode rekam medis tidak valid", 422);
    }
    let (can_view_all, _can_view_own, can_edit, can_delete) = if mode == "forensic_private" {
        match private_permissions(&user).await {
            Ok(Some(permissions)) => permissions,
            Ok(None) => return denied(),
            Err(_) => {
                tracing::error!("Medical-record list permission check failed; details redacted");
                return unavailable();
            }
        }
    } else {
        (true, true, true, true)
    };
    let division = secure_files::normalize_division(user.division.as_deref().unwrap_or_default());
    let standard_admin = crate::authorization::is_programmer_roxwood(Some(&user.full_name)) || division == "Executive";

    let (date_from, date_to) = match normalize_dates(query.date_from, query.date_to) {
        Ok(range) => range,
        Err(()) => return fail("Format tanggal harus YYYY-MM-DD", 422),
    };
    let search = query.search.unwrap_or_default().trim().to_owned();
    let search_pattern = format!("%{search}%");
    let private_mode = mode == "forensic_private";
    let user_id = user.id;
    let scope_exists = match column_exists("medical_records", "visibility_scope").await {
        Ok(value) => value,
        Err(_) => {
            return unavailable();
        }
    };
    if private_mode && !scope_exists {
        return Json(serde_json::json!({"success": true, "items": [], "total": 0, "page": 1, "perPage": 100, "migrationMissing": true}))
            .into_response()
            .with_header("cache-control", no_store())
            .with_header("pragma", "no-cache");
    }

    let page = query.page.unwrap_or(1).clamp(1, 10_000);
    let per_page = 100_i64;
    let offset = (page - 1).saturating_mul(per_page);
    let owner_only = private_mode && !can_view_all;
    let use_default_week = date_from.is_none() && date_to.is_none();
    let start = date_from.as_deref();
    let end = date_to.as_deref();
    let count: i64 = match laravel::db::query!(
        "SELECT COUNT(*) AS total FROM medical_records r LEFT JOIN user_rh d ON d.id = r.doctor_id LEFT JOIN user_rh a ON a.id = r.assistant_id WHERE (({private_mode} = 1 AND COALESCE(r.visibility_scope, 'standard') = 'forensic_private') OR ({private_mode} = 0 AND COALESCE(r.visibility_scope, 'standard') = 'standard')) AND ({owner_only} = 0 OR r.created_by = {user_id}) AND ({use_default_week} = 0 OR (r.created_at >= DATE_SUB(CURRENT_DATE(), INTERVAL 6 DAY) AND r.created_at < DATE_ADD(CURRENT_DATE(), INTERVAL 1 DAY))) AND ({start} IS NULL OR r.created_at >= CONCAT({start}, ' 00:00:00')) AND ({end} IS NULL OR r.created_at < DATE_ADD(CONCAT({end}, ' 00:00:00'), INTERVAL 1 DAY)) AND ({search} = '' OR r.patient_name LIKE {search_pattern} OR COALESCE(r.patient_occupation, '') LIKE {search_pattern} OR COALESCE(r.patient_citizen_id, '') LIKE {search_pattern} OR COALESCE(r.jenis_operasi, '') LIKE {search_pattern} OR COALESCE(r.record_code, '') LIKE {search_pattern} OR COALESCE(d.full_name, '') LIKE {search_pattern} OR COALESCE(a.full_name, '') LIKE {search_pattern} OR EXISTS (SELECT 1 FROM medical_record_assistants mra INNER JOIN user_rh au ON au.id = mra.assistant_user_id WHERE mra.medical_record_id = r.id AND au.full_name LIKE {search_pattern}))"
    )
    .scalar()
    .await
    {
        Ok(Some(count)) => count,
        Ok(None) => return unavailable(),
        Err(_error) => {
            tracing::error!("Medical-record count query failed; PHI and SQL details redacted");
            return unavailable();
        }
    };
    let rows: Vec<MedicalRecordListItem> = match laravel::db::query!(
        "SELECT r.id, r.record_code, r.patient_name, r.patient_occupation, DATE_FORMAT(r.patient_dob, '%Y-%m-%d') AS patient_dob, r.patient_gender, r.jenis_operasi, r.operasi_type, d.full_name AS doctor_name, a.full_name AS assistant_name, DATE_FORMAT(r.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, r.source_provider, ({can_edit} = 1 AND (({private_mode} = 1 AND ({can_view_all} = 1 OR r.created_by = {user_id})) OR ({private_mode} = 0 AND ({standard_admin} = 1 OR r.created_by = {user_id}))) AND (COALESCE(r.source_provider, '') <> 'medical_center' OR r.visibility_scope = 'forensic_private')) AS can_edit, ({can_delete} = 1 AND (({private_mode} = 1 AND ({can_view_all} = 1 OR r.created_by = {user_id})) OR ({private_mode} = 0 AND ({standard_admin} = 1 OR r.created_by = {user_id}))) AND (COALESCE(r.source_provider, '') <> 'medical_center' OR r.visibility_scope = 'forensic_private')) AS can_delete FROM medical_records r LEFT JOIN user_rh d ON d.id = r.doctor_id LEFT JOIN user_rh a ON a.id = r.assistant_id WHERE (({private_mode} = 1 AND COALESCE(r.visibility_scope, 'standard') = 'forensic_private') OR ({private_mode} = 0 AND COALESCE(r.visibility_scope, 'standard') = 'standard')) AND ({owner_only} = 0 OR r.created_by = {user_id}) AND ({use_default_week} = 0 OR (r.created_at >= DATE_SUB(CURRENT_DATE(), INTERVAL 6 DAY) AND r.created_at < DATE_ADD(CURRENT_DATE(), INTERVAL 1 DAY))) AND ({start} IS NULL OR r.created_at >= CONCAT({start}, ' 00:00:00')) AND ({end} IS NULL OR r.created_at < DATE_ADD(CONCAT({end}, ' 00:00:00'), INTERVAL 1 DAY)) AND ({search} = '' OR r.patient_name LIKE {search_pattern} OR COALESCE(r.patient_occupation, '') LIKE {search_pattern} OR COALESCE(r.patient_citizen_id, '') LIKE {search_pattern} OR COALESCE(r.jenis_operasi, '') LIKE {search_pattern} OR COALESCE(r.record_code, '') LIKE {search_pattern} OR COALESCE(d.full_name, '') LIKE {search_pattern} OR COALESCE(a.full_name, '') LIKE {search_pattern} OR EXISTS (SELECT 1 FROM medical_record_assistants mra INNER JOIN user_rh au ON au.id = mra.assistant_user_id WHERE mra.medical_record_id = r.id AND au.full_name LIKE {search_pattern})) ORDER BY r.created_at DESC, r.id DESC LIMIT {per_page} OFFSET {offset}"
    )
    .select_as()
    .await
    {
        Ok(rows) => rows,
        Err(_error) => {
            tracing::error!("Medical-record list query failed; PHI and SQL details redacted");
            return unavailable();
        }
    };
    Json(serde_json::json!({"success": true, "items": rows, "total": count, "page": page, "perPage": per_page, "migrationMissing": false}))
        .into_response()
        .with_header("cache-control", no_store())
        .with_header("pragma", "no-cache")
        .with_header("x-content-type-options", "nosniff")
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    Params(record_id): Params<i64>,
    Query(query): Query<MedicalRecordDetailQuery>,
) -> Response {
    detail(user, record_id, query.mode.as_deref()).await
}

async fn detail(user: User, record_id: i64, requested_mode: Option<&str>) -> Response {
    if user.id <= 0 || record_id <= 0 {
        return fail("ID rekam medis tidak valid", 422);
    }
    match auth::user_is_on_cuti(user.id).await {
        Ok(true) => return fail("Akses rekam medis ditutup selama masa cuti", 403),
        Ok(false) => {}
        Err(_) => {
            return unavailable();
        }
    }
    let mode = requested_mode.unwrap_or("standard");
    if !matches!(mode, "standard" | "forensic_private") {
        return fail("Mode rekam medis tidak valid", 422);
    }
    let (can_view_all, can_view_own, can_edit, can_delete) = if mode == "forensic_private" {
        match private_permissions(&user).await {
            Ok(Some(permissions)) => permissions,
            Ok(None) => return denied(),
            Err(_) => {
                tracing::error!("Medical-record detail permission check failed; details redacted");
                return unavailable();
            }
        }
    } else {
        (true, true, true, true)
    };
    let user_id = user.id;
    let private_mode = mode == "forensic_private";
    let standard_admin = crate::authorization::is_programmer_roxwood(Some(&user.full_name))
        || secure_files::normalize_division(user.division.as_deref().unwrap_or_default()) == "Executive";
    let row: Option<MedicalRecordDetailRow> = match laravel::db::query!(
        "SELECT r.id, r.doctor_id, r.assistant_id, COALESCE(r.record_code, CONCAT('MR-', LPAD(r.id, 6, '0'))) AS record_code, r.patient_name, r.patient_citizen_id, r.patient_occupation, DATE_FORMAT(r.patient_dob, '%Y-%m-%d') AS patient_dob, r.patient_phone, r.patient_gender, r.patient_blood_type, r.patient_address, r.patient_status, REGEXP_REPLACE(COALESCE(r.medical_result_html, ''), '<[^>]*>', ' ') AS medical_result_text, r.jenis_operasi, r.operasi_type, d.full_name AS doctor_name, COALESCE(assistants.assistant_names, a.full_name) AS assistant_names, creator.full_name AS created_by_name, DATE_FORMAT(r.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, r.source_provider, COALESCE(r.visibility_scope, 'standard') AS visibility_scope, r.created_by, r.ktp_file_path, r.mri_file_path, r.visum_letter_file_path FROM medical_records r LEFT JOIN user_rh d ON d.id = r.doctor_id LEFT JOIN user_rh a ON a.id = r.assistant_id LEFT JOIN user_rh creator ON creator.id = r.created_by LEFT JOIN (SELECT mra.medical_record_id, GROUP_CONCAT(u.full_name ORDER BY mra.sort_order ASC, u.full_name ASC SEPARATOR ', ') AS assistant_names FROM medical_record_assistants mra INNER JOIN user_rh u ON u.id = mra.assistant_user_id GROUP BY mra.medical_record_id) assistants ON assistants.medical_record_id = r.id WHERE r.id = {record_id} AND (({private_mode} = 1 AND COALESCE(r.visibility_scope, 'standard') = 'forensic_private') OR ({private_mode} = 0 AND COALESCE(r.visibility_scope, 'standard') = 'standard')) AND ({private_mode} = 0 OR {can_view_all} = 1 OR ({can_view_own} = 1 AND r.created_by = {user_id})) LIMIT 1"
    )
    .select_one_as()
    .await
    {
        Ok(row) => row,
        Err(_) => {
            tracing::error!("Medical-record detail query failed; details redacted");
            return unavailable();
        },
    };
    let Some(row) = row else {
        return not_found();
    };

    if private_mode {
        let has_log_table = match table_exists("forensic_private_record_logs").await {
            Ok(exists) => exists,
            Err(_) => {
                tracing::error!("Medical-record private audit table check failed; details redacted");
                return unavailable();
            }
        };
        let has_resource_type = match column_exists("forensic_private_record_logs", "resource_type").await {
            Ok(exists) => exists,
            Err(_) => {
                tracing::error!("Medical-record private audit column check failed; details redacted");
                return unavailable();
            }
        };
        if !has_log_table || !has_resource_type {
            return unavailable();
        }
        let actor_name = user.full_name.trim();
        if laravel::db::query!(
            "INSERT INTO forensic_private_record_logs (medical_record_id, resource_type, action, actor_user_id, actor_name_snapshot, notes) VALUES ({record_id}, 'rekam_medis_private', 'viewed', {user_id}, {actor_name}, '')"
        )
        .insert()
        .await
        .is_err()
        {
            tracing::error!("Medical-record private-view audit insert failed; details redacted");
            return unavailable();
        }
    }

    let mut attachments = Vec::new();
    for (label, path) in [
        ("KTP", row.ktp_file_path.as_deref()),
        ("Foto medis", row.mri_file_path.as_deref()),
        ("Surat visum", row.visum_letter_file_path.as_deref()),
    ] {
        if let Some(path) = path.map(str::trim).filter(|path| !path.is_empty()) {
            attachments.push(MedicalRecordAttachment {
                label: label.to_owned(),
                path: path.to_owned(),
            });
        }
    }
    let support_table = match table_exists("medical_record_supporting_images").await {
        Ok(exists) => exists,
        Err(_) => {
            return unavailable();
        }
    };
    if support_table {
        let supporting_rows: Vec<MedicalRecordSupportingImage> = match laravel::db::query!(
            "SELECT file_path FROM medical_record_supporting_images WHERE medical_record_id = {record_id} ORDER BY sort_order, id"
        )
        .select_as()
        .await
        {
            Ok(paths) => paths,
            Err(_) => {
                tracing::error!("Medical-record supporting image query failed; details redacted");
                return unavailable();
            },
        };
        for supporting in supporting_rows {
            let path = supporting.file_path;
            if !path.trim().is_empty() && !attachments.iter().any(|attachment| attachment.path == path) {
                attachments.push(MedicalRecordAttachment {
                    label: "Lampiran medis".to_owned(),
                    path,
                });
            }
        }
    }

    let history = if private_mode
        && secure_files::native_forensic_access(
            &user,
            &secure_files::normalize_division(user.division.as_deref().unwrap_or_default()),
        ) {
        match laravel::db::query!(
            "SELECT action, actor_name_snapshot, notes, DATE_FORMAT(created_at, '%Y-%m-%d %H:%i:%s') AS created_at FROM forensic_private_record_logs WHERE medical_record_id = {record_id} AND resource_type = 'rekam_medis_private' ORDER BY created_at DESC, id DESC LIMIT 100"
        )
        .select_as()
        .await
        {
            Ok(history) => history,
            Err(error) => {
                tracing::error!(error = %error, "Medical-record private history query failed; PHI redacted");
                return unavailable();
            },
        }
    } else {
        Vec::new()
    };
    let remote = if row.source_provider.as_deref() == Some("medical_center") {
        let remote_row: MedicalCenterDetailRow = match laravel::db::query!(
            "SELECT remote_record_number, remote_location, remote_anamnesis, remote_diagnosis, remote_past_medical_history, remote_family_history, remote_allergy_history, remote_medication_history, remote_general_condition, remote_gcs, remote_blood_pressure, remote_pulse, remote_respiratory_rate, remote_temperature, remote_oxygen_saturation, remote_operation_name, remote_operation_start_at, remote_operation_end_at, remote_operation_steps, remote_operation_result, remote_anesthesia_type, remote_anesthesia_officer, remote_preop_medications, remote_postop_medications, remote_aldrete, remote_laboratory_result, remote_radiology_result, remote_postop_advice, remote_photos_json, remote_dpjp_json, remote_assistants_json, remote_payload_json, remote_medical_details_json, DATE_FORMAT(updated_at, '%Y-%m-%d %H:%i:%s') AS updated_at FROM medical_records WHERE id = {record_id} AND source_provider = 'medical_center' LIMIT 1"
        )
        .select_one_as()
        .await
        {
            Ok(Some(remote_row)) => remote_row,
            Ok(None) => return not_found(),
            Err(_) => {
                tracing::error!("Medical Center detail projection failed; details redacted");
                return unavailable();
            }
        };
        Some(build_remote_detail(
            remote_row,
            row.doctor_name.as_deref(),
            row.assistant_names.as_deref(),
        ))
    } else {
        None
    };
    let standard_owner_or_admin = standard_admin || row.created_by == Some(user_id);
    let imported_standard =
        row.source_provider.as_deref() == Some("medical_center") && row.visibility_scope != "forensic_private";
    let can_edit = if private_mode {
        can_edit && (can_view_all || row.created_by == Some(user_id))
    } else {
        standard_owner_or_admin
    } && !imported_standard;
    let can_delete = if private_mode {
        can_delete && (can_view_all || row.created_by == Some(user_id))
    } else {
        standard_owner_or_admin
    } && !imported_standard;
    let mut assistant_members = Vec::new();
    if match table_exists("medical_record_assistants").await {
        Ok(value) => value,
        Err(_) => return unavailable(),
    } {
        let rows: Vec<MedicalRecordTeamMember> = match laravel::db::query!("SELECT u.id, u.full_name, u.position FROM medical_record_assistants mra INNER JOIN user_rh u ON u.id = mra.assistant_user_id WHERE mra.medical_record_id = {record_id} ORDER BY mra.sort_order ASC, mra.id ASC")
            .select_as().await
        {
            Ok(rows) => rows,
            Err(_) => return unavailable(),
        };
        if !rows.is_empty() {
            assistant_members = rows;
        }
    }
    if assistant_members.is_empty()
        && let Some(assistant_id) = row.assistant_id.filter(|id| *id > 0)
    {
        assistant_members =
            match laravel::db::query!("SELECT id, full_name, position FROM user_rh WHERE id = {assistant_id} LIMIT 1")
                .select_as::<MedicalRecordTeamMember>()
                .await
            {
                Ok(rows) => rows,
                Err(_) => return unavailable(),
            };
    }
    let assistant_ids = assistant_members.iter().map(|member| member.id).collect();
    let detail = MedicalRecordDetail {
        id: row.id,
        doctor_id: row.doctor_id,
        assistant_ids,
        assistant_members,
        record_code: row.record_code.unwrap_or_else(|| format!("MR-{:06}", row.id)),
        patient_name: row.patient_name,
        patient_citizen_id: row.patient_citizen_id,
        patient_occupation: row.patient_occupation,
        patient_dob: row.patient_dob,
        patient_phone: row.patient_phone,
        patient_gender: row.patient_gender,
        patient_blood_type: row.patient_blood_type,
        patient_address: row.patient_address,
        patient_status: row.patient_status,
        medical_result_text: row.medical_result_text.unwrap_or_default(),
        jenis_operasi: row.jenis_operasi,
        operasi_type: row.operasi_type.unwrap_or_default(),
        doctor_name: row.doctor_name,
        assistant_names: row.assistant_names,
        created_by_name: row.created_by_name,
        created_at: row.created_at,
        source_provider: row.source_provider,
        visibility_scope: row.visibility_scope,
        can_edit,
        can_delete,
        attachments,
        history,
        remote,
    };
    Json(serde_json::json!({"success": true, "record": detail}))
        .into_response()
        .with_header("cache-control", no_store())
        .with_header("pragma", "no-cache")
        .with_header("x-content-type-options", "nosniff")
}

fn build_remote_detail(
    row: MedicalCenterDetailRow,
    doctor_name: Option<&str>,
    assistant_names: Option<&str>,
) -> RemoteMedicalRecordDetail {
    let details = parse_json_object(row.remote_medical_details_json.as_deref());
    let payload = parse_json_object(row.remote_payload_json.as_deref());
    let mut dpjp = parse_remote_person(row.remote_dpjp_json.as_deref());
    if dpjp.name == "-" {
        let payload_details = payload.get("details");
        let fallback = payload
            .get("dpjp")
            .or_else(|| payload_details.and_then(|value| value.get("dpjp")))
            .or_else(|| {
                ["dokter_dpjp", "doctor_dpjp", "dokter", "doctor", "dpjp_name"]
                    .iter()
                    .find_map(|key| {
                        payload
                            .get(*key)
                            .or_else(|| payload_details.and_then(|value| value.get(*key)))
                    })
            });
        dpjp = fallback
            .map(parse_remote_person_value)
            .filter(|person| person.name != "-")
            .unwrap_or_else(|| MedicalRecordPerson {
                name: display_value(doctor_name),
                identifier: None,
            });
    }
    let mut assistants_value = row
        .remote_assistants_json
        .as_deref()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok())
        .and_then(|value| value.as_array().cloned());
    if assistants_value.as_ref().is_none_or(Vec::is_empty) {
        let payload_details = payload.get("details");
        assistants_value = ["assistants", "asisten", "assistant"]
            .iter()
            .find_map(|key| {
                payload
                    .get(*key)
                    .or_else(|| payload_details.and_then(|value| value.get(*key)))
            })
            .and_then(serde_json::Value::as_array)
            .cloned();
    }
    let mut assistants = assistants_value
        .unwrap_or_default()
        .iter()
        .map(parse_remote_person_value)
        .filter(|person| person.name != "-")
        .collect::<Vec<_>>();
    if assistants.is_empty() {
        assistants = assistant_names
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(|name| MedicalRecordPerson {
                name: name.to_owned(),
                identifier: None,
            })
            .collect();
    }
    let postoperative_medications = Some(remote_list_text(details.get("obat_obatan")));

    let sections = vec![
        remote_section(
            "Anamnesis & Riwayat Kesehatan",
            &[
                ("Anamnesis / Keluhan Utama", &row.remote_anamnesis),
                ("Diagnosis Utama", &row.remote_diagnosis),
                ("Riwayat Penyakit Dahulu", &row.remote_past_medical_history),
                ("Riwayat Penyakit Keluarga", &row.remote_family_history),
                ("Riwayat Alergi", &row.remote_allergy_history),
                ("Riwayat Pengobatan", &row.remote_medication_history),
            ],
        ),
        remote_section(
            "Pemeriksaan Fisik & Tanda Vital",
            &[
                ("Keadaan Umum", &row.remote_general_condition),
                ("Kesadaran / GCS", &row.remote_gcs),
                ("Tekanan Darah", &row.remote_blood_pressure),
                ("Nadi", &row.remote_pulse),
                ("Respirasi (RR)", &row.remote_respiratory_rate),
                ("Suhu", &row.remote_temperature),
                ("Saturasi O2", &row.remote_oxygen_saturation),
            ],
        ),
        remote_section(
            "Tindakan / Operasi",
            &[
                ("Nama Tindakan", &row.remote_operation_name),
                ("Waktu Mulai", &row.remote_operation_start_at),
                ("Waktu Selesai", &row.remote_operation_end_at),
                ("Langkah Tindakan", &row.remote_operation_steps),
                ("Hasil Operasi", &row.remote_operation_result),
            ],
        ),
        remote_section(
            "Manajemen Anestesi & Score",
            &[
                ("Jenis Anestesi", &row.remote_anesthesia_type),
                ("Petugas Anestesi", &row.remote_anesthesia_officer),
                ("Obat Pra-Operasi", &row.remote_preop_medications),
                ("Obat Pasca-Operasi", &row.remote_postop_medications),
                ("Aldrete Score", &row.remote_aldrete),
            ],
        ),
        remote_section(
            "Penunjang & Saran",
            &[
                ("Hasil Laboratorium", &row.remote_laboratory_result),
                ("Hasil Radiologi / X-Ray", &row.remote_radiology_result),
                ("Saran dan Anjuran Dokter", &row.remote_postop_advice),
                ("Obat-Obatan Post Operasi", &postoperative_medications),
            ],
        ),
    ];
    let creator = payload
        .get("creator")
        .or_else(|| details.get("creator"))
        .or_else(|| details.get("tim").and_then(|team| team.get("first_responder")));
    let creator_name = creator
        .map(parse_remote_person_value)
        .filter(|person| person.name != "-")
        .map(|person| person.name);
    let photos = parse_remote_photos(row.remote_photos_json.as_deref());

    RemoteMedicalRecordDetail {
        record_number: nonempty_option(row.remote_record_number),
        location: nonempty_option(row.remote_location),
        dpjp,
        assistants,
        created_by: creator_name,
        updated_at: nonempty_option(row.updated_at),
        sections,
        photos,
    }
}

fn remote_section(title: &str, values: &[(&str, &Option<String>)]) -> MedicalRecordDetailSection {
    MedicalRecordDetailSection {
        title: title.to_owned(),
        fields: values
            .iter()
            .map(|(label, value)| MedicalRecordDetailField {
                label: (*label).to_owned(),
                value: display_value(value.as_deref()),
            })
            .collect(),
    }
}

fn display_value(value: Option<&str>) -> String {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("-")
        .to_owned()
}

fn nonempty_option(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn parse_json_object(value: Option<&str>) -> serde_json::Value {
    value
        .and_then(|raw| serde_json::from_str(raw).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}))
}

fn parse_remote_person(value: Option<&str>) -> MedicalRecordPerson {
    value
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok())
        .map(|value| parse_remote_person_value(&value))
        .unwrap_or(MedicalRecordPerson {
            name: "-".to_owned(),
            identifier: None,
        })
}

fn parse_remote_person_value(value: &serde_json::Value) -> MedicalRecordPerson {
    let nested = value.get("user").or_else(|| value.get("staff"));
    let name = json_text(
        value,
        &[
            "local_name",
            "name",
            "full_name",
            "nama",
            "staff_name",
            "nama_staff",
            "remote_name",
        ],
    )
    .or_else(|| nested.and_then(|person| json_text(person, &["name", "full_name", "nama"])))
    .or_else(|| value.as_str().map(str::to_owned));
    let identifier = json_text(value, &["local_citizen_id", "citizen_id", "staff_id", "kode_medis"])
        .or_else(|| nested.and_then(|person| json_text(person, &["citizen_id", "staff_id", "kode_medis"])));
    MedicalRecordPerson {
        name: name
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| "-".to_owned()),
        identifier: identifier.filter(|identifier| !identifier.trim().is_empty()),
    }
}

fn json_text(value: &serde_json::Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        value
            .get(*key)
            .and_then(|value| {
                value
                    .as_str()
                    .map(str::to_owned)
                    .or_else(|| value.as_i64().map(|number| number.to_string()))
            })
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty())
    })
}

fn parse_remote_photos(value: Option<&str>) -> Vec<String> {
    let photos = value
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok())
        .and_then(|value| value.as_array().cloned())
        .unwrap_or_default();
    let mut result = Vec::new();
    for photo in photos {
        let url = photo
            .as_str()
            .map(str::to_owned)
            .or_else(|| json_text(&photo, &["url", "photo_url", "image_url", "path", "src"]));
        let Some(url) = url else { continue };
        let Ok(parsed) = url::Url::parse(&url) else { continue };
        if parsed.scheme() == "https"
            && parsed.host_str() == Some("medicalcenterime.my.id")
            && parsed.username().is_empty()
            && parsed.password().is_none()
            && matches!(parsed.port(), None | Some(443))
            && !result.contains(&url)
        {
            result.push(url);
        }
    }
    result
}

fn remote_list_text(value: Option<&serde_json::Value>) -> String {
    fn collect(value: &serde_json::Value, out: &mut Vec<String>) {
        match value {
            serde_json::Value::String(text) => {
                let text = text.trim();
                if !text.is_empty() && !out.iter().any(|existing| existing == text) {
                    out.push(text.to_owned());
                }
            }
            serde_json::Value::Number(number) => out.push(number.to_string()),
            serde_json::Value::Array(items) => items.iter().for_each(|item| collect(item, out)),
            serde_json::Value::Object(items) => items.values().for_each(|item| collect(item, out)),
            _ => {}
        }
    }
    let mut values = Vec::new();
    if let Some(value) = value {
        collect(value, &mut values);
    }
    values.join("\n")
}

pub(crate) async fn private_permissions(user: &User) -> laravel::Result<Option<(bool, bool, bool, bool)>> {
    let division = secure_files::normalize_division(user.division.as_deref().unwrap_or_default());
    if secure_files::native_forensic_access(user, &division) {
        return Ok(Some((true, true, true, true)));
    }
    let table_exists: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name = 'forensic_private_access_grants'")
        .scalar().await?.unwrap_or_default();
    if table_exists == 0 {
        return Ok(None);
    }
    let columns: Vec<GrantColumns> = laravel::db::query!("SELECT column_name AS column_name FROM information_schema.columns WHERE table_schema = DATABASE() AND table_name = 'forensic_private_access_grants' AND column_name IN ('can_view_all','can_view_own','can_create','can_edit','can_delete')")
        .select_as().await?;
    let available: Vec<&str> = columns.iter().map(|column| column.column_name.as_str()).collect();
    let mut can_view_all = false;
    let mut can_view_own = false;
    let mut can_edit = false;
    let mut can_delete = false;
    for column in available {
        let value: i64 = match column {
            "can_view_all" => laravel::db::query!(
                "SELECT can_view_all FROM forensic_private_access_grants WHERE medic_user_id = {user.id} LIMIT 1"
            )
            .scalar()
            .await?
            .unwrap_or_default(),
            "can_view_own" => laravel::db::query!(
                "SELECT can_view_own FROM forensic_private_access_grants WHERE medic_user_id = {user.id} LIMIT 1"
            )
            .scalar()
            .await?
            .unwrap_or_default(),
            "can_create" => laravel::db::query!(
                "SELECT can_create FROM forensic_private_access_grants WHERE medic_user_id = {user.id} LIMIT 1"
            )
            .scalar()
            .await?
            .unwrap_or_default(),
            "can_edit" => laravel::db::query!(
                "SELECT can_edit FROM forensic_private_access_grants WHERE medic_user_id = {user.id} LIMIT 1"
            )
            .scalar()
            .await?
            .unwrap_or_default(),
            "can_delete" => laravel::db::query!(
                "SELECT can_delete FROM forensic_private_access_grants WHERE medic_user_id = {user.id} LIMIT 1"
            )
            .scalar()
            .await?
            .unwrap_or_default(),
            _ => 0,
        };
        if column == "can_view_all" {
            can_view_all = value != 0;
        }
        if column == "can_view_own" {
            can_view_own |= value != 0;
        }
        if column == "can_create" {
            can_view_own |= value != 0;
        }
        if column == "can_edit" {
            can_view_own |= value != 0;
            can_edit = value != 0;
        }
        if column == "can_delete" {
            can_view_own |= value != 0;
            can_delete = value != 0;
        }
    }
    if can_view_all || can_view_own {
        Ok(Some((can_view_all, can_view_own, can_edit, can_delete)))
    } else {
        Ok(None)
    }
}

fn normalize_dates(from: Option<String>, to: Option<String>) -> Result<(Option<String>, Option<String>), ()> {
    let mut from = from
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    let mut to = to
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    for value in [&from, &to].into_iter().flatten() {
        let format = time::format_description::parse_borrowed::<1>("[year]-[month]-[day]").map_err(|_| ())?;
        if time::Date::parse(value, &format).is_err() {
            return Err(());
        }
    }
    if from.as_ref().zip(to.as_ref()).is_some_and(|(left, right)| left > right) {
        std::mem::swap(&mut from, &mut to);
    }
    Ok((from, to))
}

async fn column_exists(table: &str, column: &str) -> laravel::Result<bool> {
    let count: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM information_schema.columns WHERE table_schema = DATABASE() AND table_name = {table} AND column_name = {column}")
        .scalar().await?.unwrap_or_default();
    Ok(count > 0)
}

async fn table_exists(table: &str) -> laravel::Result<bool> {
    let count: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name = {table}")
        .scalar().await?.unwrap_or_default();
    Ok(count > 0)
}

fn denied() -> Response {
    fail("Akses Rekam Medis Private ditolak", 403)
}
fn not_found() -> Response {
    fail("Rekam medis tidak ditemukan", 404)
}
fn unavailable() -> Response {
    tracing::error!("Medical-record list query failed; PHI and SQL details redacted");
    fail("Daftar rekam medis sementara tidak tersedia", 503)
}
fn fail(message: &str, status: u16) -> Response {
    Json(serde_json::json!({"success": false, "message": message}))
        .into_response()
        .with_status(StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR))
        .with_header("cache-control", no_store())
        .with_header("pragma", "no-cache")
}
fn no_store() -> &'static str {
    "private, no-store, max-age=0, must-revalidate"
}

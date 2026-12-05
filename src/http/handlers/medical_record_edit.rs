use laravel::prelude::*;
use laravel::validation::ValidRequest;

use crate::http::handlers::{auth, medical_records, secure_files};
use crate::models::User;

#[derive(laravel::db::FromRow)]
struct EditRecordAccess {
    created_by: Option<i64>,
    visibility_scope: String,
    source_provider: Option<String>,
}

#[laravel::input]
#[serde(rename_all = "camelCase")]
#[validate(anyone)]
pub struct UpdateMedicalRecordInput {
    patient_name: String,
    patient_citizen_id: String,
    patient_occupation: Option<String>,
    patient_dob: String,
    patient_phone: Option<String>,
    patient_gender: String,
    patient_address: Option<String>,
    patient_status: Option<String>,
    medical_result: String,
    doctor_id: i64,
    assistant_ids: Vec<i64>,
    operation_type: String,
    jenis_operasi: Option<String>,
    mode: String,
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Params(record_id): Params<i64>,
    input: ValidRequest<UpdateMedicalRecordInput>,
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
        "SELECT created_by, COALESCE(visibility_scope, 'standard') AS visibility_scope, source_provider FROM medical_records WHERE id = {record_id} LIMIT 1"
    )
    .select_one_as::<EditRecordAccess>()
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
        return fail("Rekam medis Medical Center hanya dapat diedit dari Medical Center", 403);
    }
    let division = secure_files::normalize_division(user.division.as_deref().unwrap_or_default());
    let admin = crate::authorization::is_programmer_roxwood(Some(&user.full_name)) || division == "Executive";
    if private_mode {
        let permissions = match medical_records::private_permissions(&user).await {
            Ok(Some(value)) => value,
            Ok(None) => return fail("Akses Rekam Medis Private ditolak", 403),
            Err(_) => return unavailable(),
        };
        if !permissions.2 || (!permissions.0 && record.created_by != Some(user.id)) {
            return fail("Anda tidak memiliki izin untuk mengedit rekam medis private ini", 403);
        }
    } else if !admin && record.created_by != Some(user.id) {
        return fail("Hanya pembuat rekam medis yang dapat mengedit data ini", 403);
    }

    let patient_name = input.patient_name.trim();
    let citizen_id = input.patient_citizen_id.trim();
    let dob = input.patient_dob.trim();
    let gender = input.patient_gender.trim();
    let operation_type = input.operation_type.trim();
    let result = input.medical_result.trim();
    let jenis_operasi_input = input.jenis_operasi.as_deref().unwrap_or_default().trim();
    let procedure_lower = jenis_operasi_input.to_ascii_lowercase();
    let inferred_major =
        procedure_lower.contains("orif") || procedure_lower.contains("open reduction internal fixation");
    let operation_type = if inferred_major { "major" } else { operation_type };
    if patient_name.is_empty() || patient_name.chars().count() > 100 {
        return fail("Nama pasien wajib diisi dan maksimal 100 karakter", 422);
    }
    if citizen_id.is_empty() || citizen_id.chars().count() > 50 {
        return fail("Citizen ID pasien wajib diisi dan maksimal 50 karakter", 422);
    }
    if input
        .patient_occupation
        .as_deref()
        .unwrap_or("Civilian")
        .trim()
        .chars()
        .count()
        > 50
        || input
            .patient_phone
            .as_deref()
            .unwrap_or_default()
            .trim()
            .chars()
            .count()
            > 20
        || input
            .patient_address
            .as_deref()
            .unwrap_or("INDONESIA")
            .trim()
            .chars()
            .count()
            > 255
        || input
            .patient_status
            .as_deref()
            .unwrap_or_default()
            .trim()
            .chars()
            .count()
            > 50
        || jenis_operasi_input.chars().count() > 255
    {
        return fail("Salah satu isian pasien melebihi panjang maksimum", 422);
    }
    let today = laravel::now().format("%Y-%m-%d");
    if !valid_date(dob) || dob < "1900-01-01" || dob > today.as_str() {
        return fail("Tanggal lahir tidak valid", 422);
    }
    if !matches!(gender, "Laki-laki" | "Perempuan") {
        return fail("Jenis kelamin pasien wajib dipilih", 422);
    }
    if !matches!(operation_type, "major" | "minor") || input.doctor_id <= 0 || input.doctor_id > i64::from(i32::MAX) {
        return fail("Dokter DPJP atau jenis operasi tidak valid", 422);
    }
    if result.is_empty() || result.chars().count() > 100_000 {
        return fail("Hasil rekam medis wajib diisi", 422);
    }
    let mut assistant_ids = Vec::new();
    for id in input.assistant_ids.iter().copied().filter(|id| *id > 0) {
        if id > i64::from(i32::MAX) {
            return fail("ID asisten tidak valid", 422);
        }
        if !assistant_ids.contains(&id) {
            assistant_ids.push(id);
        }
    }
    if assistant_ids.is_empty() || assistant_ids.len() > 20 {
        return fail("Asisten operasi wajib dipilih minimal 1 orang", 422);
    }
    let doctor_id = input.doctor_id;
    let doctor_count: i64 =
        match laravel::db::query!("SELECT COUNT(*) AS total FROM user_rh WHERE id = {doctor_id} AND is_active = 1")
            .scalar()
            .await
        {
            Ok(Some(count)) => count,
            _ => return unavailable(),
        };
    if doctor_count != 1 {
        return fail("Dokter DPJP tidak ditemukan atau tidak aktif", 422);
    }
    for assistant_id in &assistant_ids {
        let count: i64 = match laravel::db::query!(
            "SELECT COUNT(*) AS total FROM user_rh WHERE id = {assistant_id} AND is_active = 1"
        )
        .scalar()
        .await
        {
            Ok(Some(count)) => count,
            _ => return unavailable(),
        };
        if count != 1 {
            return fail("Asisten operasi tidak ditemukan atau tidak aktif", 422);
        }
    }
    let assistants_table = match table_exists("medical_record_assistants").await {
        Ok(value) => value,
        Err(_) => return unavailable(),
    };
    if !assistants_table {
        return unavailable();
    }

    // Store a plain-text clinical result as escaped HTML. This prevents markup
    // supplied by the browser from becoming executable when legacy views render it.
    let medical_result_html = escape_html(result);
    if medical_result_html.len() > 60_000 {
        return fail("Hasil rekam medis terlalu panjang", 422);
    }
    let patient_name = patient_name.to_owned();
    let citizen_id = citizen_id.to_owned();
    let patient_dob = dob.to_owned();
    let patient_gender = gender.to_owned();
    let operation_type = operation_type.to_owned();
    let primary_assistant = assistant_ids[0];
    let patient_occupation = input
        .patient_occupation
        .as_deref()
        .unwrap_or("Civilian")
        .trim()
        .to_owned();
    let patient_phone = input.patient_phone.as_deref().unwrap_or_default().trim().to_owned();
    let patient_address = input
        .patient_address
        .as_deref()
        .unwrap_or("INDONESIA")
        .trim()
        .to_owned();
    let patient_status = input.patient_status.as_deref().unwrap_or_default().trim().to_owned();
    let jenis_operasi = jenis_operasi_input.to_owned();
    let actor_id = user.id;
    let actor_name = user.full_name.trim().to_owned();
    let result = laravel::db::transaction(async |tx| {
        laravel::db::query!(tx, "UPDATE medical_records SET patient_name = {patient_name}, patient_citizen_id = {citizen_id}, patient_occupation = {patient_occupation}, patient_dob = {patient_dob}, patient_phone = {patient_phone}, patient_gender = {patient_gender}, patient_address = {patient_address}, patient_status = {patient_status}, medical_result_html = {medical_result_html}, doctor_id = {doctor_id}, assistant_id = {primary_assistant}, operasi_type = {operation_type}, jenis_operasi = {jenis_operasi}, updated_at = NOW() WHERE id = {record_id}")
            .update().await?;
        laravel::db::query!(tx, "DELETE FROM medical_record_assistants WHERE medical_record_id = {record_id}")
            .delete().await?;
        for (sort_order, assistant_user_id) in assistant_ids.iter().enumerate() {
            let sort_order = sort_order as i64 + 1;
            laravel::db::query!(tx, "INSERT INTO medical_record_assistants (medical_record_id, assistant_user_id, sort_order) VALUES ({record_id}, {assistant_user_id}, {sort_order})")
                .insert().await?;
        }
        if private_mode {
            let resource_type = "rekam_medis_private";
            let action = "edited";
            laravel::db::query!(tx, "INSERT INTO forensic_private_record_logs (medical_record_id, resource_type, action, actor_user_id, actor_name_snapshot, notes) VALUES ({record_id}, {resource_type}, {action}, {actor_id}, {actor_name}, '')")
                .insert().await?;
        }
        Ok::<(), laravel::Error>(())
    }).await;
    match result {
        Ok(()) => Json(serde_json::json!({"success": true, "message": "Rekam medis berhasil diperbarui."}))
            .into_response()
            .with_header("cache-control", "private, no-store, max-age=0, must-revalidate"),
        Err(_) => unavailable(),
    }
}

async fn table_exists(table: &str) -> laravel::Result<bool> {
    let count: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name = {table}")
        .scalar().await?.unwrap_or_default();
    Ok(count > 0)
}

fn valid_date(value: &str) -> bool {
    let Ok(format) = time::format_description::parse_borrowed::<1>("[year]-[month]-[day]") else {
        return false;
    };
    time::Date::parse(value, &format)
        .ok()
        .and_then(|date| date.format(&format).ok())
        .as_deref()
        == Some(value)
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn fail(message: &str, status: u16) -> Response {
    Json(serde_json::json!({"success": false, "message": message}))
        .into_response()
        .with_status(status)
}
fn unavailable() -> Response {
    fail("Pembaruan rekam medis sementara tidak tersedia", 503)
}
fn not_found() -> Response {
    fail("Rekam medis tidak ditemukan", 404)
}

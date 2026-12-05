use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ImageEncoder, ImageReader, imageops::FilterType as ResizeFilter};
use laravel::http::UploadedFile;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use std::{io::Cursor, path::PathBuf};

use crate::http::handlers::{auth, medical_records, secure_files};
use crate::models::User;

#[derive(laravel::db::FromRow)]
struct EditRecordAccess {
    created_by: Option<i64>,
    visibility_scope: String,
    source_provider: Option<String>,
    ktp_file_path: Option<String>,
    mri_file_path: Option<String>,
    visum_letter_file_path: Option<String>,
}

#[laravel::input]
#[serde(rename_all = "camelCase")]
#[validate(anyone)]
pub struct UpdateMedicalRecordInput {
    #[serde(default)]
    id: Option<i64>,
    #[serde(alias = "patient_name")]
    patient_name: String,
    #[serde(alias = "patient_citizen_id")]
    patient_citizen_id: String,
    #[serde(alias = "patient_occupation")]
    patient_occupation: Option<String>,
    #[serde(alias = "patient_dob")]
    patient_dob: String,
    #[serde(alias = "patient_phone")]
    patient_phone: Option<String>,
    #[serde(alias = "patient_gender")]
    patient_gender: String,
    #[serde(alias = "patient_address")]
    patient_address: Option<String>,
    #[serde(alias = "patient_status")]
    patient_status: Option<String>,
    #[serde(alias = "medical_result_html")]
    medical_result: String,
    #[serde(alias = "doctor_id")]
    doctor_id: i64,
    #[serde(alias = "assistant_ids")]
    assistant_ids: Vec<i64>,
    #[serde(alias = "operasi_type")]
    operation_type: String,
    #[serde(alias = "jenis_operasi")]
    jenis_operasi: Option<String>,
    mode: String,
    #[serde(alias = "ktp_file")]
    #[validate(mimes("image/jpeg", "image/png"), max_kilobytes(5000))]
    ktp_file: Option<UploadedFile>,
    #[serde(alias = "supporting_image_files")]
    #[validate(mimes("image/jpeg", "image/png"), max_kilobytes(5000))]
    #[serde(default)]
    supporting_image_files: Vec<UploadedFile>,
    #[serde(alias = "visum_letter_file")]
    #[validate(mimes("image/jpeg", "image/png"), max_kilobytes(5000))]
    visum_letter_file: Option<UploadedFile>,
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Params(record_id): Params<i64>,
    input: ValidRequest<UpdateMedicalRecordInput>,
) -> Response {
    let (input, _) = input.into_parts();
    update_record(user, record_id, input).await
}

pub async fn update_legacy(
    Authenticated(user): Authenticated<User>,
    input: ValidRequest<UpdateMedicalRecordInput>,
) -> Response {
    let (input, _) = input.into_parts();
    let Some(record_id) = input.id else {
        return fail("ID rekam medis tidak valid", 422);
    };
    update_record(user, record_id, input).await
}

async fn update_record(user: User, record_id: i64, input: UpdateMedicalRecordInput) -> Response {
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
    if !private_mode && input.visum_letter_file.is_some() {
        return fail("Surat visum hanya dapat diganti pada rekam medis private", 422);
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
    // Validate clinical text before writing any uploaded files.
    let medical_result_html = escape_html(result);
    if medical_result_html.len() > 60_000 {
        return fail("Hasil rekam medis terlalu panjang", 422);
    }
    if input.supporting_image_files.len() > 10 {
        return fail("Maksimal 10 gambar pendukung dapat ditambahkan", 422);
    }

    // Validate/decode and write new files before opening the DB transaction. Old files
    // remain untouched unless the transaction commits; failures remove only new files.
    let mut new_files: Vec<(String, PathBuf)> = Vec::new();
    let mut ktp_path = None;
    let mut visum_path = None;
    let mut support_paths = Vec::new();
    let mut store_upload = |upload: &UploadedFile, folder: &str, target: usize| -> Result<String, ()> {
        match save_medical_image(upload, folder, target) {
            Ok((relative, absolute)) => {
                new_files.push((relative.clone(), absolute));
                Ok(relative)
            }
            Err(()) => Err(()),
        }
    };
    if let Some(file) = input.ktp_file.as_ref() {
        match store_upload(file, "ktp", 300_000) {
            Ok(path) => ktp_path = Some(path),
            Err(()) => {
                cleanup_new_files(&new_files);
                return fail("KTP harus berupa JPG atau PNG yang valid, maksimal 5 MB", 422);
            }
        }
    }
    if let Some(file) = input.visum_letter_file.as_ref() {
        match store_upload(file, "visum_letter", 500_000) {
            Ok(path) => visum_path = Some(path),
            Err(()) => {
                cleanup_new_files(&new_files);
                return fail("Surat visum harus berupa JPG atau PNG yang valid, maksimal 5 MB", 422);
            }
        }
    }
    for file in &input.supporting_image_files {
        match store_upload(file, "mri", 500_000) {
            Ok(path) => support_paths.push(path),
            Err(()) => {
                cleanup_new_files(&new_files);
                return fail(
                    "Gambar pendukung harus berupa JPG atau PNG yang valid, maksimal 5 MB per file",
                    422,
                );
            }
        }
    }
    drop(store_upload);
    let promoted_mri_path = if record.mri_file_path.as_deref().unwrap_or_default().trim().is_empty() {
        support_paths.first().cloned()
    } else {
        None
    };
    let support_paths = if promoted_mri_path.is_some() {
        support_paths.into_iter().skip(1).collect::<Vec<_>>()
    } else {
        support_paths
    };

    // Store a plain-text clinical result as escaped HTML to prevent executable markup.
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
    let ktp_update = ktp_path.clone();
    let visum_update = visum_path.clone();
    let mri_update = promoted_mri_path.clone();
    let result = laravel::db::transaction(async |tx| {
        laravel::db::query!(tx, "UPDATE medical_records SET patient_name = {patient_name}, patient_citizen_id = {citizen_id}, patient_occupation = {patient_occupation}, patient_dob = {patient_dob}, patient_phone = {patient_phone}, patient_gender = {patient_gender}, patient_address = {patient_address}, patient_status = {patient_status}, medical_result_html = {medical_result_html}, doctor_id = {doctor_id}, assistant_id = {primary_assistant}, operasi_type = {operation_type}, jenis_operasi = {jenis_operasi}, ktp_file_path = COALESCE({ktp_update}, ktp_file_path), visum_letter_file_path = COALESCE({visum_update}, visum_letter_file_path), mri_file_path = COALESCE({mri_update}, mri_file_path), updated_at = NOW() WHERE id = {record_id}")
            .update().await?;
        laravel::db::query!(tx, "DELETE FROM medical_record_assistants WHERE medical_record_id = {record_id}")
            .delete().await?;
        for (sort_order, assistant_user_id) in assistant_ids.iter().enumerate() {
            let sort_order = sort_order as i64 + 1;
            laravel::db::query!(tx, "INSERT INTO medical_record_assistants (medical_record_id, assistant_user_id, sort_order) VALUES ({record_id}, {assistant_user_id}, {sort_order})")
                .insert().await?;
        }
        for path in &support_paths {
            let current_order: i64 = laravel::db::query!(tx, "SELECT COALESCE(MAX(sort_order), 0) AS total FROM medical_record_supporting_images WHERE medical_record_id = {record_id}")
                .scalar().await?.unwrap_or_default();
            let sort_order = current_order + 1;
            laravel::db::query!(tx, "INSERT INTO medical_record_supporting_images (medical_record_id, file_path, sort_order) VALUES ({record_id}, {path}, {sort_order})")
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
        Ok(()) => {
            if let Some(old) = record.ktp_file_path.as_deref().filter(|_| ktp_path.is_some()) {
                remove_unreferenced_file(old).await;
            }
            if let Some(old) = record
                .visum_letter_file_path
                .as_deref()
                .filter(|_| visum_path.is_some())
            {
                remove_unreferenced_file(old).await;
            }
            Json(serde_json::json!({"success": true, "message": "Rekam medis berhasil diperbarui."}))
                .into_response()
                .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
        }
        Err(_) => {
            cleanup_new_files(&new_files);
            unavailable()
        }
    }
}

async fn table_exists(table: &str) -> laravel::Result<bool> {
    let count: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name = {table}")
        .scalar().await?.unwrap_or_default();
    Ok(count > 0)
}

fn save_medical_image(file: &UploadedFile, folder: &str, target_bytes: usize) -> Result<(String, PathBuf), ()> {
    if file.size() > 5_000_000 || !matches!(folder, "ktp" | "mri" | "visum_letter") {
        return Err(());
    }
    let bytes = std::fs::read(file.path()).map_err(|_| ())?;
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| ())?;
    let format = reader.format().ok_or(())?;
    if !matches!(format, image::ImageFormat::Jpeg | image::ImageFormat::Png) {
        return Err(());
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(20_000);
    limits.max_image_height = Some(20_000);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let mut decoded = reader.decode().map_err(|_| ())?;
    let (width, height) = image::GenericImageView::dimensions(&decoded);
    if width > 1200 || height > 1200 {
        let scale = (1200.0 / width as f64).min(1200.0 / height as f64);
        decoded = decoded.resize_exact(
            (width as f64 * scale).round().max(1.0) as u32,
            (height as f64 * scale).round().max(1.0) as u32,
            ResizeFilter::Lanczos3,
        );
    }
    let (extension, encoded) = match format {
        image::ImageFormat::Jpeg => {
            let mut output = Vec::new();
            for quality in (70..=90).rev().step_by(5) {
                output.clear();
                JpegEncoder::new_with_quality(&mut output, quality)
                    .encode_image(&decoded)
                    .map_err(|_| ())?;
                if output.len() <= target_bytes || quality == 70 {
                    break;
                }
            }
            ("jpg", output)
        }
        image::ImageFormat::Png => {
            let mut output = Vec::new();
            PngEncoder::new_with_quality(&mut output, CompressionType::Best, FilterType::Adaptive)
                .write_image(
                    decoded.as_bytes(),
                    decoded.width(),
                    decoded.height(),
                    decoded.color().into(),
                )
                .map_err(|_| ())?;
            ("png", output)
        }
        _ => return Err(()),
    };
    let base = std::env::var_os("APP_BASE_PATH")
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
        .ok_or(())?;
    let directory = base.join("storage").join("medical_records").join(folder);
    std::fs::create_dir_all(&directory).map_err(|_| ())?;
    let root = base.join("storage").canonicalize().map_err(|_| ())?;
    let canonical_dir = directory.canonicalize().map_err(|_| ())?;
    if !canonical_dir.starts_with(&root) {
        return Err(());
    }
    let mut random = [0_u8; 16];
    getrandom::fill(&mut random).map_err(|_| ())?;
    let id = random.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
    let name = format!("{id}.{extension}");
    let absolute = canonical_dir.join(&name);
    use std::io::Write;
    let mut output = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&absolute)
        .map_err(|_| ())?;
    if output.write_all(&encoded).is_err() {
        let _ = std::fs::remove_file(&absolute);
        return Err(());
    }
    Ok((format!("storage/medical_records/{folder}/{name}"), absolute))
}

fn cleanup_new_files(files: &[(String, PathBuf)]) {
    for (_, path) in files {
        let _ = std::fs::remove_file(path);
    }
}

async fn remove_unreferenced_file(relative: &str) {
    if !["ktp", "mri", "visum_letter"]
        .iter()
        .any(|folder| relative.starts_with(&format!("storage/medical_records/{folder}/")))
    {
        return;
    }
    let references: i64 = match laravel::db::query!("SELECT (SELECT COUNT(*) FROM medical_records WHERE ktp_file_path = {relative} OR mri_file_path = {relative} OR visum_letter_file_path = {relative}) + (SELECT COUNT(*) FROM medical_record_supporting_images WHERE file_path = {relative}) AS total")
        .scalar().await { Ok(Some(count)) => count, _ => return };
    if references > 0 {
        return;
    }
    let Some(base) = std::env::var_os("APP_BASE_PATH")
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
    else {
        return;
    };
    let Ok(root) = base.join("storage").canonicalize() else {
        return;
    };
    let Ok(path) = base.join(relative).canonicalize() else {
        return;
    };
    if path.starts_with(root) && path.is_file() {
        let _ = std::fs::remove_file(path);
    }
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

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ImageEncoder, ImageReader, imageops::FilterType as ResizeFilter};
use laravel::hash::{self, Password};
use laravel::http::UploadedFile;
use laravel::prelude::*;
use laravel::storage;
use laravel::validation::ValidRequest;
use std::io::Cursor;

const MAX_UPLOAD_BYTES: u64 = 1024 * 1024;

#[laravel::input]
#[validate(anyone)]
pub struct RegistrationInput {
    #[validate(required, max_length(100))]
    full_name: String,
    #[validate(required)]
    pin: Password,
    #[validate(required, max_length(30))]
    citizen_id: String,
    #[validate(required, max_length(20))]
    no_hp_ic: String,
    #[validate(required, one_of("Laki-laki", "Perempuan"))]
    jenis_kelamin: String,
    #[validate(required, min_value(1), max_value(26))]
    batch: i32,
    #[validate(required, one_of("roxwood", "alta"))]
    unit_code: String,
    #[validate(mimes("image/jpeg", "image/png"), max_kilobytes(1024))]
    file_ktp: Option<UploadedFile>,
    #[validate(mimes("image/jpeg", "image/png"), max_kilobytes(1024))]
    file_skb: Option<UploadedFile>,
    #[validate(mimes("image/jpeg", "image/png"), max_kilobytes(1024))]
    file_sim: Option<UploadedFile>,
    #[validate(mimes("image/jpeg", "image/png"), max_kilobytes(1024))]
    file_kta: Option<UploadedFile>,
    #[validate(mimes("image/jpeg", "image/png"), max_kilobytes(1024))]
    sertifikat_heli: Option<UploadedFile>,
    #[validate(mimes("image/jpeg", "image/png"), max_kilobytes(1024))]
    sertifikat_operasi: Option<UploadedFile>,
    #[serde(default)]
    academy_doc_name: Vec<String>,
    #[validate(mimes("image/jpeg", "image/png"), max_kilobytes(1024))]
    #[serde(default)]
    academy_doc_file: Vec<UploadedFile>,
}

pub(crate) struct EncodedUpload {
    pub(crate) field: String,
    pub(crate) extension: &'static str,
    pub(crate) bytes: Vec<u8>,
    pub(crate) document_id: Option<String>,
}

pub async fn store(input: ValidRequest<RegistrationInput>) -> laravel::Result<Redirect> {
    let (form, _) = input.into_parts();
    let login_url = format!("/login?unit={}", form.unit_code);
    let name = medical_base_name(&form.full_name);
    let pin = form.pin.as_str().trim();
    let citizen_id = form.citizen_id.trim().to_owned();
    let phone = form.no_hp_ic.trim().to_owned();
    if !valid_pin(pin) {
        return Ok(Redirect::to(login_url).with("error", "PIN harus 4 digit angka."));
    }
    if name.is_empty() || name.chars().count() > 100 {
        return Ok(Redirect::to(login_url).with("error", "Data registrasi tidak valid."));
    }
    if citizen_id.is_empty() || phone.is_empty() {
        return Ok(Redirect::to(login_url).with("error", "Data pribadi wajib diisi."));
    }
    if form.unit_code == "roxwood" && (form.file_ktp.is_none() || form.file_skb.is_none()) {
        return Ok(Redirect::to(login_url).with("error", "KTP dan SKB wajib diunggah untuk Roxwood."));
    }

    let mut uploads = Vec::new();
    for (field, file) in [
        ("file_ktp", form.file_ktp.as_ref()),
        ("file_skb", form.file_skb.as_ref()),
        ("file_sim", form.file_sim.as_ref()),
        ("file_kta", form.file_kta.as_ref()),
        ("sertifikat_heli", form.sertifikat_heli.as_ref()),
        ("sertifikat_operasi", form.sertifikat_operasi.as_ref()),
    ] {
        if let Some(file) = file {
            match encode_upload(field, file) {
                Ok(upload) => uploads.push(upload),
                Err(_) => {
                    return Ok(Redirect::to(login_url)
                        .with("error", "Dokumen harus berupa JPG atau PNG yang valid, maksimal 1 MB."));
                }
            }
        }
    }
    if form.academy_doc_file.len() > 10 {
        return Ok(Redirect::to(login_url).with("error", "Maksimal 10 file lainnya."));
    }
    for (index, file) in form.academy_doc_file.iter().enumerate() {
        match encode_upload(&format!("academy_{index}"), file) {
            Ok(upload) => uploads.push(upload),
            Err(_) => {
                return Ok(Redirect::to(login_url)
                    .with("error", "Dokumen harus berupa JPG atau PNG yang valid, maksimal 1 MB."));
            }
        }
    }

    let existing_citizen: Option<i64> =
        laravel::db::query!("SELECT id FROM user_rh WHERE citizen_id = {citizen_id} LIMIT 1")
            .select_one_as()
            .await?;
    let existing_name: Option<i64> = laravel::db::query!("SELECT id FROM user_rh WHERE full_name = {name} LIMIT 1")
        .select_one_as()
        .await?;
    if existing_citizen.is_some() {
        return Ok(Redirect::to(login_url).with("error", "Citizen ID sudah terdaftar."));
    }
    if existing_name.is_some() {
        return Ok(Redirect::to(login_url).with("error", "Nama sudah terdaftar."));
    }

    let pin_hash = hash::make(pin).await?;
    let unit_code = form.unit_code.clone();
    let gender = form.jenis_kelamin.clone();
    let batch = form.batch;
    let phone = phone.clone();
    let citizen_id = citizen_id.clone();
    let name_for_insert = name.clone();
    let names = form.academy_doc_name.clone();

    // Proses gambar sebelum disimpan. Jika penyimpanan gagal, akun pending dan
    // berkas yang sudah tersimpan ikut dibersihkan.
    let user_id: i64 = laravel::db::query!(
        "INSERT INTO user_rh (full_name, pin, position, division, role, batch, citizen_id, no_hp_ic, jenis_kelamin, is_verified, is_active, unit_code) VALUES ({name_for_insert}, {pin_hash}, 'trainee', 'Medis', 'Staff', {batch}, {citizen_id}, {phone}, {gender}, 0, 0, {unit_code})"
    )
    .insert_returning_id()
    .await?
    .ok_or_else(|| laravel::Error::msg("insert akun tidak mengembalikan id"))?;

    let batch_letter = char::from_u32(64 + batch as u32).unwrap_or('A');
    let code = staff_code(&name, batch_letter, user_id);
    let folder = format!("user_{user_id}-{}", code.to_ascii_lowercase());
    let mut stored_paths = Vec::new();
    let mut ordinary_paths = serde_json::Map::new();
    let mut academy = Vec::new();
    for upload in &uploads {
        let filename = if upload.field.starts_with("academy_") {
            let random_id = upload.document_id.as_deref().unwrap_or_default();
            format!("academy_{random_id}.{}", upload.extension)
        } else {
            format!("{}.{}", upload.field, upload.extension)
        };
        let disk_path = format!("user_docs/{folder}/{filename}");
        if let Err(error) = storage::put(&disk_path, upload.bytes.as_slice()).await {
            cleanup_registration(user_id, &stored_paths).await;
            return Err(error);
        }
        let legacy_path = format!("storage/{disk_path}");
        if upload.field.starts_with("academy_") {
            let name_index: usize = upload.field.trim_start_matches("academy_").parse().unwrap_or(0);
            let id = filename
                .strip_prefix("academy_")
                .and_then(|value| value.split('.').next())
                .unwrap_or_default();
            academy.push(serde_json::json!({
                "id": id,
                "name": sanitize_doc_name(names.get(name_index).map(String::as_str).unwrap_or("")),
                "path": legacy_path,
            }));
        } else {
            ordinary_paths.insert(upload.field.clone(), serde_json::json!(legacy_path));
        }
        stored_paths.push(disk_path);
    }

    let kode = code.clone();
    let academy_json = if academy.is_empty() {
        None
    } else {
        Some(serde_json::Value::Array(academy).to_string())
    };
    let result: laravel::Result<()> = async {
        laravel::db::query!("UPDATE user_rh SET kode_nomor_induk_rs = {kode} WHERE id = {user_id}")
            .update()
            .await?;
        for (column, path) in &ordinary_paths {
            let path = path.as_str().unwrap_or_default();
            let _ = match column.as_str() {
                "file_ktp" => {
                    laravel::db::query!("UPDATE user_rh SET file_ktp = {path} WHERE id = {user_id}")
                        .update()
                        .await?
                }
                "file_skb" => {
                    laravel::db::query!("UPDATE user_rh SET file_skb = {path} WHERE id = {user_id}")
                        .update()
                        .await?
                }
                "file_sim" => {
                    laravel::db::query!("UPDATE user_rh SET file_sim = {path} WHERE id = {user_id}")
                        .update()
                        .await?
                }
                "file_kta" => {
                    laravel::db::query!("UPDATE user_rh SET file_kta = {path} WHERE id = {user_id}")
                        .update()
                        .await?
                }
                "sertifikat_heli" => {
                    laravel::db::query!("UPDATE user_rh SET sertifikat_heli = {path} WHERE id = {user_id}")
                        .update()
                        .await?
                }
                "sertifikat_operasi" => {
                    laravel::db::query!("UPDATE user_rh SET sertifikat_operasi = {path} WHERE id = {user_id}")
                        .update()
                        .await?
                }
                _ => unreachable!("field dokumen berasal dari allowlist"),
            };
        }
        if let Some(json) = &academy_json {
            laravel::db::query!("UPDATE user_rh SET dokumen_lainnya = {json} WHERE id = {user_id}")
                .update()
                .await?;
        }
        Ok(())
    }
    .await;
    if let Err(error) = result {
        cleanup_registration(user_id, &stored_paths).await;
        return Err(error);
    }

    Ok(Redirect::to(login_url).with(
        "success",
        "Registrasi berhasil. Akun menunggu verifikasi dan aktivasi manager sebelum bisa login.",
    ))
}

pub(crate) fn encode_upload(field: &str, file: &UploadedFile) -> laravel::Result<EncodedUpload> {
    if file.size() > MAX_UPLOAD_BYTES {
        return Err(upload_error("Ukuran dokumen maksimal 1 MB."));
    }
    let bytes = std::fs::read(file.path())?;
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(20_000);
    limits.max_image_height = Some(20_000);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let format = reader
        .format()
        .ok_or_else(|| upload_error("Dokumen harus JPG atau PNG."))?;
    let extension = match format {
        image::ImageFormat::Jpeg => "jpg",
        image::ImageFormat::Png => "png",
        _ => return Err(upload_error("Dokumen harus JPG atau PNG.")),
    };
    let mut image = reader.decode()?;
    let (width, height) = image::GenericImageView::dimensions(&image);
    if width > 1200 {
        let new_height = ((height as f64 * 1200.0 / width as f64) as u32).max(1);
        image = image.resize_exact(1200, new_height, ResizeFilter::Lanczos3);
    }
    let mut output = Vec::new();
    match format {
        image::ImageFormat::Jpeg => {
            for quality in (70..=90).rev().step_by(5) {
                output.clear();
                JpegEncoder::new_with_quality(&mut output, quality)
                    .encode_image(&image)
                    .map_err(|_| upload_error("Gagal memproses gambar."))?;
                if output.len() <= 300_000 || quality == 70 {
                    break;
                }
            }
        }
        image::ImageFormat::Png => {
            let encoder = PngEncoder::new_with_quality(&mut output, CompressionType::Best, FilterType::Adaptive);
            encoder
                .write_image(image.as_bytes(), image.width(), image.height(), image.color().into())
                .map_err(|_| upload_error("Gagal memproses gambar."))?;
        }
        _ => unreachable!(),
    }
    let document_id = if field.starts_with("academy_") {
        Some(random_hex_id()?)
    } else {
        None
    };
    Ok(EncodedUpload {
        field: field.to_owned(),
        extension,
        bytes: output,
        document_id,
    })
}

fn upload_error(message: &str) -> laravel::Error {
    laravel::Error::new(
        400,
        std::io::Error::new(std::io::ErrorKind::InvalidData, message.to_owned()),
    )
}

async fn cleanup_registration(user_id: i64, paths: &[String]) {
    for path in paths {
        let _ = storage::delete(path).await;
    }
    let _ = laravel::db::query!("DELETE FROM user_rh WHERE id = {user_id}")
        .delete()
        .await;
}

fn valid_pin(pin: &str) -> bool {
    pin.len() == 4 && pin.bytes().all(|byte| byte.is_ascii_digit())
}

pub(crate) fn medical_base_name(name: &str) -> String {
    let normalized = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut base = normalized.clone();
    for prefix in ["dr.", "dr ", "drg.", "drg ", "prof.", "prof ", "ir.", "ir "] {
        if base.to_ascii_lowercase().starts_with(prefix) {
            base = base[prefix.len()..].trim().to_owned();
            break;
        }
    }
    loop {
        let lower = base.to_lowercase();
        if lower.ends_with(" specialist") {
            base.truncate(base.len() - " specialist".len());
        } else if ["a. md kep.", "a. md kep", "s. ked.", "s. ked"]
            .iter()
            .any(|suffix| lower.ends_with(suffix))
        {
            let suffix = ["a. md kep.", "a. md kep", "s. ked.", "s. ked"]
                .iter()
                .find(|suffix| lower.ends_with(**suffix))
                .copied()
                .unwrap_or_default();
            base.truncate(base.len() - suffix.len());
            base = base.trim().trim_end_matches(',').trim().to_owned();
        } else if let Some((before, last)) = base.rsplit_once(',') {
            let credential = last.trim().to_ascii_lowercase();
            if credential.starts_with("sp.")
                && credential[3..]
                    .chars()
                    .all(|character| character.is_ascii_alphabetic() || character == '.' || character == '-')
            {
                base = before.trim().to_owned();
            } else {
                break;
            }
        } else {
            let last_start = base.rfind(char::is_whitespace).map(|index| index + 1).unwrap_or(0);
            let credential = base[last_start..].to_ascii_lowercase();
            if credential.starts_with("sp.") && credential.len() > 3 {
                base.truncate(last_start);
            } else {
                break;
            }
        }
    }
    base.trim().trim_end_matches(',').trim().to_owned()
}

fn staff_code(name: &str, batch: char, user_id: i64) -> String {
    let parts: Vec<&str> = name.split_whitespace().collect();
    let first = parts.first().copied().unwrap_or("");
    let last = parts.last().copied().unwrap_or("");
    let letters: Vec<char> = first.chars().take(2).chain(last.chars().take(2)).collect();
    let positions = letters
        .into_iter()
        .filter_map(|character| {
            let upper = character.to_ascii_uppercase();
            upper.is_ascii_uppercase().then(|| format!("{:02}", upper as u32 - 64))
        })
        .collect::<String>();
    format!("RH{batch}-{:02}{positions}", user_id)
}

fn sanitize_doc_name(name: &str) -> String {
    let normalized = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized.is_empty() {
        "File Lainnya".to_owned()
    } else {
        normalized
    }
}

pub(crate) fn random_hex_id() -> laravel::Result<String> {
    let mut bytes = [0_u8; 8];
    getrandom::fill(&mut bytes).map_err(|_| laravel::Error::msg("gagal membuat id dokumen acak"))?;
    use std::fmt::Write;
    let mut hex = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(hex, "{byte:02x}");
    }
    Ok(hex)
}

#[cfg(test)]
mod tests {
    use super::{medical_base_name, staff_code, valid_pin};

    #[test]
    fn registration_normalizes_medical_titles_and_builds_legacy_staff_codes() {
        assert_eq!(medical_base_name("  dr. Synthetic Tester, Sp.OG  "), "Synthetic Tester");
        assert_eq!(medical_base_name("Prof. Sample Person, S. Ked"), "Sample Person");
        assert_eq!(staff_code("Synthetic Tester", 'C', 1), "RHC-0119252005");
        assert!(valid_pin("0420"));
        assert!(!valid_pin("420"));
        assert!(!valid_pin("12a4"));
    }
}

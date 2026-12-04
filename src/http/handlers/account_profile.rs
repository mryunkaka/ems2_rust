use laravel::auth::Auth;
use laravel::http::UploadedFile;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde::Serialize;

use crate::http::handlers::{auth, registration};
use crate::models::User;

#[derive(Serialize, laravel::db::FromRow)]
pub struct AccountProfile {
    full_name: String,
    citizen_id: Option<String>,
    no_hp_ic: Option<String>,
    jenis_kelamin: Option<String>,
    batch: Option<i32>,
    tanggal_masuk: Option<String>,
    tanggal_lahir_ic: Option<String>,
    specialist_degrees: Option<String>,
    position: Option<String>,
    has_file_ktp: bool,
    has_file_skb: bool,
    has_file_kta: bool,
    has_file_kontrak_kerja: bool,
    has_staff_code: bool,
    #[serde(skip)]
    file_ktp: Option<String>,
    #[serde(skip)]
    file_skb: Option<String>,
    #[serde(skip)]
    file_kta: Option<String>,
    #[serde(skip)]
    file_kontrak_kerja: Option<String>,
    #[serde(skip)]
    kode_nomor_induk_rs: Option<String>,
}

#[laravel::input]
#[validate(anyone)]
pub struct UpdateAccountProfile {
    full_name: String,
    citizen_id: String,
    no_hp_ic: String,
    jenis_kelamin: String,
    tanggal_masuk: String,
    tanggal_lahir_ic: String,
    specialist_degrees: Option<String>,
    batch: Option<i32>,
    #[validate(mimes("image/jpeg", "image/png"), max_kilobytes(1024))]
    file_ktp: Option<UploadedFile>,
    #[validate(mimes("image/jpeg", "image/png"), max_kilobytes(1024))]
    file_skb: Option<UploadedFile>,
    #[validate(mimes("image/jpeg", "image/png"), max_kilobytes(1024))]
    file_kta: Option<UploadedFile>,
    #[validate(mimes("image/jpeg", "image/png"), max_kilobytes(1024))]
    file_kontrak_kerja: Option<UploadedFile>,
}

pub async fn show(auth: Auth<User>) -> laravel::Result<Response> {
    let Some(user) = auth.user().await? else {
        return Ok(Redirect::to("/login").into_response());
    };
    let user_id = user.id;
    let profile = laravel::db::query!(
        "SELECT full_name, citizen_id, no_hp_ic, jenis_kelamin, batch, DATE_FORMAT(tanggal_masuk, '%Y-%m-%d') AS tanggal_masuk, DATE_FORMAT(tanggal_lahir_ic, '%Y-%m-%d') AS tanggal_lahir_ic, specialist_degrees, position, file_ktp, file_skb, file_kta, file_kontrak_kerja, kode_nomor_induk_rs, (file_ktp IS NOT NULL AND file_ktp <> '') AS has_file_ktp, (file_skb IS NOT NULL AND file_skb <> '') AS has_file_skb, (file_kta IS NOT NULL AND file_kta <> '') AS has_file_kta, (file_kontrak_kerja IS NOT NULL AND file_kontrak_kerja <> '') AS has_file_kontrak_kerja, (kode_nomor_induk_rs IS NOT NULL AND kode_nomor_induk_rs <> '') AS has_staff_code FROM user_rh WHERE id = {user_id} LIMIT 1"
    )
    .select_one_as::<AccountProfile>()
    .await?;
    let Some(profile) = profile else {
        laravel::abort!(404, "Profil akun tidak ditemukan.");
    };
    Ok(Json(serde_json::to_value(profile)?).into_response())
}

pub async fn update(auth: Auth<User>, input: ValidRequest<UpdateAccountProfile>) -> laravel::Result<Redirect> {
    let Some(user) = auth.user().await? else {
        return Ok(Redirect::to("/login"));
    };
    let (form, _) = input.into_parts();
    let user_id = user.id;
    let current: Option<AccountProfile> = laravel::db::query!(
        "SELECT full_name, citizen_id, no_hp_ic, jenis_kelamin, batch, DATE_FORMAT(tanggal_masuk, '%Y-%m-%d') AS tanggal_masuk, DATE_FORMAT(tanggal_lahir_ic, '%Y-%m-%d') AS tanggal_lahir_ic, specialist_degrees, position, file_ktp, file_skb, file_kta, file_kontrak_kerja, kode_nomor_induk_rs, (file_ktp IS NOT NULL AND file_ktp <> '') AS has_file_ktp, (file_skb IS NOT NULL AND file_skb <> '') AS has_file_skb, (file_kta IS NOT NULL AND file_kta <> '') AS has_file_kta, (file_kontrak_kerja IS NOT NULL AND file_kontrak_kerja <> '') AS has_file_kontrak_kerja, (kode_nomor_induk_rs IS NOT NULL AND kode_nomor_induk_rs <> '') AS has_staff_code FROM user_rh WHERE id = {user_id} LIMIT 1"
    )
    .select_one_as()
    .await?;
    let Some(current) = current else {
        return Err(laravel::Error::msg("Profil akun tidak ditemukan."));
    };
    for (field, path, upload) in [
        ("KTP", current.file_ktp.as_deref(), form.file_ktp.as_ref()),
        ("SKB", current.file_skb.as_deref(), form.file_skb.as_ref()),
        ("KTA", current.file_kta.as_deref(), form.file_kta.as_ref()),
    ] {
        if path.is_none_or(|path| path.trim().is_empty()) && upload.is_none() {
            return Ok(profile_error(match field {
                "KTP" => "Upload KTP wajib diunggah.",
                "SKB" => "Upload SKB wajib diunggah.",
                _ => "Upload KTA wajib diunggah.",
            }));
        }
    }

    let citizen_id = form.citizen_id.trim().replace(' ', "").to_ascii_uppercase();
    if citizen_id.is_empty() {
        return Ok(profile_error("Citizen ID wajib diisi."));
    }
    if citizen_id.len() > 30
        || !citizen_id
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
    {
        return Ok(profile_error(
            "Citizen ID hanya boleh berisi HURUF BESAR dan ANGKA, tanpa spasi atau karakter khusus.",
        ));
    }
    if citizen_id.chars().count() < 6 {
        return Ok(profile_error("Citizen ID minimal 6 karakter."));
    }
    if !citizen_id.bytes().any(|byte| byte.is_ascii_uppercase()) {
        return Ok(profile_error("Citizen ID harus mengandung minimal 1 huruf."));
    }
    let full_name = normalize_name(&form.full_name);
    if full_name.is_empty() || full_name.chars().count() > 100 {
        return Ok(profile_error("Nama wajib diisi dan maksimal 100 karakter."));
    }
    if citizen_id == full_name.replace(' ', "").to_ascii_uppercase() {
        return Ok(profile_error("Citizen ID tidak boleh sama dengan Nama Medis."));
    }
    let phone = form.no_hp_ic.trim();
    if phone.is_empty() || phone.chars().count() > 20 {
        return Ok(profile_error("No HP IC wajib diisi dan maksimal 20 karakter."));
    }
    if !matches!(form.jenis_kelamin.as_str(), "Laki-laki" | "Perempuan") {
        return Ok(profile_error("Jenis kelamin wajib dipilih."));
    }
    if !valid_date(&form.tanggal_masuk) {
        return Ok(profile_error("Tanggal masuk wajib diisi dengan tanggal yang valid."));
    }
    if !valid_date(&form.tanggal_lahir_ic) {
        return Ok(profile_error(
            "Tanggal lahir IC sesuai KTP wajib diisi dengan tanggal yang valid.",
        ));
    }

    let batch = match current.batch.filter(|batch| *batch > 0) {
        Some(existing) => existing,
        None if current
            .kode_nomor_induk_rs
            .as_deref()
            .is_some_and(|code| !code.trim().is_empty()) =>
        {
            return Ok(profile_error("Batch tidak valid."));
        }
        None => match form.batch {
            Some(batch @ 1..=26) => batch,
            _ => return Ok(profile_error("Batch tidak valid.")),
        },
    };
    let position = auth::normalize_position(current.position.as_deref());
    if position != "trainee"
        && current
            .file_kontrak_kerja
            .as_deref()
            .is_none_or(|path| path.trim().is_empty())
        && form.file_kontrak_kerja.is_none()
    {
        return Ok(profile_error("Kontrak kerja wajib diunggah."));
    }
    let specialist_degrees = if position == "specialist" {
        match normalize_specialist_degrees(form.specialist_degrees.as_deref()) {
            Some(degrees) => Some(degrees),
            None => return Ok(profile_error("Gelar spesialis wajib diisi, contoh: Sp. B, Sp. OG.")),
        }
    } else {
        None
    };
    let display_name = display_name(&full_name, &position, specialist_degrees.as_deref());
    if display_name.chars().count() > 100 {
        return Ok(profile_error("Nama lengkap terlalu panjang."));
    }
    let duplicate: i64 =
        laravel::db::query!("SELECT COUNT(*) FROM user_rh WHERE full_name = {display_name} AND id <> {user_id}")
            .scalar()
            .await?
            .unwrap_or_default();
    if duplicate > 0 {
        return Ok(profile_error("Nama sudah digunakan oleh user lain."));
    }

    let tanggal_masuk = form.tanggal_masuk.trim();
    let tanggal_lahir_ic = form.tanggal_lahir_ic.trim();
    let kode_nomor_induk = if current.batch.filter(|batch| *batch > 0).is_none() {
        Some(staff_code(&full_name, batch, user_id))
    } else {
        None
    };
    let mut new_files: Vec<String> = Vec::new();
    let mut new_paths: Vec<(String, String, Option<String>)> = Vec::new();
    for (field, upload, old_path) in [
        ("file_ktp", form.file_ktp.as_ref(), current.file_ktp.as_ref()),
        ("file_skb", form.file_skb.as_ref(), current.file_skb.as_ref()),
        ("file_kta", form.file_kta.as_ref(), current.file_kta.as_ref()),
        (
            "file_kontrak_kerja",
            form.file_kontrak_kerja.as_ref(),
            current.file_kontrak_kerja.as_ref(),
        ),
    ] {
        let Some(upload) = upload else { continue };
        let encoded = match registration::encode_upload(field, upload) {
            Ok(encoded) => encoded,
            Err(_) => {
                cleanup_new_files(&new_files).await;
                return Ok(profile_error(
                    "Dokumen harus berupa JPG atau PNG yang valid, maksimal 1 MB.",
                ));
            }
        };
        let random_id = match registration::random_hex_id() {
            Ok(random_id) => random_id,
            Err(error) => {
                cleanup_new_files(&new_files).await;
                return Err(error);
            }
        };
        let disk_path = format!("user_docs/user_{user_id}/{field}_{random_id}.{}", encoded.extension);
        if laravel::storage::put(&disk_path, encoded.bytes.as_slice())
            .await
            .is_err()
        {
            cleanup_new_files(&new_files).await;
            return Err(laravel::Error::msg("Dokumen gagal disimpan."));
        }
        let legacy_path = format!("storage/{disk_path}");
        new_files.push(disk_path);
        new_paths.push((field.to_owned(), legacy_path, old_path.cloned()));
    }

    let file_ktp = replacement_path("file_ktp", &new_paths, current.file_ktp.as_deref());
    let file_skb = replacement_path("file_skb", &new_paths, current.file_skb.as_deref());
    let file_kta = replacement_path("file_kta", &new_paths, current.file_kta.as_deref());
    let file_kontrak_kerja = replacement_path("file_kontrak_kerja", &new_paths, current.file_kontrak_kerja.as_deref());

    let update_result = if let Some(kode_nomor_induk) = kode_nomor_induk {
        laravel::db::query!(
            "UPDATE user_rh SET full_name = {display_name}, citizen_id = {citizen_id}, no_hp_ic = {phone}, jenis_kelamin = {form.jenis_kelamin}, tanggal_masuk = {tanggal_masuk}, tanggal_lahir_ic = {tanggal_lahir_ic}, specialist_degrees = {specialist_degrees}, batch = {batch}, kode_nomor_induk_rs = {kode_nomor_induk}, file_ktp = {file_ktp}, file_skb = {file_skb}, file_kta = {file_kta}, file_kontrak_kerja = {file_kontrak_kerja} WHERE id = {user_id}"
        )
        .update()
        .await
    } else {
        laravel::db::query!(
            "UPDATE user_rh SET full_name = {display_name}, citizen_id = {citizen_id}, no_hp_ic = {phone}, jenis_kelamin = {form.jenis_kelamin}, tanggal_masuk = {tanggal_masuk}, tanggal_lahir_ic = {tanggal_lahir_ic}, specialist_degrees = {specialist_degrees}, file_ktp = {file_ktp}, file_skb = {file_skb}, file_kta = {file_kta}, file_kontrak_kerja = {file_kontrak_kerja} WHERE id = {user_id}"
        )
        .update()
        .await
    };
    if update_result.is_err() {
        cleanup_new_files(&new_files).await;
        return Err(update_result.expect_err("profile update error"));
    }
    for (_, _, old_path) in &new_paths {
        if let Some(old_path) = old_path
            .as_deref()
            .filter(|path| crate::http::handlers::profile_documents::valid_document_path(path))
            && let Some(relative) = old_path.strip_prefix("storage/")
        {
            let _ = laravel::storage::delete(relative).await;
        }
    }

    Ok(Redirect::to("/account/documents").with("success", "Profil akun berhasil diperbarui."))
}

fn replacement_path(
    field: &str,
    replacements: &[(String, String, Option<String>)],
    current: Option<&str>,
) -> Option<String> {
    replacements
        .iter()
        .find(|(replacement_field, _, _)| replacement_field == field)
        .map(|(_, path, _)| path.clone())
        .or_else(|| current.map(ToOwned::to_owned))
}

async fn cleanup_new_files(files: &[String]) {
    for path in files {
        let _ = laravel::storage::delete(path).await;
    }
}

fn profile_error(message: &'static str) -> Redirect {
    Redirect::to("/account/documents").with("error", message)
}

fn normalize_name(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn valid_date(value: &str) -> bool {
    let Ok(format) = time::format_description::parse_borrowed::<1>("[year]-[month]-[day]") else {
        return false;
    };
    time::Date::parse(value.trim(), &format).is_ok()
}

fn normalize_specialist_degrees(value: Option<&str>) -> Option<String> {
    let value = value?.trim();
    if value.is_empty() || value.chars().count() > 255 {
        return None;
    }
    let items: Vec<_> = value.split(',').map(str::trim).collect();
    if items.is_empty() || items.len() > 12 {
        return None;
    }
    let mut degrees: Vec<String> = Vec::new();
    for item in items {
        let (prefix, code) = item.split_once('.')?;
        if !prefix.eq_ignore_ascii_case("sp") {
            return None;
        }
        let code: String = code.chars().filter(|character| !character.is_whitespace()).collect();
        if code.is_empty()
            || code.chars().count() > 20
            || !code
                .chars()
                .all(|character| character.is_alphabetic() || matches!(character, '.' | '-'))
            || !code.chars().next().is_some_and(char::is_alphabetic)
        {
            return None;
        }
        let degree = format!("Sp. {}", code.to_uppercase());
        if !degrees.iter().any(|existing| existing.eq_ignore_ascii_case(&degree)) {
            degrees.push(degree);
        }
    }
    Some(degrees.join(", "))
}

fn display_name(name: &str, position: &str, degrees: Option<&str>) -> String {
    let base_name = registration::medical_base_name(name);
    match position {
        "trainee" => base_name,
        "paramedic" => format!("{base_name}, A. Md Kep"),
        "co_asst" => format!("{base_name}, S. Ked"),
        "general_practitioner" => format!("dr. {base_name}"),
        "specialist" => match degrees {
            Some(degrees) => format!("dr. {base_name} {degrees}"),
            None => format!("dr. {base_name}"),
        },
        _ => name.to_owned(),
    }
}

fn staff_code(name: &str, batch: i32, user_id: i64) -> String {
    let name = registration::medical_base_name(name).to_ascii_uppercase();
    let words: Vec<_> = name.split_whitespace().collect();
    let first = words.first().copied().unwrap_or_default();
    let last = words.last().copied().unwrap_or_default();
    let letters = first.chars().take(2).chain(last.chars().take(2));
    let positions: String = letters
        .filter_map(|letter| {
            if letter.is_ascii_uppercase() {
                Some(format!("{:02}", u32::from(letter) - u32::from('A') + 1))
            } else {
                None
            }
        })
        .collect();
    let batch_letter = char::from_u32(64 + batch as u32).unwrap_or('A');
    format!("RH{batch_letter}-{:02}{positions}", user_id)
}

#[cfg(test)]
mod tests {
    use super::{display_name, normalize_specialist_degrees};

    #[test]
    fn specialist_degrees_are_canonicalized_and_deduplicated() {
        assert_eq!(
            normalize_specialist_degrees(Some("Sp. b, sp. OG, Sp. B")).as_deref(),
            Some("Sp. B, Sp. OG")
        );
        assert!(normalize_specialist_degrees(Some("not a degree")).is_none());
    }

    #[test]
    fn medical_display_name_keeps_position_title_rules() {
        assert_eq!(
            display_name("dr. Jane Doe", "general_practitioner", None),
            "dr. Jane Doe"
        );
        assert_eq!(
            display_name("Jane Doe", "specialist", Some("Sp. B")),
            "dr. Jane Doe Sp. B"
        );
        assert_eq!(display_name("Jane Doe", "paramedic", None), "Jane Doe, A. Md Kep");
    }
}

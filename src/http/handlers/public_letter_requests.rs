use laravel::db;
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Json, OrAbort, Query, Redirect};
use laravel::storage;
use laravel::validation::{ValidRequest, invalid};
use serde::Serialize;

use crate::http::handlers::document_management::extraction;
use crate::http::handlers::events::validate_date;
use crate::http::middleware::normalize_division;

const MAX_ATTACHMENT_BYTES: usize = 1024 * 1024;

fn prepare_letter_image(bytes: &[u8], png: bool) -> Option<Vec<u8>> {
    use image::{ImageFormat, ImageReader, Limits, codecs::jpeg::JpegEncoder, imageops::FilterType};
    use std::io::Cursor;

    let format = if png { ImageFormat::Png } else { ImageFormat::Jpeg };
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(20_000);
    limits.max_image_height = Some(20_000);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let mut image = reader.decode().ok()?;
    if image.width() > 1200 {
        let height = ((u64::from(image.height()) * 1200 / u64::from(image.width())) as u32).max(1);
        image = image.resize_exact(1200, height, FilterType::Triangle);
    }
    let mut output = Vec::new();
    if png {
        image.write_to(&mut Cursor::new(&mut output), format).ok()?;
    } else {
        let image = image.to_rgb8();
        for quality in (70..=90).rev().step_by(5) {
            output.clear();
            JpegEncoder::new_with_quality(&mut output, quality)
                .encode_image(&image)
                .ok()?;
            if output.len() <= 400_000 {
                break;
            }
        }
    }
    (!output.is_empty()).then_some(output)
}

#[laravel::query]
pub struct CodePreview {
    #[validate(required, max_length(160))]
    institution_name: String,
}

pub async fn preview(Query(query): Query<CodePreview>) -> laravel::Result<Json<serde_json::Value>> {
    let institution = query.institution_name.trim();
    if institution.is_empty() {
        invalid!(institution_name => "Nama instansi wajib diisi.");
    }
    let code = db::transaction(async |tx| {
        crate::actions::letter_codes::generate(tx, "incoming", "SM", None, institution, false).await
    })
    .await?;
    Ok(Json(serde_json::json!({ "code": code })))
}

#[derive(Serialize)]
struct Recipient {
    id: i32,
    name: String,
    role: String,
    division: String,
}

fn division_scope(value: &str) -> String {
    match normalize_division(value).as_str() {
        "" => "All Divisi".into(),
        "medis" => "Medis".into(),
        "executive" => "Executive".into(),
        "secretary" => "Secretary".into(),
        "human capital" => "Human Capital".into(),
        "human resource" => "Human Resource".into(),
        "disciplinary committee" => "Disciplinary Committee".into(),
        "general affair" => "General Affair".into(),
        "medical affair" => "Medical Affair".into(),
        "forensic" => "Forensic".into(),
        _ => value.trim().chars().take(64).collect(),
    }
}

pub async fn index() -> laravel::Result<Page> {
    let recipients = db::query!(
        r#"SELECT id,full_name,role,COALESCE(division,'') AS division
        FROM user_rh WHERE is_active=1
        AND lower(trim(role)) IN ('director','vice director','lead manager','head manager')
        AND lower(trim(full_name)) NOT LIKE '%programmer%'
        ORDER BY CASE lower(trim(role)) WHEN 'director' THEN 1 WHEN 'vice director' THEN 2
          WHEN 'lead manager' THEN 3 ELSE 4 END, full_name"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Recipient> {
        Ok(Recipient {
            id: r.try_get("id")?,
            name: r.try_get("full_name")?,
            role: r.try_get("role")?,
            division: r.try_get("division")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    Ok(inertia::render("PublicLetterRequest", props! {recipients}))
}

#[laravel::input]
#[validate(anyone)]
pub struct LetterRequest {
    #[validate(required, max_length(160))]
    institution_name: String,
    #[validate(max_length(32))]
    letter_code: Option<String>,
    #[validate(required, max_length(160))]
    sender_name: String,
    #[validate(required, max_length(64))]
    sender_phone: String,
    #[validate(min_value(1))]
    target_user_id: i32,
    #[validate(required)]
    appointment_date: String,
    #[validate(required)]
    appointment_time: String,
    #[validate(required, max_length(255))]
    meeting_topic: String,
    #[validate(max_length(10000))]
    notes: Option<String>,
    #[validate(max_items(10))]
    attachments: Option<Vec<UploadedFile>>,
    #[validate(max_length(100000))]
    attachment_content: Option<String>,
}

pub async fn store(input: ValidRequest<LetterRequest>) -> laravel::Result<Redirect> {
    let (f, request) = input.into_parts();
    let created_ip: String = request.ip().to_string().chars().take(64).collect();
    validate_date(&f.appointment_date)?;
    let time = f.appointment_time.as_bytes();
    if time.len() != 5
        || time[2] != b':'
        || !time.iter().enumerate().all(|(i, b)| i == 2 || b.is_ascii_digit())
        || f.appointment_time[..2].parse::<u8>().unwrap_or(99) > 23
        || f.appointment_time[3..].parse::<u8>().unwrap_or(99) > 59
    {
        invalid!(appointment_time => "Jam temu tidak valid.");
    }
    if [&f.institution_name, &f.sender_name, &f.sender_phone, &f.meeting_topic]
        .iter()
        .any(|s| s.trim().is_empty())
    {
        invalid!(institution_name => "Semua data wajib diisi.");
    }

    let disk = storage::disk("local")?;
    let mut files = Vec::new();
    for file in f.attachments.iter().flatten() {
        let name = file
            .client_name()
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or_default()
            .to_owned();
        let ext = name.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
        let mut bytes = file
            .bytes()
            .await
            .map_err(|_| laravel::Error::msg("Lampiran gagal dibaca."))?;
        let valid = match ext.as_str() {
            "pdf" => bytes.starts_with(b"%PDF-"),
            "doc" => bytes.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]),
            "docx" => bytes.starts_with(b"PK\x03\x04"),
            "jpg" | "jpeg" => bytes.starts_with(&[0xff, 0xd8, 0xff]),
            "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
            "txt" => !bytes.contains(&0) && std::str::from_utf8(&bytes).is_ok(),
            _ => false,
        };
        if !valid || name.len() > 255 || bytes.len() > MAX_ATTACHMENT_BYTES {
            invalid!(attachments => "Format atau ukuran lampiran tidak valid.");
        }
        if matches!(ext.as_str(), "jpg" | "jpeg" | "png")
            && f.attachment_content.as_deref().unwrap_or_default().trim().is_empty()
        {
            invalid!(attachment_content => "Isi surat lengkap wajib diketik untuk lampiran foto.");
        }
        if matches!(ext.as_str(), "jpg" | "jpeg" | "png") {
            let png = ext == "png";
            let prepared = tokio::task::spawn_blocking(move || prepare_letter_image(&bytes, png))
                .await
                .map_err(|_| laravel::Error::msg("Pemrosesan gambar gagal."))?;
            let Some(image) = prepared else {
                invalid!(attachments => "Lampiran gambar tidak valid atau terlalu besar untuk diproses.");
            };
            bytes = image;
        }
        let token = db::query!("SELECT replace(gen_random_uuid()::text,'-','') AS token")
            .select_one()
            .await?
            .or_abort(500)?
            .try_get::<String>("token")?;
        let path = format!("letter-registry/{token}.{ext}");
        let extract_ext = ext.clone();
        let extract_bytes = bytes.clone();
        let extracted = tokio::task::spawn_blocking(move || extraction::extract(&extract_ext, &extract_bytes))
            .await
            .map_err(|_| laravel::Error::msg("Pemrosesan lampiran gagal."))?;
        let (content, status) = if let Some(text) = extracted {
            (Some(text), "done")
        } else if f.attachment_content.as_deref().is_some_and(|s| !s.trim().is_empty()) {
            (f.attachment_content.clone(), "manual")
        } else {
            (None, "unsupported")
        };
        files.push((path, name, bytes, content, status));
    }

    let mut written: Vec<String> = Vec::new();
    for (path, _, bytes, _, _) in &files {
        if let Err(e) = disk.put(path, bytes.as_slice()).await {
            for saved in &written {
                let _ = disk.delete(saved).await;
            }
            return Err(e);
        }
        written.push(path.clone());
    }
    let result = db::transaction(async |tx| {
        let row = db::query!(tx, r#"SELECT full_name,role,COALESCE(division,'') AS division FROM user_rh
            WHERE id={f.target_user_id} AND is_active=1
            AND lower(trim(role)) IN ('director','vice director','lead manager','head manager')
            AND lower(trim(full_name)) NOT LIKE '%programmer%'
            FOR SHARE"#).select_one().await?;
        let Some(row) = row else { invalid!(target_user_id => "Tujuan pertemuan tidak tersedia."); };
        let name: String = row.try_get("full_name")?;
        let role = match row.try_get::<String>("role")?.trim().to_lowercase().as_str() {
            "director" => "Director",
            "vice director" => "Vice Director",
            "lead manager" => "Lead Manager",
            "head manager" => "Head Manager",
            _ => unreachable!("recipient role was validated in the query"),
        };
        let scope = division_scope(&row.try_get::<String>("division")?);
        use crate::actions::letter_codes;
        letter_codes::lock(tx, "incoming").await?;
        let requested = letter_codes::normalize(f.letter_code.as_deref().unwrap_or_default());
        let code = if requested.is_empty() {
            letter_codes::generate(tx, "incoming", "SM", None, &f.institution_name, false).await?
        } else { requested };
        if code.len() > 32 { invalid!(letter_code => "Nomor surat terlalu panjang."); }
        if db::query!(tx, "SELECT id FROM incoming_letters WHERE letter_code={code}").select_one().await?.is_some() {
            invalid!(letter_code => "Nomor surat sudah digunakan.");
        }
        let id = db::query!(tx, r#"INSERT INTO incoming_letters
            (letter_code,institution_name,sender_name,sender_phone,meeting_topic,appointment_date,appointment_time,
             division_scope,target_user_id,target_name_snapshot,target_role_snapshot,notes,created_ip,submitted_at)
            VALUES ({code},{f.institution_name},{f.sender_name},{f.sender_phone},{f.meeting_topic},
              CAST({f.appointment_date} AS date),CAST({f.appointment_time} AS time),{scope},{f.target_user_id},{name},{role},{f.notes},{created_ip},CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')
            RETURNING id"#).select_one().await?.or_abort(500)?.try_get::<i64>("id")?;
        for (index,(path,name,_,content,status)) in files.iter().enumerate() {
            let status = *status;
            let order = index as i32 + 1;
            db::query!(tx, r#"INSERT INTO incoming_letter_attachments
                (incoming_letter_id,file_path,file_name,extracted_text,extraction_status,sort_order)
                VALUES ({id},{path},{name},{content},{status},{order})"#).statement().await?;
        }
        Ok(code)
    }).await;
    match result {
        Ok(code) => Ok(Redirect::to("/public/letter-request")
            .with("status", format!("Surat berhasil dikirim dengan nomor {code}."))),
        Err(error) => {
            for path in &written {
                let _ = disk.delete(path).await;
            }
            Err(error)
        }
    }
}

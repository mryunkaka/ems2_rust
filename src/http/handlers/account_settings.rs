use laravel::OrAbort;
use laravel::auth::Authenticated;
use laravel::db;
use laravel::hash::{self, Password};
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{IntoResponse, Json, Params, Redirect, StatusCode, Valid};
use laravel::storage::{self, FileResponse};
use laravel::validation::invalid;
use serde::Serialize;
use std::collections::HashMap;

use crate::models::UserRh;

const DATE_FIELDS: &[&str] = &[
    "tanggal_dikeluarkan_sertifikat_heli",
    "sertifikat_heli_valid_from",
    "sertifikat_heli_valid_until",
    "tanggal_dikeluarkan_sertifikat_operasi",
    "tanggal_dikeluarkan_sertifikat_operasi_plastik",
    "tanggal_dikeluarkan_sertifikat_operasi_kecil",
    "tanggal_dikeluarkan_sertifikat_operasi_besar",
    "tanggal_dikeluarkan_sertifikat_class_co_asst",
    "tanggal_dikeluarkan_sertifikat_class_paramedic",
];

const CERTIFICATE_DATES: &[(&str, &str)] = &[
    ("sertifikat_heli", "tanggal_dikeluarkan_sertifikat_heli"),
    ("sertifikat_operasi", "tanggal_dikeluarkan_sertifikat_operasi"),
    (
        "sertifikat_operasi_plastik",
        "tanggal_dikeluarkan_sertifikat_operasi_plastik",
    ),
    (
        "sertifikat_operasi_kecil",
        "tanggal_dikeluarkan_sertifikat_operasi_kecil",
    ),
    (
        "sertifikat_operasi_besar",
        "tanggal_dikeluarkan_sertifikat_operasi_besar",
    ),
    (
        "sertifikat_class_co_asst",
        "tanggal_dikeluarkan_sertifikat_class_co_asst",
    ),
    (
        "sertifikat_class_paramedic",
        "tanggal_dikeluarkan_sertifikat_class_paramedic",
    ),
];

pub(crate) const DOCUMENTS: &[&str] = &[
    "file_ktp",
    "file_skb",
    "file_sim",
    "file_kta",
    "file_kontrak_kerja",
    "sertifikat_heli",
    "sertifikat_operasi",
    "sertifikat_pelatihan",
    "file_visum",
    "sertifikat_operasi_plastik",
    "sertifikat_operasi_kecil",
    "sertifikat_operasi_besar",
    "sertifikat_class_co_asst",
    "sertifikat_class_paramedic",
];

fn required_documents(position: &str) -> Vec<&'static str> {
    let mut documents = vec!["file_ktp", "file_skb", "file_kta"];
    if position != "trainee" {
        documents.push("file_kontrak_kerja");
    }
    documents
}

fn promotion_fields(position: Option<&str>, role: &str) -> Vec<&'static str> {
    let mut fields = Vec::new();
    let position = super::promotion_requests::normalize_position(position.unwrap_or_default());
    match position.as_str() {
        "paramedic" => fields.push("tanggal_naik_paramedic"),
        "co_asst" => fields.push("tanggal_naik_co_asst"),
        "general_practitioner" => fields.push("tanggal_naik_dokter"),
        "specialist" => fields.push("tanggal_naik_dokter_spesialis"),
        _ => {}
    }
    let role = role.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    if matches!(
        role.as_str(),
        "probation manager"
            | "probation_manager"
            | "staff manager"
            | "assistant manager"
            | "assisten manager"
            | "lead manager"
            | "manager"
            | "head manager"
            | "vice director"
            | "director"
    ) {
        fields.push("tanggal_join_manager");
    }
    fields
}

#[derive(Serialize)]
struct Profile {
    full_name: String,
    position: Option<String>,
    specialist: bool,
    specialist_degrees: Option<String>,
    batch: Option<i32>,
    medical_code: Option<String>,
    joined: Option<String>,
    citizen_id: Option<String>,
    phone: Option<String>,
    gender: Option<String>,
    birth: Option<String>,
    documents: Vec<String>,
    available_documents: Vec<String>,
    required_documents: Vec<String>,
    academy_documents: Vec<AcademyDocument>,
    dates: serde_json::Map<String, serde_json::Value>,
    promotion_dates: serde_json::Map<String, serde_json::Value>,
}

#[derive(Serialize)]
struct AcademyDocument {
    id: String,
    name: String,
    available: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ProfileInput {
    #[validate(min_value(1), max_value(26))]
    batch: Option<i32>,
    #[validate(required, min_length(2), max_length(100))]
    full_name: String,
    #[validate(max_length(255))]
    specialist_degrees: Option<String>,
    #[validate(required, max_length(60))]
    citizen_id: String,
    #[validate(required, one_of("Laki-laki", "Perempuan"))]
    gender: String,
    #[validate(required, max_length(20))]
    phone: String,
    #[validate(required, date)]
    birth: String,
    #[validate(required, date)]
    joined: String,
    #[serde(default)]
    #[validate(max_items(14))]
    document_names: Vec<String>,
    #[serde(default)]
    #[validate(max_items(14), mimes("jpg", "jpeg", "png"), max_kilobytes(4096))]
    document_files: Vec<UploadedFile>,
    #[serde(default)]
    #[validate(max_items(14))]
    remove_documents: Vec<String>,
    #[serde(default)]
    #[validate(max_items(15))]
    date_names: Vec<String>,
    #[serde(default)]
    #[validate(max_items(15))]
    date_values: Vec<Option<String>>,
    #[serde(default)]
    #[validate(max_items(10))]
    academy_names: Vec<String>,
    #[serde(default)]
    #[validate(max_items(10), mimes("jpg", "jpeg", "png"), max_kilobytes(4096))]
    academy_files: Vec<UploadedFile>,
    old_pin: Option<Password>,
    #[validate(regex(r"\A[0-9]{4}\z"))]
    new_pin: Option<Password>,
    confirm_pin: Option<Password>,
}

pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    let row = db::query!(
        "SELECT full_name,position,batch,kode_nomor_induk_rs,tanggal_masuk::text AS joined,citizen_id,no_hp_ic,jenis_kelamin,tanggal_lahir_ic::text AS birth,(to_jsonb(u) - 'pin' - 'api_token' - 'remember_token')::text AS fields FROM user_rh u WHERE id={user.id}::bigint"
    ).select_one().await?;
    let Some(row) = row else {
        laravel::abort!(404);
    };
    let fields: serde_json::Value = serde_json::from_str(&row.try_get::<String>("fields")?)?;
    let recoveries = document_recoveries(user.id).await?;
    let documents: Vec<String> = DOCUMENTS
        .iter()
        .filter(|key| fields[**key].as_str().is_some_and(|s| !s.is_empty()))
        .map(|key| key.to_string())
        .collect();
    let mut available_documents = Vec::new();
    for key in &documents {
        if let Some(path) = fields[key].as_str() {
            if available_document_path(user.id, path, &recoveries).await?.is_some() {
                available_documents.push(key.clone());
            }
        }
    }
    let mut academy_documents = Vec::new();
    for doc in super::user_management::other_documents(fields["dokumen_lainnya"].as_str()) {
        let available = available_document_path(user.id, &doc.path, &recoveries)
            .await?
            .is_some();
        academy_documents.push(AcademyDocument {
            id: doc.id,
            name: doc.label,
            available,
        });
    }
    let position: Option<String> = row.try_get("position")?;
    let normalized_position = super::promotion_requests::normalize_position(position.as_deref().unwrap_or_default());
    let required_documents = required_documents(&normalized_position);
    let promotions = promotion_fields(position.as_deref(), &user.role);
    let profile = Profile {
        full_name: row.try_get("full_name")?,
        specialist: normalized_position == "specialist",
        specialist_degrees: fields["specialist_degrees"].as_str().map(str::to_owned),
        position,
        batch: row.try_get("batch")?,
        medical_code: row.try_get("kode_nomor_induk_rs")?,
        joined: row.try_get("joined")?,
        citizen_id: row.try_get("citizen_id")?,
        phone: row.try_get("no_hp_ic")?,
        gender: row.try_get("jenis_kelamin")?,
        birth: row.try_get("birth")?,
        documents,
        available_documents,
        required_documents: required_documents.into_iter().map(str::to_owned).collect(),
        academy_documents,
        dates: DATE_FIELDS
            .iter()
            .map(|key| (key.to_string(), fields[*key].clone()))
            .collect(),
        promotion_dates: promotions
            .iter()
            .map(|key| (key.to_string(), fields[*key].clone()))
            .collect(),
    };
    let unit = user.unit_code.as_deref().unwrap_or("roxwood");
    let rows = db::query!("SELECT dokumen_lainnya FROM user_rh WHERE lower(coalesce(unit_code,'roxwood'))=lower({unit}) AND nullif(btrim(dokumen_lainnya),'') IS NOT NULL ORDER BY id DESC LIMIT 250")
        .select().await?;
    let mut labels = std::collections::BTreeMap::new();
    for row in rows {
        let value: Option<String> = row.try_get("dokumen_lainnya")?;
        let mut seen = std::collections::HashSet::new();
        for doc in super::user_management::other_documents(value.as_deref()) {
            let name = doc.label.split_whitespace().collect::<Vec<_>>().join(" ");
            let key = name.to_lowercase();
            if !key.is_empty() && key != "file lainnya" && seen.insert(key.clone()) {
                let entry = labels.entry(key).or_insert((name, 0usize));
                entry.1 += 1;
            }
        }
    }
    // Exclude one-off labels that may identify a colleague.
    let suggestions: Vec<_> = labels
        .into_values()
        .filter(|(_, count)| *count > 1)
        .map(|(name, _)| name)
        .collect();
    Ok(inertia::render("AccountSettings", props! { profile, suggestions }))
}

pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Valid(mut form): Valid<ProfileInput>,
) -> laravel::Result<Redirect> {
    if form.academy_names.len() != form.academy_files.len()
        || form
            .academy_names
            .iter()
            .any(|name| name.trim().is_empty() || name.chars().count() > 255)
    {
        invalid!(academy_names => "Lengkapi nama dan gambar setiap dokumen tambahan.");
    }
    let edits = LegacyAcademyEdits {
        names: std::mem::take(&mut form.academy_names),
        files: std::mem::take(&mut form.academy_files)
            .into_iter()
            .enumerate()
            .collect(),
        ..Default::default()
    };
    save_profile(&user, form, Some(edits)).await
}

async fn save_profile(
    user: &UserRh,
    form: ProfileInput,
    mut academy: Option<LegacyAcademyEdits>,
) -> laravel::Result<Redirect> {
    if let Some(edits) = academy.as_ref() {
        let mut ids = std::collections::HashSet::new();
        if edits.ids.iter().filter(|id| !id.is_empty()).any(|id| !ids.insert(id))
            || edits.names.iter().any(|name| name.chars().count() > 255)
        {
            invalid!(academy_doc_name => "Nama atau ID dokumen tambahan tidak valid.");
        }
    }
    let account = db::query!(
        "SELECT position,batch,file_ktp,file_skb,file_kta,file_kontrak_kerja FROM user_rh WHERE id={user.id}::bigint"
    )
    .select_one()
    .await?
    .or_abort(404)?;
    let position: Option<String> = account.try_get("position")?;
    let normalized_position = super::promotion_requests::normalize_position(position.as_deref().unwrap_or_default());
    let citizen_id = form.citizen_id.replace(' ', "").to_ascii_uppercase();
    let name_without_spaces = form.full_name.replace(' ', "").to_uppercase();
    if citizen_id.len() < 6
        || citizen_id.len() > 30
        || !citizen_id.bytes().all(|c| c.is_ascii_alphanumeric())
        || !citizen_id.bytes().any(|c| c.is_ascii_alphabetic())
        || citizen_id == name_without_spaces
    {
        invalid!(citizen_id => "Citizen ID minimal 6 karakter alfanumerik, mengandung huruf, dan berbeda dari nama medis.");
    }
    if form.phone.trim().is_empty() {
        invalid!(phone => "No HP IC wajib diisi.");
    }
    let specialist_degrees = if normalized_position == "specialist" {
        let Some(degrees) = form
            .specialist_degrees
            .as_deref()
            .and_then(crate::actions::medical_codes::specialist_degrees)
        else {
            invalid!(specialist_degrees => "Gelar spesialis wajib diisi dengan format Sp. B, Sp. OG.");
        };
        Some(degrees)
    } else {
        None
    };
    let full_name = crate::actions::medical_codes::display_name(
        &form.full_name,
        &normalized_position,
        specialist_degrees.as_deref(),
    );
    if full_name.chars().count() > 100 {
        invalid!(full_name => "Nama medis terlalu panjang.");
    }
    let stored_batch: Option<i32> = account.try_get("batch")?;
    let Some(batch) = stored_batch
        .filter(|b| *b > 0)
        .or(form.batch)
        .filter(|b| (1..=26).contains(b))
    else {
        invalid!(batch => "Batch wajib diisi antara 1 dan 26.");
    };
    let base = crate::actions::medical_codes::base_name(&full_name);
    let medical_code = crate::actions::medical_codes::generate(user.id as i32, &base, batch);
    let promotions = promotion_fields(position.as_deref(), &user.role);
    let mut names = std::collections::HashSet::new();
    if form.document_names.len() != form.document_files.len()
        || form
            .document_names
            .iter()
            .chain(form.remove_documents.iter())
            .any(|name| !DOCUMENTS.contains(&name.as_str()) || !names.insert(name.clone()))
    {
        invalid!(document_names => "Pilihan dokumen tidak valid.");
    }
    for field in required_documents(&normalized_position) {
        let existing: Option<String> = account.try_get(field)?;
        if form.remove_documents.iter().any(|name| name == field)
            || (!form.document_names.iter().any(|name| name == field)
                && existing.as_deref().is_none_or(|path| path.trim().is_empty()))
        {
            invalid!(document_names => "KTP, SKB, KTA dan kontrak kerja bagi non-trainee wajib tersedia.");
        }
    }
    if form.date_names.len() != form.date_values.len()
        || form.date_names.iter().any(|name| {
            (!DATE_FIELDS.contains(&name.as_str()) && !promotions.contains(&name.as_str()))
                || !names.insert(name.clone())
        })
        || form
            .date_values
            .iter()
            .flatten()
            .any(|value| !value.is_empty() && chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").is_err())
    {
        invalid!(date_names => "Tanggal dokumen tidak valid.");
    }
    let mut dates: serde_json::Map<String, serde_json::Value> = form
        .date_names
        .into_iter()
        .zip(form.date_values.into_iter().map(Option::unwrap_or_default))
        .map(|(name, value)| {
            (
                name,
                if value.is_empty() {
                    serde_json::Value::Null
                } else {
                    value.into()
                },
            )
        })
        .collect();
    if promotions
        .iter()
        .any(|field| dates.get(*field).and_then(|value| value.as_str()).is_none())
    {
        invalid!(date_names => "Tanggal kenaikan yang sesuai jabatan wajib diisi.");
    }
    for (document, date) in CERTIFICATE_DATES {
        if form.document_names.iter().any(|name| name == document)
            && dates.get(*date).and_then(|value| value.as_str()).is_none()
        {
            invalid!(date_names => "Tanggal dikeluarkan wajib diisi saat mengunggah sertifikat.");
        }
        if form.remove_documents.iter().any(|name| name == document) {
            dates.insert((*date).into(), serde_json::Value::Null);
            if *document == "sertifikat_heli" {
                dates.insert("sertifikat_heli_valid_from".into(), serde_json::Value::Null);
                dates.insert("sertifikat_heli_valid_until".into(), serde_json::Value::Null);
            }
        }
    }
    let start = dates.get("sertifikat_heli_valid_from").and_then(|v| v.as_str());
    let end = dates.get("sertifikat_heli_valid_until").and_then(|v| v.as_str());
    if start.is_some() != end.is_some()
        || (form.document_names.iter().any(|name| name == "sertifikat_heli") && (start.is_none() || end.is_none()))
    {
        invalid!(date_names => "Tanggal awal dan akhir masa berlaku sertifikat Heli wajib diisi saat mengunggah.");
    }
    if matches!((start, end), (Some(start), Some(end)) if start > end) {
        invalid!(date_names => "Akhir masa berlaku harus setelah tanggal awal.");
    }
    let dates = serde_json::Value::Object(dates).to_string();
    let pin_hash = if form.new_pin.is_some() || form.old_pin.is_some() || form.confirm_pin.is_some() {
        let (Some(old), Some(new), Some(confirm)) = (&form.old_pin, &form.new_pin, &form.confirm_pin) else {
            invalid!(new_pin => "Lengkapi PIN lama, PIN baru, dan konfirmasi.");
        };
        if old.as_str().len() != 4
            || !old.as_str().bytes().all(|c| c.is_ascii_digit())
            || old.as_str() == new.as_str()
            || !hash::check(old.as_str(), &user.password).await
            || new.as_str() != confirm.as_str()
        {
            invalid!(new_pin => "PIN lama atau konfirmasi PIN tidak cocok.");
        }
        Some(hash::make(new.as_str()).await?)
    } else {
        None
    };
    let duplicate =
        db::query!("SELECT id FROM user_rh WHERE lower(full_name)=lower({full_name}) AND id <> {user.id}::bigint")
            .select_one()
            .await?;
    if duplicate.is_some() {
        invalid!(full_name => "Nama sudah digunakan.");
    }
    let mut changes = serde_json::Map::new();
    let mut stored = Vec::new();
    for (name, file) in form.document_names.into_iter().zip(form.document_files) {
        match file.store("managed-medical-documents").disk("local").await {
            Ok(path) => {
                stored.push(path.clone());
                changes.insert(name, path.into());
            }
            Err(error) => {
                cleanup(&stored).await;
                return Err(error);
            }
        }
    }
    for name in form.remove_documents {
        changes.insert(name, serde_json::Value::Null);
    }
    let mut academy_files = std::collections::BTreeMap::new();
    if let Some(edits) = academy.as_mut() {
        for (index, file) in std::mem::take(&mut edits.files) {
            if !matches!(file.content_type(), Some("image/jpeg" | "image/png")) || file.size() > 4096 * 1024 {
                cleanup(&stored).await;
                invalid!(academy_doc_file => "Dokumen tambahan harus JPG atau PNG maksimal 4 MB.");
            }
            if edits.deletes.get(index).is_some_and(|value| value == "1") {
                continue;
            }
            let mut random = [0u8; 8];
            if getrandom::fill(&mut random).is_err() {
                cleanup(&stored).await;
                laravel::abort!(500);
            }
            let id = random.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
            match file.store(&format!("account-academy/{}", user.id)).disk("local").await {
                Ok(path) => {
                    stored.push(path.clone());
                    academy_files.insert(index, (id, path));
                }
                Err(error) => {
                    cleanup(&stored).await;
                    return Err(error);
                }
            }
        }
    }
    let changed_documents = changes.keys().cloned().collect::<Vec<_>>();
    let changes = serde_json::Value::Object(changes).to_string();
    let empty = "{}";
    let result = db::transaction(async |tx| {
    let mut removed = Vec::new();
    if academy.is_some() && !changed_documents.is_empty() {
        let row = db::query!(tx, "SELECT to_jsonb(u)::text AS data FROM user_rh u WHERE id={user.id}::bigint FOR UPDATE")
            .select_one().await?.or_abort(404)?;
        let data: serde_json::Value = serde_json::from_str(&row.try_get::<String>("data")?)?;
        for field in &changed_documents {
            if let Some(path) = data[field].as_str().filter(|path| safe_document_path(path, user.id)) {
                removed.push(path.to_owned());
            }
        }
    }
    db::query!(tx,
        r#"UPDATE user_rh SET full_name={full_name},specialist_degrees=coalesce({specialist_degrees},specialist_degrees),citizen_id={citizen_id},
        no_hp_ic={form.phone},jenis_kelamin={form.gender},tanggal_lahir_ic={form.birth}::date,
        tanggal_masuk={form.joined}::date,pin=coalesce({pin_hash},pin),updated_at=CURRENT_TIMESTAMP,
        batch=CASE WHEN coalesce(batch,0)<=0 THEN {batch} ELSE batch END,
        kode_nomor_induk_rs=coalesce(nullif(kode_nomor_induk_rs,''),{medical_code}),
        tanggal_naik_paramedic=CASE WHEN jsonb_exists({dates}::jsonb,'tanggal_naik_paramedic') THEN ({dates}::jsonb->>'tanggal_naik_paramedic')::date ELSE tanggal_naik_paramedic END,
        tanggal_naik_co_asst=CASE WHEN jsonb_exists({dates}::jsonb,'tanggal_naik_co_asst') THEN ({dates}::jsonb->>'tanggal_naik_co_asst')::date ELSE tanggal_naik_co_asst END,
        tanggal_naik_dokter=CASE WHEN jsonb_exists({dates}::jsonb,'tanggal_naik_dokter') THEN ({dates}::jsonb->>'tanggal_naik_dokter')::date ELSE tanggal_naik_dokter END,
        tanggal_naik_dokter_spesialis=CASE WHEN jsonb_exists({dates}::jsonb,'tanggal_naik_dokter_spesialis') THEN ({dates}::jsonb->>'tanggal_naik_dokter_spesialis')::date ELSE tanggal_naik_dokter_spesialis END,
        tanggal_join_manager=CASE WHEN jsonb_exists({dates}::jsonb,'tanggal_join_manager') THEN ({dates}::jsonb->>'tanggal_join_manager')::date ELSE tanggal_join_manager END,
        documents_verified_at=CASE WHEN {changes}::jsonb <> {empty}::jsonb THEN NULL ELSE documents_verified_at END,
        documents_verified_by=CASE WHEN {changes}::jsonb <> {empty}::jsonb THEN NULL ELSE documents_verified_by END,
        documents_verified_hash=CASE WHEN {changes}::jsonb <> {empty}::jsonb THEN NULL ELSE documents_verified_hash END,
        file_ktp=CASE WHEN jsonb_exists({changes}::jsonb,'file_ktp') THEN {changes}::jsonb->>'file_ktp' ELSE file_ktp END,
        file_skb=CASE WHEN jsonb_exists({changes}::jsonb,'file_skb') THEN {changes}::jsonb->>'file_skb' ELSE file_skb END,
        file_sim=CASE WHEN jsonb_exists({changes}::jsonb,'file_sim') THEN {changes}::jsonb->>'file_sim' ELSE file_sim END,
        file_kta=CASE WHEN jsonb_exists({changes}::jsonb,'file_kta') THEN {changes}::jsonb->>'file_kta' ELSE file_kta END,
        file_kontrak_kerja=CASE WHEN jsonb_exists({changes}::jsonb,'file_kontrak_kerja') THEN {changes}::jsonb->>'file_kontrak_kerja' ELSE file_kontrak_kerja END,
        sertifikat_heli=CASE WHEN jsonb_exists({changes}::jsonb,'sertifikat_heli') THEN {changes}::jsonb->>'sertifikat_heli' ELSE sertifikat_heli END,
        sertifikat_operasi=CASE WHEN jsonb_exists({changes}::jsonb,'sertifikat_operasi') THEN {changes}::jsonb->>'sertifikat_operasi' ELSE sertifikat_operasi END,
        sertifikat_pelatihan=CASE WHEN jsonb_exists({changes}::jsonb,'sertifikat_pelatihan') THEN {changes}::jsonb->>'sertifikat_pelatihan' ELSE sertifikat_pelatihan END,
        file_visum=CASE WHEN jsonb_exists({changes}::jsonb,'file_visum') THEN {changes}::jsonb->>'file_visum' ELSE file_visum END,
        sertifikat_operasi_plastik=CASE WHEN jsonb_exists({changes}::jsonb,'sertifikat_operasi_plastik') THEN {changes}::jsonb->>'sertifikat_operasi_plastik' ELSE sertifikat_operasi_plastik END,
        sertifikat_operasi_kecil=CASE WHEN jsonb_exists({changes}::jsonb,'sertifikat_operasi_kecil') THEN {changes}::jsonb->>'sertifikat_operasi_kecil' ELSE sertifikat_operasi_kecil END,
        sertifikat_operasi_besar=CASE WHEN jsonb_exists({changes}::jsonb,'sertifikat_operasi_besar') THEN {changes}::jsonb->>'sertifikat_operasi_besar' ELSE sertifikat_operasi_besar END,
        sertifikat_class_co_asst=CASE WHEN jsonb_exists({changes}::jsonb,'sertifikat_class_co_asst') THEN {changes}::jsonb->>'sertifikat_class_co_asst' ELSE sertifikat_class_co_asst END,
        sertifikat_class_paramedic=CASE WHEN jsonb_exists({changes}::jsonb,'sertifikat_class_paramedic') THEN {changes}::jsonb->>'sertifikat_class_paramedic' ELSE sertifikat_class_paramedic END
,
        tanggal_dikeluarkan_sertifikat_heli=CASE WHEN jsonb_exists({dates}::jsonb,'tanggal_dikeluarkan_sertifikat_heli') THEN ({dates}::jsonb->>'tanggal_dikeluarkan_sertifikat_heli')::date ELSE tanggal_dikeluarkan_sertifikat_heli END,
        sertifikat_heli_valid_from=CASE WHEN jsonb_exists({dates}::jsonb,'sertifikat_heli_valid_from') THEN ({dates}::jsonb->>'sertifikat_heli_valid_from')::date ELSE sertifikat_heli_valid_from END,
        sertifikat_heli_valid_until=CASE WHEN jsonb_exists({dates}::jsonb,'sertifikat_heli_valid_until') THEN ({dates}::jsonb->>'sertifikat_heli_valid_until')::date ELSE sertifikat_heli_valid_until END,
        tanggal_dikeluarkan_sertifikat_operasi=CASE WHEN jsonb_exists({dates}::jsonb,'tanggal_dikeluarkan_sertifikat_operasi') THEN ({dates}::jsonb->>'tanggal_dikeluarkan_sertifikat_operasi')::date ELSE tanggal_dikeluarkan_sertifikat_operasi END,
        tanggal_dikeluarkan_sertifikat_operasi_plastik=CASE WHEN jsonb_exists({dates}::jsonb,'tanggal_dikeluarkan_sertifikat_operasi_plastik') THEN ({dates}::jsonb->>'tanggal_dikeluarkan_sertifikat_operasi_plastik')::date ELSE tanggal_dikeluarkan_sertifikat_operasi_plastik END,
        tanggal_dikeluarkan_sertifikat_operasi_kecil=CASE WHEN jsonb_exists({dates}::jsonb,'tanggal_dikeluarkan_sertifikat_operasi_kecil') THEN ({dates}::jsonb->>'tanggal_dikeluarkan_sertifikat_operasi_kecil')::date ELSE tanggal_dikeluarkan_sertifikat_operasi_kecil END,
        tanggal_dikeluarkan_sertifikat_operasi_besar=CASE WHEN jsonb_exists({dates}::jsonb,'tanggal_dikeluarkan_sertifikat_operasi_besar') THEN ({dates}::jsonb->>'tanggal_dikeluarkan_sertifikat_operasi_besar')::date ELSE tanggal_dikeluarkan_sertifikat_operasi_besar END,
        tanggal_dikeluarkan_sertifikat_class_co_asst=CASE WHEN jsonb_exists({dates}::jsonb,'tanggal_dikeluarkan_sertifikat_class_co_asst') THEN ({dates}::jsonb->>'tanggal_dikeluarkan_sertifikat_class_co_asst')::date ELSE tanggal_dikeluarkan_sertifikat_class_co_asst END,
        tanggal_dikeluarkan_sertifikat_class_paramedic=CASE WHEN jsonb_exists({dates}::jsonb,'tanggal_dikeluarkan_sertifikat_class_paramedic') THEN ({dates}::jsonb->>'tanggal_dikeluarkan_sertifikat_class_paramedic')::date ELSE tanggal_dikeluarkan_sertifikat_class_paramedic END
        WHERE id={user.id}::bigint"#
    ).statement().await?;
    if pin_hash.is_some() {
        db::query!(tx, "UPDATE login_devices SET expires_at=CURRENT_TIMESTAMP WHERE user_id={user.id}::bigint")
            .statement().await?;
    }
    db::query!(tx, r#"INSERT INTO account_update_logs
        (target_user_id,target_name,editor_user_id,editor_name,editor_role,action_type,summary)
        VALUES ({user.id}::bigint,{full_name},{user.id}::bigint,{full_name},{user.role},'self_update','Profil akun diperbarui')"#)
        .statement().await?;
    if let Some(edits) = academy {
        let row = db::query!(tx, "SELECT dokumen_lainnya FROM user_rh WHERE id={user.id}::bigint FOR UPDATE")
            .select_one().await?.or_abort(404)?;
        let raw: Option<String> = row.try_get("dokumen_lainnya")?;
        let docs = super::user_management::other_documents(raw.as_deref());
        let mut updated = Vec::new();
        let mut changed = false;
        let mut seen = std::collections::HashSet::new();
        for doc in docs {
            if let Some(index) = edits.ids.iter().position(|id| id == &doc.id) {
                seen.insert(index);
                if edits.deletes.get(index).is_some_and(|v| v == "1") {
                    changed = true;
                    if safe_document_path(&doc.path, user.id) { removed.push(doc.path); }
                    continue;
                }
                let name = edits.names.get(index).map(|v| v.split_whitespace().collect::<Vec<_>>().join(" "))
                    .filter(|v| !v.is_empty()).unwrap_or_else(|| doc.label.clone());
                let path = if let Some((_, path)) = academy_files.get(&index) {
                    if safe_document_path(&doc.path, user.id) { removed.push(doc.path); }
                    changed = true;
                    path.clone()
                } else {
                    doc.path
                };
                changed |= name != doc.label;
                updated.push(serde_json::json!({"id":doc.id,"name":name,"path":path}));
            } else {
                updated.push(serde_json::json!({"id":doc.id,"name":doc.label,"path":doc.path}));
            }
        }
        for (index, (id, path)) in &academy_files {
            if seen.contains(index) { continue; }
                let name = edits.names.get(*index).map(|value| value.split_whitespace().collect::<Vec<_>>().join(" "))
                    .filter(|value| !value.is_empty()).unwrap_or_else(|| "File Lainnya".to_owned());
                updated.push(serde_json::json!({"id":id,"name":name,"path":path}));
                changed = true;
        }
        if changed {
            let json = serde_json::Value::Array(updated).to_string();
            db::query!(tx, "UPDATE user_rh SET dokumen_lainnya={json},documents_verified_at=NULL,documents_verified_by=NULL,documents_verified_hash=NULL WHERE id={user.id}::bigint")
                .statement().await?;
        }
    }
    Ok(removed)
    }).await;
    match result {
        Ok(removed) => cleanup(&removed).await,
        Err(error) => {
            cleanup(&stored).await;
            return Err(error);
        }
    }
    Ok(Redirect::to("/dashboard/account-settings").with("status", "Pengaturan akun disimpan."))
}

async fn cleanup(paths: &[String]) {
    if let Ok(disk) = storage::disk("local") {
        for path in paths {
            let _ = disk.delete(path).await;
        }
    }
}

pub(super) async fn document_recoveries(user_id: u64) -> laravel::Result<HashMap<String, String>> {
    let id = user_id as i32;
    db::query!("SELECT reference_hash,file_path FROM user_document_recoveries WHERE user_id={id}")
        .select()
        .await?
        .into_iter()
        .map(|row| -> laravel::Result<_> { Ok((row.try_get("reference_hash")?, row.try_get("file_path")?)) })
        .collect()
}

pub(super) async fn available_document_path(
    user_id: u64,
    original: &str,
    recoveries: &HashMap<String, String>,
) -> laravel::Result<Option<String>> {
    let academy_prefix = format!("account-academy/{user_id}/");
    let allowed = original.starts_with("managed-medical-documents/")
        || original.starts_with("user-documents/")
        || original.starts_with("storage/user_docs/")
        || original.starts_with(&academy_prefix);
    if !allowed || original.contains("..") || original.contains('\\') {
        return Ok(None);
    }
    if storage::exists(original).await? {
        return Ok(Some(original.to_owned()));
    }
    let hash = super::user_management::reference_hash(original);
    if let Some(path) = recoveries.get(&hash) {
        if path.starts_with("user-documents/recovered/")
            && !path.contains("..")
            && !path.contains('\\')
            && storage::exists(path).await?
        {
            return Ok(Some(path.clone()));
        }
    }
    Ok(None)
}

pub async fn download(
    Authenticated(user): Authenticated<UserRh>,
    Params(name): Params<String>,
) -> laravel::Result<FileResponse> {
    if !DOCUMENTS.contains(&name.as_str()) {
        laravel::abort!(404);
    }
    let row = db::query!("SELECT to_jsonb(u)->>{name} AS path FROM user_rh u WHERE id={user.id}::bigint")
        .select_one()
        .await?;
    let path: Option<String> = match row {
        Some(row) => row.try_get("path")?,
        None => None,
    };
    let Some(path) = path else {
        laravel::abort!(404);
    };
    let recoveries = document_recoveries(user.id).await?;
    let path = available_document_path(user.id, &path, &recoveries)
        .await?
        .or_abort(404)?;
    storage::response(&path)
}

#[laravel::input]
#[validate(authenticated)]
pub struct AcademyInput {
    #[validate(max_length(255))]
    name: Option<String>,
    #[validate(mimes("jpg", "jpeg", "png"), max_kilobytes(4096))]
    file: Option<UploadedFile>,
}

pub async fn academy_store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<AcademyInput>,
) -> laravel::Result<Redirect> {
    save_academy(&user, None, form).await
}

pub async fn academy_update(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<String>,
    Valid(form): Valid<AcademyInput>,
) -> laravel::Result<Redirect> {
    save_academy(&user, Some(&id), form).await
}

async fn save_academy(user: &UserRh, id: Option<&str>, form: AcademyInput) -> laravel::Result<Redirect> {
    let name = form
        .name
        .as_deref()
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if name.is_empty() {
        invalid!(name => "Nama dokumen wajib diisi.");
    }
    if id.is_none() && form.file.is_none() {
        invalid!(file => "Pilih gambar JPG atau PNG.");
    }
    let mut random = [0u8; 8];
    if getrandom::fill(&mut random).is_err() {
        laravel::abort!(500);
    }
    let new_id = random.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let stored = match form.file {
        Some(file) => Some(
            file.store(&format!("account-academy/{}", user.id))
                .disk("local")
                .await?,
        ),
        None => None,
    };
    let result = change_academy(user.id, id, Some((&new_id, &name, stored.as_deref()))).await;
    match result {
        Ok(previous) => cleanup_academy(user.id, previous.as_deref()).await,
        Err(error) => {
            if let Some(path) = stored.as_ref() {
                cleanup(std::slice::from_ref(path)).await;
            }
            return Err(error);
        }
    }
    Ok(Redirect::to("/dashboard/account-settings").with("status", "Dokumen disimpan."))
}

pub async fn academy_destroy(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<String>,
) -> laravel::Result<Redirect> {
    let previous = change_academy(user.id, Some(&id), None).await?;
    cleanup_academy(user.id, previous.as_deref()).await;
    Ok(Redirect::to("/dashboard/account-settings").with("status", "Dokumen dihapus."))
}

async fn change_academy(
    user_id: u64,
    id: Option<&str>,
    change: Option<(&str, &str, Option<&str>)>,
) -> laravel::Result<Option<String>> {
    db::transaction(async |tx| {
        let row = db::query!(tx, "SELECT dokumen_lainnya FROM user_rh WHERE id={user_id} FOR UPDATE")
            .select_one().await?.or_abort(404)?;
        let raw: Option<String> = row.try_get("dokumen_lainnya")?;
        let documents = super::user_management::other_documents(raw.as_deref());
        if id.is_some_and(|id| !documents.iter().any(|doc| doc.id == id)) {
            laravel::abort!(404);
        }
        let mut previous = None;
        let mut updated = Vec::new();
        for doc in documents {
            if Some(doc.id.as_str()) == id {
                match change {
                    None => { previous = Some(doc.path); }
                    Some((_, name, path)) => {
                        let path = match path {
                            Some(path) => { previous = Some(doc.path); path.to_owned() }
                            None => doc.path,
                        };
                        updated.push(serde_json::json!({"id":doc.id,"name":name,"path":path}));
                    }
                }
            } else {
                updated.push(serde_json::json!({"id":doc.id,"name":doc.label,"path":doc.path}));
            }
        }
        if id.is_none() {
            if let Some((new_id, name, Some(path))) = change {
                updated.push(serde_json::json!({"id":new_id,"name":name,"path":path}));
            }
        }
        let json = serde_json::Value::Array(updated).to_string();
        db::query!(tx, "UPDATE user_rh SET dokumen_lainnya={json},documents_verified_at=NULL,documents_verified_by=NULL,documents_verified_hash=NULL WHERE id={user_id}")
            .statement().await?;
        Ok(previous)
    }).await
}

async fn cleanup_academy(user_id: u64, path: Option<&str>) {
    if let Some(path) =
        path.filter(|path| path.starts_with(&format!("account-academy/{user_id}/")) && !path.contains(".."))
    {
        cleanup(&[path.to_owned()]).await;
    }
}

pub async fn academy_download(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<String>,
) -> laravel::Result<FileResponse> {
    let row = db::query!("SELECT dokumen_lainnya FROM user_rh WHERE id={user.id}::bigint")
        .select_one()
        .await?
        .or_abort(404)?;
    let raw: Option<String> = row.try_get("dokumen_lainnya")?;
    let path = super::user_management::other_documents(raw.as_deref())
        .into_iter()
        .find(|doc| doc.id == id)
        .map(|doc| doc.path)
        .or_abort(404)?;
    let recoveries = document_recoveries(user.id).await?;
    let path = available_document_path(user.id, &path, &recoveries)
        .await?
        .or_abort(404)?;
    storage::response(&path)
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyDocumentDeletion {
    #[validate(max_length(100))]
    doc_field: Option<String>,
    #[validate(max_length(255))]
    academy_doc_id: Option<String>,
}

pub async fn legacy_delete_document(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyDocumentDeletion>,
) -> laravel::Result<laravel::http::Response> {
    let response = |status: StatusCode, ok: bool, message: &str| {
        (status, Json(serde_json::json!({"ok":ok,"message":message}))).into_response()
    };
    let field = form.doc_field.as_deref().unwrap_or_default();
    let academy_id = form.academy_doc_id.as_deref().filter(|s| !s.is_empty());
    if (academy_id.is_some() && field != "dokumen_lainnya") || (academy_id.is_none() && !DOCUMENTS.contains(&field)) {
        return Ok(response(
            StatusCode::UNPROCESSABLE_ENTITY,
            false,
            "Jenis dokumen tidak valid.",
        ));
    }
    let result = db::transaction(async |tx| {
        let row = db::query!(tx, "SELECT to_jsonb(u)::text AS data FROM user_rh u WHERE id={user.id}::bigint FOR UPDATE")
            .select_one().await?;
        let Some(row) = row else { return Ok(false); };
        let raw: String = row.try_get("data")?;
        let data: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
        let mut changes = serde_json::Map::new();
        let path = if let Some(id) = academy_id {
            let docs = super::user_management::other_documents(data["dokumen_lainnya"].as_str());
            let Some(doc) = docs.iter().find(|doc| doc.id == id) else { return Ok(false); };
            let path = doc.path.clone();
            let remaining = docs.iter().filter(|doc| doc.id != id)
                .map(|doc| serde_json::json!({"id":doc.id,"name":doc.label,"path":doc.path}))
                .collect::<Vec<_>>();
            changes.insert("dokumen_lainnya".into(), serde_json::Value::Array(remaining).to_string().into());
            path
        } else {
            let Some(path) = data[field].as_str().filter(|p| !p.is_empty()) else { return Ok(false); };
            changes.insert(field.into(), serde_json::Value::Null);
            if let Some((_, date)) = CERTIFICATE_DATES.iter().find(|(doc,_)| *doc == field) {
                changes.insert((*date).into(), serde_json::Value::Null);
            }
            if field == "sertifikat_heli" {
                changes.insert("sertifikat_heli_valid_from".into(), serde_json::Value::Null);
                changes.insert("sertifikat_heli_valid_until".into(), serde_json::Value::Null);
            }
            path.to_owned()
        };
        if !safe_document_path(&path, user.id) {
            return Ok(false);
        }
        let changes = serde_json::Value::Object(changes).to_string();
        db::query!(tx, r#"UPDATE user_rh SET
            file_ktp=CASE WHEN jsonb_exists({changes}::jsonb,'file_ktp') THEN NULL ELSE file_ktp END,
            file_skb=CASE WHEN jsonb_exists({changes}::jsonb,'file_skb') THEN NULL ELSE file_skb END,
            file_sim=CASE WHEN jsonb_exists({changes}::jsonb,'file_sim') THEN NULL ELSE file_sim END,
            file_kta=CASE WHEN jsonb_exists({changes}::jsonb,'file_kta') THEN NULL ELSE file_kta END,
            file_kontrak_kerja=CASE WHEN jsonb_exists({changes}::jsonb,'file_kontrak_kerja') THEN NULL ELSE file_kontrak_kerja END,
            sertifikat_heli=CASE WHEN jsonb_exists({changes}::jsonb,'sertifikat_heli') THEN NULL ELSE sertifikat_heli END,
            sertifikat_operasi=CASE WHEN jsonb_exists({changes}::jsonb,'sertifikat_operasi') THEN NULL ELSE sertifikat_operasi END,
            sertifikat_pelatihan=CASE WHEN jsonb_exists({changes}::jsonb,'sertifikat_pelatihan') THEN NULL ELSE sertifikat_pelatihan END,
            file_visum=CASE WHEN jsonb_exists({changes}::jsonb,'file_visum') THEN NULL ELSE file_visum END,
            sertifikat_operasi_plastik=CASE WHEN jsonb_exists({changes}::jsonb,'sertifikat_operasi_plastik') THEN NULL ELSE sertifikat_operasi_plastik END,
            sertifikat_operasi_kecil=CASE WHEN jsonb_exists({changes}::jsonb,'sertifikat_operasi_kecil') THEN NULL ELSE sertifikat_operasi_kecil END,
            sertifikat_operasi_besar=CASE WHEN jsonb_exists({changes}::jsonb,'sertifikat_operasi_besar') THEN NULL ELSE sertifikat_operasi_besar END,
            sertifikat_class_co_asst=CASE WHEN jsonb_exists({changes}::jsonb,'sertifikat_class_co_asst') THEN NULL ELSE sertifikat_class_co_asst END,
            sertifikat_class_paramedic=CASE WHEN jsonb_exists({changes}::jsonb,'sertifikat_class_paramedic') THEN NULL ELSE sertifikat_class_paramedic END,
            tanggal_dikeluarkan_sertifikat_heli=CASE WHEN jsonb_exists({changes}::jsonb,'tanggal_dikeluarkan_sertifikat_heli') THEN NULL ELSE tanggal_dikeluarkan_sertifikat_heli END,
            sertifikat_heli_valid_from=CASE WHEN jsonb_exists({changes}::jsonb,'sertifikat_heli_valid_from') THEN NULL ELSE sertifikat_heli_valid_from END,
            sertifikat_heli_valid_until=CASE WHEN jsonb_exists({changes}::jsonb,'sertifikat_heli_valid_until') THEN NULL ELSE sertifikat_heli_valid_until END,
            tanggal_dikeluarkan_sertifikat_operasi=CASE WHEN jsonb_exists({changes}::jsonb,'tanggal_dikeluarkan_sertifikat_operasi') THEN NULL ELSE tanggal_dikeluarkan_sertifikat_operasi END,
            tanggal_dikeluarkan_sertifikat_operasi_plastik=CASE WHEN jsonb_exists({changes}::jsonb,'tanggal_dikeluarkan_sertifikat_operasi_plastik') THEN NULL ELSE tanggal_dikeluarkan_sertifikat_operasi_plastik END,
            tanggal_dikeluarkan_sertifikat_operasi_kecil=CASE WHEN jsonb_exists({changes}::jsonb,'tanggal_dikeluarkan_sertifikat_operasi_kecil') THEN NULL ELSE tanggal_dikeluarkan_sertifikat_operasi_kecil END,
            tanggal_dikeluarkan_sertifikat_operasi_besar=CASE WHEN jsonb_exists({changes}::jsonb,'tanggal_dikeluarkan_sertifikat_operasi_besar') THEN NULL ELSE tanggal_dikeluarkan_sertifikat_operasi_besar END,
            tanggal_dikeluarkan_sertifikat_class_co_asst=CASE WHEN jsonb_exists({changes}::jsonb,'tanggal_dikeluarkan_sertifikat_class_co_asst') THEN NULL ELSE tanggal_dikeluarkan_sertifikat_class_co_asst END,
            tanggal_dikeluarkan_sertifikat_class_paramedic=CASE WHEN jsonb_exists({changes}::jsonb,'tanggal_dikeluarkan_sertifikat_class_paramedic') THEN NULL ELSE tanggal_dikeluarkan_sertifikat_class_paramedic END,
            dokumen_lainnya=CASE WHEN jsonb_exists({changes}::jsonb,'dokumen_lainnya') THEN {changes}::jsonb->>'dokumen_lainnya' ELSE dokumen_lainnya END,
            documents_verified_at=NULL, documents_verified_by=NULL, documents_verified_hash=NULL
            WHERE id={user.id}::bigint"#).statement().await?;
        storage::disk("local")?.delete(&path).await?;
        Ok(true)
    }).await?;
    if !result {
        return Ok(response(
            StatusCode::NOT_FOUND,
            false,
            "Dokumen tidak ditemukan atau lokasinya tidak valid.",
        ));
    }
    Ok(response(StatusCode::OK, true, "Dokumen berhasil dihapus permanen."))
}

fn safe_document_path(path: &str, user_id: u64) -> bool {
    !path.contains("..")
        && !path.contains('\\')
        && (path.starts_with("managed-medical-documents/")
            || path.starts_with("user-documents/")
            || path.starts_with(&format!("account-academy/{user_id}/"))
            || path.starts_with("storage/"))
}

#[derive(Default)]
struct LegacyAcademyEdits {
    ids: Vec<String>,
    names: Vec<String>,
    deletes: Vec<String>,
    files: std::collections::BTreeMap<usize, UploadedFile>,
}

#[derive(Default)]
struct AcademyUploads(std::collections::BTreeMap<String, UploadedFile>);

impl<'de> serde::Deserialize<'de> for AcademyUploads {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserialize_academy_uploads(deserializer).map(Self)
    }
}

impl laravel::validation::__private::Project for AcademyUploads {
    fn project<'a>(
        &'a self,
        raw: Option<&'a laravel::validation::InputValue>,
        ctx: &laravel::validation::__private::ProjectContext,
    ) -> laravel::validation::__private::Decoded<'a> {
        laravel::validation::__private::Project::project(&self.0, raw, ctx)
    }
}

fn deserialize_academy_uploads<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<std::collections::BTreeMap<String, UploadedFile>, D::Error> {
    struct UploadVisitor;
    impl<'de> serde::de::Visitor<'de> for UploadVisitor {
        type Value = std::collections::BTreeMap<String, UploadedFile>;
        fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
            formatter.write_str("an indexed list of academy uploads")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut files = Self::Value::new();
            let mut index = 0;
            while let Some(file) = seq.next_element::<Option<UploadedFile>>()? {
                if index >= 100 {
                    return Err(serde::de::Error::custom("Too many uploads"));
                }
                if let Some(file) = file {
                    files.insert(index.to_string(), file);
                }
                index += 1;
            }
            Ok(files)
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut files = Self::Value::new();
            while let Some((key, file)) = map.next_entry::<String, UploadedFile>()? {
                let index = key
                    .parse::<usize>()
                    .ok()
                    .filter(|index| *index < 100)
                    .ok_or_else(|| serde::de::Error::custom("Invalid upload index"))?;
                if files.insert(index.to_string(), file).is_some() {
                    return Err(serde::de::Error::custom("Duplicate upload index"));
                }
            }
            Ok(files)
        }
    }
    deserializer.deserialize_any(UploadVisitor)
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyProfileInput {
    #[validate(required, min_length(2), max_length(100))]
    full_name: String,
    #[validate(max_length(255))]
    specialist_degrees: Option<String>,
    #[validate(required, max_length(60))]
    citizen_id: String,
    #[validate(required, one_of("Laki-laki", "Perempuan"))]
    jenis_kelamin: String,
    #[validate(required, max_length(20))]
    no_hp_ic: String,
    #[validate(required, date)]
    tanggal_lahir_ic: String,
    #[validate(required, date)]
    tanggal_masuk: String,
    #[validate(min_value(1), max_value(26))]
    batch: Option<i32>,
    old_pin: Option<Password>,
    #[validate(regex(r"\A[0-9]{4}\z"))]
    new_pin: Option<Password>,
    confirm_pin: Option<Password>,
    #[serde(default)]
    delete_doc_fields: std::collections::HashMap<String, String>,
    #[serde(default)]
    #[validate(max_items(100))]
    academy_doc_id: Vec<String>,
    #[serde(default)]
    #[validate(max_items(100))]
    academy_doc_name: Vec<String>,
    #[serde(default)]
    #[validate(max_items(100))]
    academy_doc_delete: Vec<String>,
    #[serde(default)]
    academy_doc_file: AcademyUploads,
    #[validate(mimes("jpg", "jpeg", "png"), max_kilobytes(4096))]
    file_ktp: Option<UploadedFile>,
    #[validate(mimes("jpg", "jpeg", "png"), max_kilobytes(4096))]
    file_skb: Option<UploadedFile>,
    #[validate(mimes("jpg", "jpeg", "png"), max_kilobytes(4096))]
    file_sim: Option<UploadedFile>,
    #[validate(mimes("jpg", "jpeg", "png"), max_kilobytes(4096))]
    file_kta: Option<UploadedFile>,
    #[validate(mimes("jpg", "jpeg", "png"), max_kilobytes(4096))]
    file_kontrak_kerja: Option<UploadedFile>,
    #[validate(mimes("jpg", "jpeg", "png"), max_kilobytes(4096))]
    sertifikat_heli: Option<UploadedFile>,
    #[validate(mimes("jpg", "jpeg", "png"), max_kilobytes(4096))]
    sertifikat_operasi: Option<UploadedFile>,
    #[validate(mimes("jpg", "jpeg", "png"), max_kilobytes(4096))]
    sertifikat_pelatihan: Option<UploadedFile>,
    #[validate(mimes("jpg", "jpeg", "png"), max_kilobytes(4096))]
    file_visum: Option<UploadedFile>,
    #[validate(mimes("jpg", "jpeg", "png"), max_kilobytes(4096))]
    sertifikat_operasi_plastik: Option<UploadedFile>,
    #[validate(mimes("jpg", "jpeg", "png"), max_kilobytes(4096))]
    sertifikat_operasi_kecil: Option<UploadedFile>,
    #[validate(mimes("jpg", "jpeg", "png"), max_kilobytes(4096))]
    sertifikat_operasi_besar: Option<UploadedFile>,
    #[validate(mimes("jpg", "jpeg", "png"), max_kilobytes(4096))]
    sertifikat_class_co_asst: Option<UploadedFile>,
    #[validate(mimes("jpg", "jpeg", "png"), max_kilobytes(4096))]
    sertifikat_class_paramedic: Option<UploadedFile>,
    tanggal_dikeluarkan_sertifikat_heli: Option<String>,
    sertifikat_heli_valid_from: Option<String>,
    sertifikat_heli_valid_until: Option<String>,
    tanggal_dikeluarkan_sertifikat_operasi: Option<String>,
    tanggal_dikeluarkan_sertifikat_operasi_plastik: Option<String>,
    tanggal_dikeluarkan_sertifikat_operasi_kecil: Option<String>,
    tanggal_dikeluarkan_sertifikat_operasi_besar: Option<String>,
    tanggal_dikeluarkan_sertifikat_class_co_asst: Option<String>,
    tanggal_dikeluarkan_sertifikat_class_paramedic: Option<String>,
    tanggal_naik_paramedic: Option<String>,
    tanggal_naik_co_asst: Option<String>,
    tanggal_naik_dokter: Option<String>,
    tanggal_naik_dokter_spesialis: Option<String>,
    tanggal_join_manager: Option<String>,
}

pub async fn legacy_quick_save(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyProfileInput>,
) -> laravel::Result<Json<serde_json::Value>> {
    let (input, edits) = legacy_profile_input(form);
    let pin_changed = input.new_pin.is_some();
    let _ = save_profile(&user, input, Some(edits)).await?;
    Ok(Json(
        serde_json::json!({"ok":true,"message": if pin_changed { "Akun dan PIN berhasil diperbarui." } else { "Akun berhasil diperbarui." }}),
    ))
}

pub async fn legacy_update(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyProfileInput>,
) -> laravel::Result<Redirect> {
    let (input, edits) = legacy_profile_input(form);
    save_profile(&user, input, Some(edits)).await
}

fn legacy_profile_input(form: LegacyProfileInput) -> (ProfileInput, LegacyAcademyEdits) {
    let mut document_names = Vec::new();
    let mut document_files = Vec::new();
    if let Some(file) = form.file_ktp {
        document_names.push("file_ktp".to_owned());
        document_files.push(file);
    }
    if let Some(file) = form.file_skb {
        document_names.push("file_skb".to_owned());
        document_files.push(file);
    }
    if let Some(file) = form.file_sim {
        document_names.push("file_sim".to_owned());
        document_files.push(file);
    }
    if let Some(file) = form.file_kta {
        document_names.push("file_kta".to_owned());
        document_files.push(file);
    }
    if let Some(file) = form.file_kontrak_kerja {
        document_names.push("file_kontrak_kerja".to_owned());
        document_files.push(file);
    }
    if let Some(file) = form.sertifikat_heli {
        document_names.push("sertifikat_heli".to_owned());
        document_files.push(file);
    }
    if let Some(file) = form.sertifikat_operasi {
        document_names.push("sertifikat_operasi".to_owned());
        document_files.push(file);
    }
    if let Some(file) = form.sertifikat_pelatihan {
        document_names.push("sertifikat_pelatihan".to_owned());
        document_files.push(file);
    }
    if let Some(file) = form.file_visum {
        document_names.push("file_visum".to_owned());
        document_files.push(file);
    }
    if let Some(file) = form.sertifikat_operasi_plastik {
        document_names.push("sertifikat_operasi_plastik".to_owned());
        document_files.push(file);
    }
    if let Some(file) = form.sertifikat_operasi_kecil {
        document_names.push("sertifikat_operasi_kecil".to_owned());
        document_files.push(file);
    }
    if let Some(file) = form.sertifikat_operasi_besar {
        document_names.push("sertifikat_operasi_besar".to_owned());
        document_files.push(file);
    }
    if let Some(file) = form.sertifikat_class_co_asst {
        document_names.push("sertifikat_class_co_asst".to_owned());
        document_files.push(file);
    }
    if let Some(file) = form.sertifikat_class_paramedic {
        document_names.push("sertifikat_class_paramedic".to_owned());
        document_files.push(file);
    }
    let remove_documents = form
        .delete_doc_fields
        .into_iter()
        .filter(|(field, flag)| flag == "1" && DOCUMENTS.contains(&field.as_str()) && !document_names.contains(field))
        .map(|(field, _)| field)
        .collect();
    let mut date_names = Vec::new();
    let mut date_values = Vec::new();
    if let Some(value) = form.tanggal_dikeluarkan_sertifikat_heli {
        if !value.is_empty() {
            date_names.push("tanggal_dikeluarkan_sertifikat_heli".to_owned());
            date_values.push(value);
        }
    }
    if let Some(value) = form.sertifikat_heli_valid_from {
        if !value.is_empty() {
            date_names.push("sertifikat_heli_valid_from".to_owned());
            date_values.push(value);
        }
    }
    if let Some(value) = form.sertifikat_heli_valid_until {
        if !value.is_empty() {
            date_names.push("sertifikat_heli_valid_until".to_owned());
            date_values.push(value);
        }
    }
    if let Some(value) = form.tanggal_dikeluarkan_sertifikat_operasi {
        if !value.is_empty() {
            date_names.push("tanggal_dikeluarkan_sertifikat_operasi".to_owned());
            date_values.push(value);
        }
    }
    if let Some(value) = form.tanggal_dikeluarkan_sertifikat_operasi_plastik {
        if !value.is_empty() {
            date_names.push("tanggal_dikeluarkan_sertifikat_operasi_plastik".to_owned());
            date_values.push(value);
        }
    }
    if let Some(value) = form.tanggal_dikeluarkan_sertifikat_operasi_kecil {
        if !value.is_empty() {
            date_names.push("tanggal_dikeluarkan_sertifikat_operasi_kecil".to_owned());
            date_values.push(value);
        }
    }
    if let Some(value) = form.tanggal_dikeluarkan_sertifikat_operasi_besar {
        if !value.is_empty() {
            date_names.push("tanggal_dikeluarkan_sertifikat_operasi_besar".to_owned());
            date_values.push(value);
        }
    }
    if let Some(value) = form.tanggal_dikeluarkan_sertifikat_class_co_asst {
        if !value.is_empty() {
            date_names.push("tanggal_dikeluarkan_sertifikat_class_co_asst".to_owned());
            date_values.push(value);
        }
    }
    if let Some(value) = form.tanggal_dikeluarkan_sertifikat_class_paramedic {
        if !value.is_empty() {
            date_names.push("tanggal_dikeluarkan_sertifikat_class_paramedic".to_owned());
            date_values.push(value);
        }
    }
    if let Some(value) = form.tanggal_naik_paramedic {
        if !value.is_empty() {
            date_names.push("tanggal_naik_paramedic".to_owned());
            date_values.push(value);
        }
    }
    if let Some(value) = form.tanggal_naik_co_asst {
        if !value.is_empty() {
            date_names.push("tanggal_naik_co_asst".to_owned());
            date_values.push(value);
        }
    }
    if let Some(value) = form.tanggal_naik_dokter {
        if !value.is_empty() {
            date_names.push("tanggal_naik_dokter".to_owned());
            date_values.push(value);
        }
    }
    if let Some(value) = form.tanggal_naik_dokter_spesialis {
        if !value.is_empty() {
            date_names.push("tanggal_naik_dokter_spesialis".to_owned());
            date_values.push(value);
        }
    }
    if let Some(value) = form.tanggal_join_manager {
        if !value.is_empty() {
            date_names.push("tanggal_join_manager".to_owned());
            date_values.push(value);
        }
    }

    let input = ProfileInput {
        batch: form.batch,
        full_name: form.full_name,
        specialist_degrees: form.specialist_degrees,
        citizen_id: form.citizen_id,
        gender: form.jenis_kelamin,
        phone: form.no_hp_ic,
        birth: form.tanggal_lahir_ic,
        joined: form.tanggal_masuk,
        document_names,
        document_files,
        remove_documents,
        date_names,
        date_values: date_values.into_iter().map(Some).collect(),
        academy_names: Vec::new(),
        academy_files: Vec::new(),
        old_pin: form.old_pin,
        new_pin: form.new_pin,
        confirm_pin: form.confirm_pin,
    };
    let edits = LegacyAcademyEdits {
        ids: form.academy_doc_id,
        names: form.academy_doc_name,
        deletes: form.academy_doc_delete,
        files: form
            .academy_doc_file
            .0
            .into_iter()
            .filter_map(|(index, file)| index.parse().ok().map(|index| (index, file)))
            .collect(),
    };
    (input, edits)
}

#[laravel::input]
#[validate(authenticated)]
pub struct PhotoInput {
    #[validate(required, mimes("jpg", "jpeg", "png", "webp"), max_kilobytes(4096))]
    photo: UploadedFile,
}

pub async fn photo(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<FileResponse> {
    let path = user
        .profile_photo
        .filter(|p| {
            p.starts_with(&format!("profile-photos/{}/", user.id))
                && !p.contains("..")
                && !p.contains('\\')
                && p.ends_with(".jpg")
        })
        .or_abort(404)?;
    storage::response(&path)
}

pub async fn upload_photo(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<PhotoInput>,
) -> laravel::Result<Redirect> {
    use sha2::{Digest, Sha256};
    let bytes = form
        .photo
        .bytes()
        .await
        .map_err(|_| laravel::Error::msg("Unggahan gagal"))?;
    let image = tokio::task::spawn_blocking(move || {
        let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()
            .ok()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(8192);
        limits.max_image_height = Some(8192);
        limits.max_alloc = Some(128 * 1024 * 1024);
        reader.limits(limits);
        let photo = reader.decode().ok()?.thumbnail(512, 512).to_rgb8();
        let mut out = Vec::new();
        for quality in [90, 82, 74, 65, 55] {
            out.clear();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality)
                .encode_image(&photo)
                .ok()?;
            if out.len() <= 500_000 {
                return Some(out);
            }
        }
        None
    })
    .await
    .ok()
    .flatten();
    let Some(data) = image else {
        invalid!(photo => "Gambar tidak dapat dibaca. Pilih JPG, PNG, atau WebP hingga 4 MB.");
    };
    let hash: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
    let path = format!("profile-photos/{}/{}.jpg", user.id, hash);
    storage::disk("local")?.put(&path, data.as_slice()).await?;
    db::query!("UPDATE user_rh SET profile_photo={path} WHERE id={user.id}::bigint")
        .statement()
        .await?;
    Ok(Redirect::to("/dashboard/account-settings").with("status", "Foto profil disimpan."))
}

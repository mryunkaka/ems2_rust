use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Redirect, Valid};
use serde::Serialize;

use crate::models::UserRh;

const CONTROLS: [(&str, &str, &str); 6] = [
    (
        "all_external_apis",
        "All External APIs",
        "Sakelar utama koneksi API eksternal.",
    ),
    (
        "medical_center",
        "Medical Center",
        "Laporan jam duty dan sinkronisasi rekam medis.",
    ),
    (
        "ai_providers",
        "AI Providers",
        "Layanan Gemini, Groq, dan endpoint OpenAI-compatible.",
    ),
    ("ocr", "OCR", "OCR.Space dan pemindaian identitas."),
    (
        "google_sheets",
        "Google Sheets",
        "Sinkronisasi CSV transaksi melalui Google Sheets.",
    ),
    (
        "firebase",
        "Firebase Realtime",
        "Chat, presence, dan sinkronisasi realtime.",
    ),
];

#[derive(Serialize)]
struct Control {
    key: String,
    name: String,
    description: String,
    enabled: bool,
    effective: bool,
    updated_at: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateControl {
    #[validate(
        required,
        one_of(
            "all_external_apis",
            "medical_center",
            "ai_providers",
            "ocr",
            "google_sheets",
            "firebase"
        )
    )]
    key: String,
    #[validate(required, one_of("0", "1"))]
    enabled: String,
}

pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    if !user.is_programmer_roxwood() {
        laravel::abort!(403);
    }
    let rows = db::query!("SELECT control_key,is_enabled,to_char(updated_at AT TIME ZONE 'Asia/Jakarta','YYYY-MM-DD HH24:MI:SS') AS updated_at FROM system_api_controls")
        .select()
        .await?;
    let values = rows
        .into_iter()
        .map(|r| -> laravel::Result<(String, (i16, Option<String>))> {
            Ok((
                r.try_get("control_key")?,
                (r.try_get("is_enabled")?, r.try_get("updated_at")?),
            ))
        })
        .collect::<laravel::Result<std::collections::HashMap<_, _>>>()?;
    let master = values.get("all_external_apis").map_or(true, |value| value.0 == 1);
    let controls = CONTROLS
        .iter()
        .map(|(key, name, description)| {
            let value = values.get(*key);
            let enabled = value.map_or(true, |value| value.0 == 1);
            Control {
                key: (*key).into(),
                name: (*name).into(),
                description: (*description).into(),
                enabled,
                effective: enabled && (*key == "all_external_apis" || master),
                updated_at: value.and_then(|value| value.1.clone()),
            }
        })
        .collect::<Vec<_>>();
    Ok(inertia::render(
        "ApiControls",
        props! { controls, duty_ready => credential("duty").is_some(), records_ready => super::medical_center_monitor::configured(), unit => crate::http::unit_scope::hospital_name() },
    ))
}

pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<UpdateControl>,
) -> laravel::Result<Redirect> {
    save_control(&user, form).await
}

async fn save_control(user: &UserRh, form: UpdateControl) -> laravel::Result<Redirect> {
    if !user.is_programmer_roxwood() {
        laravel::abort!(403);
    }
    let enabled: i16 = if form.enabled == "1" { 1 } else { 0 };
    let actor = user.id as i32;
    db::query!(
        r#"INSERT INTO system_api_controls (control_key,is_enabled,updated_by,updated_at)
      VALUES ({form.key},{enabled},{actor},CURRENT_TIMESTAMP)
      ON CONFLICT (control_key) DO UPDATE SET is_enabled=EXCLUDED.is_enabled,
      updated_by=EXCLUDED.updated_by,updated_at=CURRENT_TIMESTAMP"#
    )
    .statement()
    .await?;
    Ok(Redirect::to("/dashboard/api-controls").with("status", "Kontrol API berhasil diperbarui."))
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyControl {
    #[validate(
        required,
        one_of(
            "all_external_apis",
            "medical_center",
            "ai_providers",
            "ocr",
            "google_sheets",
            "firebase"
        )
    )]
    control_key: String,
    #[validate(required, one_of("0", "1"))]
    is_enabled: String,
}

pub async fn legacy_update(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyControl>,
) -> laravel::Result<Redirect> {
    save_control(
        &user,
        UpdateControl {
            key: form.control_key,
            enabled: form.is_enabled,
        },
    )
    .await
}

#[laravel::input]
#[validate(authenticated)]
pub struct ConnectionInput {
    #[validate(required, one_of("duty", "records"))]
    service: String,
    #[validate(required, one_of("test", "replace"))]
    action: String,
    #[validate(max_length(512))]
    api_key: Option<String>,
}

fn credential_file(service: &str) -> std::path::PathBuf {
    if service == "duty" {
        if let Some(path) = std::env::var_os("EMS_SHARED_DUTY_FILE") {
            return path.into();
        }
    }
    std::path::PathBuf::from("storage/app/private").join(format!("medical-center-{service}.enc"))
}

fn encryption_secret(service: &str) -> Option<String> {
    if service == "duty" && std::env::var_os("EMS_SHARED_DUTY_FILE").is_some() {
        return std::env::var("EMS_SHARED_DUTY_SECRET").ok().filter(|v| v.len() >= 32);
    }
    super::ocr_api_status::secret().map(|key| format!("{service}:{key}"))
}

pub(crate) fn credential(service: &str) -> Option<String> {
    match std::fs::read_to_string(credential_file(service)) {
        Ok(data) => super::identity_ocr::decrypt_key(&data, &encryption_secret(service)?).ok(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let var = if service == "duty" {
                "EMS_DUTY_HOURS_API_KEY"
            } else {
                "EMS_MEDICAL_CENTER_TOKEN"
            };
            std::env::var(var).ok().filter(|v| !v.trim().is_empty())
        }
        Err(_) => None,
    }
}

fn store_credential(service: &str, key: &str) -> Result<(), ()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let data = super::identity_ocr::encrypt_key(key, &encryption_secret(service).ok_or(())?)?;
    let path = credential_file(service);
    let tmp = path.with_extension(format!("{}.tmp", getrandom::u64().map_err(|_| ())?));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)
        .map_err(|_| ())?;
    if file
        .write_all(data.as_bytes())
        .and_then(|_| file.sync_all())
        .and_then(|_| std::fs::rename(&tmp, path))
        .is_err()
    {
        let _ = std::fs::remove_file(tmp);
        return Err(());
    }
    Ok(())
}

pub async fn connection(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<ConnectionInput>,
) -> laravel::Result<Redirect> {
    use laravel::validation::invalid;
    if !user.is_programmer_roxwood() {
        laravel::abort!(403);
    }
    let enabled = db::query!("SELECT NOT EXISTS (SELECT 1 FROM system_api_controls WHERE control_key IN ('all_external_apis','medical_center') AND is_enabled=0) AS enabled").select_one().await?.unwrap().try_get::<bool>("enabled")?;
    if !enabled {
        invalid!(api_key => "Aktifkan sakelar utama dan Medical Center terlebih dahulu.");
    }
    let service = form.service.as_str();
    let replace = form.action == "replace";
    let key = if replace { form.api_key } else { credential(service) }.unwrap_or_default();
    let key = key.trim();
    if key.len() < 8 || !key.bytes().all(|b| b.is_ascii_graphic()) {
        invalid!(api_key => "Kunci belum tersedia atau formatnya tidak valid.");
    }
    let valid = if service == "duty" {
        crate::integrations::duty_hours::probe(key).await
    } else {
        super::medical_center_monitor::probe(key).await
    };
    if !valid {
        invalid!(api_key => "Koneksi gagal atau format respons tidak sesuai. Kunci lama tetap digunakan.");
    }
    if replace && store_credential(service, key).is_err() {
        invalid!(api_key => "Kunci tidak dapat disimpan. Periksa konfigurasi enkripsi dan izin berkas.");
    }
    let name = if service == "duty" { "Jam duty" } else { "Rekam medis" };
    let message = if replace {
        "koneksi berhasil dan kunci baru tersimpan."
    } else {
        "koneksi berhasil."
    };
    Ok(Redirect::to("/dashboard/api-controls").with("status", format!("{name} — {message}")))
}

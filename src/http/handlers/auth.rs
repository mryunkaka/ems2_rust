use std::sync::OnceLock;

use laravel::auth::Auth;
use laravel::cookie::Cookie;
use laravel::db;
use laravel::hash::{self, Password};
use laravel::http::Request;
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use laravel::view::Html;
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::http::handlers::{dashboard, pharmacy_summary};
use crate::http::login_attempt_limits;
use crate::http::login_devices;
use crate::models::UserRh;

#[laravel::input]
#[validate(anyone)]
pub struct Login {
    #[validate(required, max_length(100))]
    full_name: String,
    #[validate(required, regex(r"\A[0-9]{4}\z"))]
    pin: Password,
    #[serde(default)]
    confirm_device: bool,
}

#[laravel::input]
#[validate(anyone)]
pub struct Register {
    #[validate(required, min_length(2), max_length(100), unique(UserRh::full_name))]
    full_name: String,
    #[validate(required, regex(r"\A[0-9]{4}\z"))]
    pin: Password,
    #[validate(required, min_value(1), max_value(26))]
    batch: i32,
    #[validate(required, one_of("roxwood", "alta"))]
    unit_code: String,
    #[validate(required, max_length(30))]
    citizen_id: String,
    #[validate(required, max_length(20))]
    no_hp_ic: String,
    #[validate(required, one_of("Laki-laki", "Perempuan"))]
    jenis_kelamin: String,
    #[validate(image, max_kilobytes(4096))]
    file_ktp: Option<UploadedFile>,
    #[validate(image, max_kilobytes(4096))]
    file_skb: Option<UploadedFile>,
    #[validate(image, max_kilobytes(4096))]
    file_sim: Option<UploadedFile>,
    #[validate(image, max_kilobytes(4096))]
    file_kta: Option<UploadedFile>,
    #[validate(image, max_kilobytes(4096))]
    sertifikat_heli: Option<UploadedFile>,
    #[validate(image, max_kilobytes(4096))]
    sertifikat_operasi: Option<UploadedFile>,
    #[serde(default, alias = "academy_doc_name")]
    #[validate(max_items(10))]
    other_doc_names: Vec<Option<String>>,
    #[serde(default, alias = "academy_doc_file")]
    #[validate(max_items(10), image, max_kilobytes(4096))]
    other_doc_files: Vec<UploadedFile>,
}

#[laravel::auth::page(login)]
pub async fn login(session: Session) -> Page {
    let pending_legacy = session
        .get::<PendingLegacyLogin>("pending_legacy_login")
        .is_some_and(|pending| pending.expires_at > laravel::now().timestamp().as_second());
    inertia::render("Login", props! { pending_legacy })
}

pub async fn legacy_login(request: Request) -> Redirect {
    let unit = url::form_urlencoded::parse(request.uri().query().unwrap_or_default().as_bytes())
        .find(|(key, _)| key == "unit")
        .map(|(_, value)| crate::http::unit_scope::normalize_unit(&value));
    Redirect::to(if unit == Some("alta") {
        "/login?unit=alta"
    } else {
        "/login"
    })
}

pub async fn logout_confirmation() -> laravel::Result<laravel::http::Response> {
    let token = html_escape::encode_double_quoted_attribute(&laravel::session::csrf_token()?).into_owned();
    let html = format!(
        r#"<!doctype html><html lang="id"><head><meta charset="utf-8">
        <meta name="viewport" content="width=device-width, initial-scale=1"><title>Sign out</title></head>
        <body style="font-family:system-ui,sans-serif;margin:2rem"><main>
        <h1>Sign out</h1><p>Apakah Anda ingin mengakhiri sesi ini?</p>
        <form method="post" action="/auth/logout.php"><input type="hidden" name="_token" value="{token}">
        <button type="submit" style="padding:.7rem 1rem">Sign out</button>
        <a href="/dashboard" style="margin-left:1rem">Batal</a></form></main></body></html>"#
    );
    Ok(Html::raw(html).into_response().with_header("cache-control", "no-store"))
}

pub async fn authenticate(auth: Auth<UserRh>, login: ValidRequest<Login>) -> laravel::Result<Redirect> {
    authenticate_credentials(
        auth,
        login.request(),
        &login.full_name,
        &login.pin,
        login.confirm_device,
        None,
    )
    .await
}

#[laravel::input]
#[validate(anyone)]
struct LegacyLogin {
    full_name: Option<String>,
    pin: Option<Password>,
    force_login: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct PendingLegacyLogin {
    user_id: u64,
    credential_hash: String,
    expires_at: i64,
}

pub async fn legacy_login_process(
    auth: Auth<UserRh>,
    session: Session,
    mut request: Request,
) -> laravel::Result<Redirect> {
    request.load_input().await?;
    let login: LegacyLogin = request.parse()?;
    if let Some(force) = login.force_login {
        let pending = session.pull::<PendingLegacyLogin>("pending_legacy_login");
        if force != "1" {
            return Ok(Redirect::to("/login"));
        }
        let Some(pending) = pending.filter(|p| p.expires_at > laravel::now().timestamp().as_second()) else {
            return Ok(Redirect::to("/login").with("status", "Konfirmasi login telah berakhir. Silakan masuk kembali."));
        };
        let Some(user) = UserRh::find(pending.user_id).await? else {
            return Ok(Redirect::to("/login"));
        };
        if login_devices::hash(user.password.as_ref()) != pending.credential_hash {
            return Ok(Redirect::to("/login").with("status", "Akun berubah. Silakan masuk kembali."));
        }
        if user.is_active == 0 || user.is_verified == 0 {
            return Ok(Redirect::to("/login"));
        }
        return finish_login(auth, &request, user, true, None).await;
    }
    session.forget("pending_legacy_login");
    let Some(name) = login
        .full_name
        .filter(|name| !name.trim().is_empty() && name.chars().count() <= 100)
    else {
        return Ok(Redirect::to("/login").with("status", "Form login tidak valid."));
    };
    let Some(pin) = login
        .pin
        .filter(|pin| pin.as_str().len() == 4 && pin.as_str().bytes().all(|b| b.is_ascii_digit()))
    else {
        return Ok(Redirect::to("/login").with("status", "Form login tidak valid."));
    };
    authenticate_credentials(auth, &request, &name, &pin, false, Some(&session)).await
}

async fn authenticate_credentials(
    auth: Auth<UserRh>,
    request: &Request,
    full_name: &str,
    pin: &Password,
    confirmed: bool,
    legacy_session: Option<&Session>,
) -> laravel::Result<Redirect> {
    let normalized = normalize_login_name(full_name);
    let ip = request.ip();
    let keys = login_attempt_limits::keys(&ip.to_string(), &normalized);
    if login_attempt_limits::blocked(&keys).await? {
        if legacy_session.is_some() {
            return Ok(
                Redirect::to("/login").with("auth_error", "Terlalu banyak percobaan login. Coba lagi 15 menit lagi.")
            );
        }
        laravel::abort!(429, "Terlalu banyak percobaan login. Coba lagi 15 menit lagi.");
    }

    let rows = db::query!("SELECT full_name FROM user_rh ORDER BY id").select().await?;
    let mut user = None;
    for row in rows {
        let name: String = row.try_get("full_name")?;
        if normalize_login_name(&name) != normalized {
            continue;
        }
        if let Some(candidate) = auth.validate(&name, pin).await? {
            if user.is_some() {
                user = None;
                break;
            }
            user = Some(candidate);
        }
    }

    let Some(user) = user else {
        login_attempt_limits::failure(&keys).await?;
        if legacy_session.is_some() {
            return Ok(Redirect::to("/login").with("auth_error", "Nama atau PIN tidak cocok."));
        }
        invalid!(full_name => "Nama atau PIN tidak cocok.");
    };

    login_attempt_limits::clear(&keys).await?;

    if user.is_verified == 0 {
        if legacy_session.is_some() {
            return Ok(Redirect::to("/login").with("auth_error", "Pendaftaran belum diverifikasi administrator."));
        }
        invalid!(full_name => "Pendaftaran belum diverifikasi administrator.");
    }

    if user.is_active == 0 {
        if legacy_session.is_some() {
            return Ok(Redirect::to("/login").with("auth_error", "Akun ini sedang tidak aktif. Hubungi administrator."));
        }
        invalid!(full_name => "Akun ini sedang tidak aktif. Hubungi administrator.");
    }

    finish_login(auth, request, user, confirmed, legacy_session).await
}

async fn finish_login(
    auth: Auth<UserRh>,
    request: &Request,
    user: UserRh,
    confirmed: bool,
    legacy_session: Option<&Session>,
) -> laravel::Result<Redirect> {
    if crate::http::unit_scope::isolated()
        && (crate::http::unit_scope::normalize_unit(user.unit_code.as_deref().unwrap_or(""))
            != crate::http::unit_scope::hospital()
            || (user.id == 5 && crate::http::unit_scope::hospital() == "alta"))
    {
        laravel::abort!(403);
    }
    let id = user.id as i32;
    let previous = login_devices::parse(request.cookie(login_devices::COOKIE).as_deref())
        .filter(|(user_id, _)| *user_id == id)
        .map(|(_, hash)| hash)
        .unwrap_or_default();
    let mut random = [0u8; 32];
    if getrandom::fill(&mut random).is_err() {
        laravel::abort!(500);
    }
    let token = random.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let hash = login_devices::hash(&token);
    let multiple = id == 5
        && user.role == "Director"
        && user.is_programmer_roxwood()
        && user.unit_code.as_deref() == Some("roxwood")
        && crate::http::unit_scope::hospital() == "roxwood";
    // The empty slot keeps the single-device takeover atomic for ordinary accounts.
    let slot = if multiple { hash.clone() } else { String::new() };
    let device = db::query!(
        r#"WITH retired AS (
            DELETE FROM login_devices WHERE {multiple} AND user_id={id}
              AND (token_hash={previous} OR expires_at<=CURRENT_TIMESTAMP)
        )
        INSERT INTO login_devices (user_id,device_slot,token_hash,expires_at)
        VALUES ({id},{slot},{hash},CURRENT_TIMESTAMP + INTERVAL '365 days')
        ON CONFLICT (user_id,device_slot) DO UPDATE SET token_hash=excluded.token_hash,expires_at=excluded.expires_at,
          signed_in_at=CURRENT_TIMESTAMP
        WHERE login_devices.expires_at<=CURRENT_TIMESTAMP OR login_devices.token_hash={previous} OR {confirmed}
        RETURNING user_id"#
    )
    .select_one()
    .await?;
    if device.is_none() {
        if let Some(session) = legacy_session {
            session.put(
                "pending_legacy_login",
                PendingLegacyLogin {
                    user_id: user.id,
                    credential_hash: login_devices::hash(user.password.as_ref()),
                    expires_at: laravel::now().timestamp().as_second() + 300,
                },
            );
            return Ok(Redirect::to("/login?confirm=1"));
        }
        invalid!(confirm_device => "Akun sedang masuk di perangkat lain. Konfirmasi untuk mengakhiri sesi sebelumnya.");
    }
    auth.login(&user).await?;
    let cookie = Cookie::new(login_devices::COOKIE, format!("{id}:{token}"))
        .max_age(365.days())
        .http_only(true);
    if let Some(message) = crate::http::middleware::account_completion_message(user.id).await? {
        return Ok(Redirect::to("/dashboard/account-settings")
            .with("status", message)
            .with_cookie(cookie));
    }
    let trainee: bool = db::query!(
        "SELECT lower(trim(coalesce(position,''))) IN ('trainee','training') AS trainee FROM user_rh WHERE id={id}"
    )
    .select_one()
    .await?
    .or_abort(403)?
    .try_get("trainee")?;
    let destination = if trainee {
        Redirect::intended(dashboard::show, ())
    } else {
        Redirect::intended(pharmacy_summary::index, ())
    };
    Ok(destination.with_cookie(cookie))
}

fn normalize_login_name(name: &str) -> String {
    static PREFIX: OnceLock<Regex> = OnceLock::new();
    static SUFFIX: OnceLock<Regex> = OnceLock::new();
    let prefix = PREFIX.get_or_init(|| Regex::new(r"^(?:drg?\.?|prof\.?|ir\.?)\s+").unwrap());
    let suffix = SUFFIX.get_or_init(|| {
        Regex::new(r"(?:\s+|\s*,\s*)(?:sp\.?\s*[a-z0-9.]+(?:\s+specialist)?|a\.?\s*md\s*kep\.?|specialist|spesialis|s\.?\s*ked\.?|m\.kes\.?|ph\.d\.?)$").unwrap()
    });
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let mut name = prefix.replace(&name, "").into_owned();
    loop {
        let next = suffix
            .replace(&name, "")
            .trim_matches(|c: char| c.is_whitespace() || c == ',')
            .to_owned();
        if next == name {
            return name;
        }
        name = next;
    }
}

pub async fn register(Valid(form): Valid<Register>) -> laravel::Result<Redirect> {
    if crate::http::unit_scope::isolated() && form.unit_code != crate::http::unit_scope::hospital() {
        laravel::abort!(403);
    }
    if form.file_ktp.is_none() || form.file_skb.is_none() {
        invalid!(file_ktp => "KTP dan SKB wajib diunggah untuk pendaftaran.");
    }
    if matches!(
        normalize_login_name(&form.full_name).as_str(),
        "programmer roxwood" | "programmer alta"
    ) {
        invalid!(full_name => "Nama ini khusus untuk akun sistem.");
    }
    let name = crate::actions::medical_codes::display_name(&form.full_name, "trainee", None);
    let citizen = form.citizen_id.trim().to_uppercase();
    let existing = db::query!(
        "SELECT id FROM user_rh WHERE lower(full_name)=lower({name}) OR upper(trim(citizen_id))={citizen} LIMIT 1"
    )
    .select_one()
    .await?;
    if existing.is_some() {
        invalid!(citizen_id => "Nama atau Citizen ID sudah terdaftar.");
    }
    let mut stored_paths = Vec::new();
    let result: laravel::Result<()> = async {
        let ktp = store_optional(form.file_ktp, "user-documents/ktp", &mut stored_paths).await?;
        let skb = store_optional(form.file_skb, "user-documents/skb", &mut stored_paths).await?;
        let sim = store_optional(form.file_sim, "user-documents/sim", &mut stored_paths).await?;
        let kta = store_optional(form.file_kta, "user-documents/kta", &mut stored_paths).await?;
        let heli = store_optional(form.sertifikat_heli, "user-documents/heli", &mut stored_paths).await?;
        let operasi = store_optional(form.sertifikat_operasi, "user-documents/operasi", &mut stored_paths).await?;
        let mut documents = Vec::new();
        for (index, file) in form.other_doc_files.into_iter().enumerate() {
            let label = form.other_doc_names.get(index).and_then(Option::as_deref).map(str::trim).filter(|s| !s.is_empty()).unwrap_or("File Lainnya");
            let path = file.store("user-documents/other").await?;
            stored_paths.push(path.clone());
            let mut random = [0u8; 8];
            if getrandom::fill(&mut random).is_err() {
                laravel::abort!(500);
            }
            let id = random.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
            documents.push(serde_json::json!({ "id": id, "name": label, "path": path }));
        }
        let documents = if documents.is_empty() { None } else { Some(serde_json::to_string(&documents)?) };
        let password = hash::make(&form.pin).await?;
        db::transaction(async |tx| {
            db::query!(tx, "SELECT pg_advisory_xact_lock(hashtextextended('registration-name:' || lower({name}),0))")
                .statement().await?;
            db::query!(tx, "SELECT pg_advisory_xact_lock(hashtextextended('registration-citizen:' || {citizen},0))")
                .statement().await?;
            let duplicate = db::query!(tx, "SELECT id FROM user_rh WHERE lower(full_name)=lower({name}) OR upper(trim(citizen_id))={citizen} LIMIT 1")
                .select_one().await?;
            if duplicate.is_some() {
                invalid!(citizen_id => "Nama atau Citizen ID sudah terdaftar.");
            }
            let row = db::query!(tx, r#"INSERT INTO user_rh
                (full_name,pin,position,division,role,batch,unit_code,citizen_id,no_hp_ic,jenis_kelamin,
                 is_active,is_verified,file_ktp,file_skb,file_sim,file_kta,sertifikat_heli,sertifikat_operasi,dokumen_lainnya)
                VALUES ({name},{password},'trainee','Medis','Staff',{form.batch},{form.unit_code},{citizen},
                  {form.no_hp_ic},{form.jenis_kelamin},0,0,{ktp},{skb},{sim},{kta},{heli},{operasi},{documents})
                RETURNING id"#).select_one().await?.or_abort(500)?;
            let id: i32 = row.try_get("id")?;
            let code = crate::actions::medical_codes::generate(id, &name, form.batch);
            db::query!(tx, "UPDATE user_rh SET kode_nomor_induk_rs={code} WHERE id={id}")
                .statement().await?;
            Ok(())
        }).await
    }.await;
    if result.is_err() {
        let disk = laravel::storage::disk("local")?;
        for path in stored_paths {
            let _ = disk.delete(&path).await;
        }
    }
    result?;

    let login = if form.unit_code == "alta" {
        "/login?unit=alta"
    } else {
        "/login"
    };
    Ok(Redirect::to(login).with(
        "status",
        "Pendaftaran berhasil. Akun menunggu verifikasi dan aktivasi manager sebelum dapat masuk.",
    ))
}

pub async fn logout(
    auth: Auth<UserRh>,
    inertia: laravel::inertia::Inertia,
    request: Request,
) -> laravel::Result<laravel::http::Response> {
    use laravel::prelude::IntoResponse;

    if let Some((id, hash)) = login_devices::parse(request.cookie(login_devices::COOKIE).as_deref()) {
        if id == 5 && crate::http::unit_scope::hospital() == "alta" {
            db::query!("SELECT revoke_programmer_device({hash})")
                .statement()
                .await?;
        }
        db::query!("UPDATE login_devices SET expires_at=CURRENT_TIMESTAMP WHERE user_id={id} AND token_hash={hash}")
            .statement()
            .await?;
    }
    auth.logout().await?;
    inertia.clear_history();
    if request
        .header("accept")
        .is_some_and(|value| value.contains("application/json"))
    {
        return Ok(Json(serde_json::json!({"redirect": "/login"}))
            .without_cookie(login_devices::COOKIE)
            .into_response());
    }
    Ok(Redirect::to("/login")
        .without_cookie(login_devices::COOKIE)
        .into_response())
}

pub async fn session_status(auth: Auth<UserRh>) -> laravel::Result<Json<serde_json::Value>> {
    Ok(Json(serde_json::json!({ "valid": auth.user().await?.is_some() })))
}

async fn store_optional(
    file: Option<UploadedFile>,
    directory: &str,
    stored_paths: &mut Vec<String>,
) -> laravel::Result<Option<String>> {
    match file {
        Some(file) => {
            let path = file.store(directory).await?;
            stored_paths.push(path.clone());
            Ok(Some(path))
        }
        None => Ok(None),
    }
}

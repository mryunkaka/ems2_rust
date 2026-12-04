use laravel::auth::Auth;
use laravel::auth::Authenticated;
use laravel::cookie::{Cookie, SameSite};
use laravel::hash::{self, Password, PasswordHash};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::time::ToSpan;
use laravel::validation::ValidRequest;
use laravel::view::Html;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::time::Duration;

use crate::authorization::can_view_medical_center_monitor;
use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct LoginInput {
    #[validate(max_length(100))]
    full_name: Option<String>,
    pin: Option<Password>,
    #[validate(max_length(20))]
    #[serde(default = "default_unit")]
    login_unit: String,
    force_login: Option<String>,
}

#[laravel::query]
pub struct LoginQuery {
    unit: Option<String>,
    confirm: Option<String>,
}

fn default_unit() -> String {
    "roxwood".to_owned()
}

#[laravel::auth::page(login)]
pub async fn show_login(Query(query): Query<LoginQuery>, session: Session) -> Html {
    let confirm = query.confirm.as_deref() == Some("1");
    if !confirm {
        session.forget("pending_login_user_id");
        session.forget("pending_login_unit");
    }
    let document = std::fs::read_to_string("public/dioxus/index.html")
        .unwrap_or_else(|_| "EMS2 frontend belum dibangun. Jalankan skrip build frontend terlebih dahulu.".to_owned());
    Html::raw(document)
}

pub async fn dashboard(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    let unit = normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood"));
    let position = normalize_position(user.position.as_deref());
    let division = resolve_division(user.division.as_deref(), &position);
    let can_view_monitor = can_view_medical_center_monitor(Some(&user.full_name), Some(&division));
    let on_cuti = user_is_on_cuti(user.id).await?;
    Ok(inertia::render(
        "Dashboard",
        props! { user => serde_json::json!({
            "name": user.full_name,
            "role": user.role,
            "unit": unit,
            "division": division,
            "position": position,
            "canViewAllUnits": user.can_view_all_units.unwrap_or(false),
        }), canViewMedicalCenterMonitor => can_view_monitor,
            cutiInfo => if on_cuti { Some(serde_json::json!({
                "onCuti": true,
                "message": "Anda sedang dalam masa cuti. Sistem tetap dapat diakses."
            })) } else { None },
        },
    ))
}

pub async fn check_session(auth: Auth<User>, session: Session, request: Request) -> laravel::Result<Response> {
    let has_session = auth.check().await?;
    let cookie = request.cookie("remember_login").unwrap_or_default();
    if cookie.is_empty() {
        return Ok(Json(json!({"valid": has_session})).into_response());
    }

    let Some((user_id, token)) = cookie.split_once(':') else {
        return Ok(Json(json!({"valid": has_session})).into_response());
    };
    if user_id.is_empty() || token.is_empty() {
        return Ok(Json(json!({"valid": has_session})).into_response());
    }

    let token_is_valid = if let Ok(user_id) = user_id.parse::<i64>() {
        let hashes = laravel::db::query!(
            "SELECT token_hash FROM remember_tokens WHERE user_id = {user_id} AND expired_at > NOW()"
        )
        .select_as::<RememberTokenHash>()
        .await?;
        let mut matched = false;
        for stored in hashes {
            if hash::check(token, &stored.token_hash).await {
                matched = true;
                break;
            }
        }
        matched
    } else {
        false
    };

    if token_is_valid {
        return Ok(Json(json!({"valid": true})).into_response());
    }

    if has_session {
        auth.logout().await?;
    } else {
        session.invalidate()?;
    }
    Ok(Json(json!({"valid": false}))
        .into_response()
        .without_cookie("remember_login"))
}

#[derive(laravel::db::FromRow)]
struct RememberTokenHash {
    token_hash: PasswordHash,
}

pub(crate) async fn user_is_on_cuti(user_id: i64) -> laravel::Result<bool> {
    let available_columns: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'user_rh' AND COLUMN_NAME IN ('cuti_status', 'cuti_start_date', 'cuti_end_date')"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    if available_columns != 3 {
        return Ok(false);
    }

    let active: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM user_rh WHERE id = {user_id} AND cuti_status = 'active' AND cuti_start_date IS NOT NULL AND cuti_end_date IS NOT NULL AND DATE(cuti_start_date) <= CURRENT_DATE() AND DATE(cuti_end_date) >= CURRENT_DATE()"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    Ok(active > 0)
}

#[derive(Clone, laravel::db::FromRow, serde::Serialize)]
pub(crate) struct MedicalCenterRun {
    pub(crate) status: String,
    pub(crate) pages_fetched: u32,
    pub(crate) records_received: u32,
    pub(crate) records_stored: u32,
    pub(crate) records_skipped: u32,
    pub(crate) started_at: Option<String>,
    pub(crate) finished_at: Option<String>,
}

#[derive(Clone, laravel::db::FromRow, serde::Serialize)]
pub(crate) struct MedicalCenterCount {
    pub(crate) sync_state: String,
    pub(crate) total: u64,
}

pub async fn medical_center_monitor(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    if !can_view_medical_center_monitor(Some(&user.full_name), user.division.as_deref()) {
        laravel::abort!(403, "Akses monitoring ditolak.");
    }

    let latest = laravel::db::query!(
        "SELECT status, pages_fetched, records_received, records_stored, records_skipped, DATE_FORMAT(started_at, '%Y-%m-%d %H:%i:%s') AS started_at, DATE_FORMAT(finished_at, '%Y-%m-%d %H:%i:%s') AS finished_at FROM medical_record_api_sync_runs WHERE provider = 'medical_center' AND hospital_code = 'roxwood' ORDER BY id DESC LIMIT 1"
    )
    .select_one_as::<MedicalCenterRun>()
    .await;
    let counts = laravel::db::query!(
        "SELECT sync_state, COUNT(*) AS total FROM medical_record_integrations WHERE provider = 'medical_center' AND hospital_code = 'roxwood' GROUP BY sync_state"
    )
    .select_as::<MedicalCenterCount>()
    .await;

    let monitoring_available = latest.is_ok() && counts.is_ok();
    let latest = latest.ok().flatten();
    let counts = counts.unwrap_or_default();
    let state_counts: serde_json::Map<String, serde_json::Value> = counts
        .into_iter()
        .map(|count| (count.sync_state, serde_json::json!(count.total)))
        .collect();

    Ok(inertia::render(
        "Dashboard/MedicalCenterMonitor",
        props! {
            monitoringAvailable => monitoring_available,
            latest => latest,
            stateCounts => state_counts,
        },
    ))
}

pub async fn login(auth: Auth<User>, session: Session, input: ValidRequest<LoginInput>) -> laravel::Result<Redirect> {
    let (form, request) = input.into_parts();
    let login_url = format!("/auth/login.php?unit={}", normalize_unit(&form.login_unit));
    let forcing = form.force_login.as_deref() == Some("1");
    let user = if forcing {
        let pending_user_id: Option<i64> = session.get("pending_login_user_id");
        let pending_unit: Option<String> = session.get("pending_login_unit");
        session.forget("pending_login_user_id");
        session.forget("pending_login_unit");
        let Some(user_id) = pending_user_id else {
            return Ok(Redirect::to(login_url).with("error", "Sesi konfirmasi login sudah berakhir."));
        };
        let user: Option<User> = laravel::db::query!(
            "SELECT id, full_name, pin, role, division, unit_code, can_view_all_units, position, is_verified, is_active, NULL AS remember_token FROM user_rh WHERE id = {user_id} AND is_verified = 1 AND is_active = 1"
        )
        .select_one_as()
        .await?;
        let Some(user) = user else {
            return Ok(Redirect::to(format!(
                "/auth/login.php?unit={}",
                pending_unit.as_deref().unwrap_or("roxwood")
            ))
            .with("error", "Akun tidak lagi aktif."));
        };
        user
    } else {
        let Some(pin) = form.pin.as_ref().map(Password::as_str) else {
            return Ok(Redirect::to(login_url).with("error", "Nama atau PIN salah"));
        };
        let full_name = form.full_name.as_deref().unwrap_or_default().trim();
        if pin.len() != 4 || !pin.bytes().all(|byte| byte.is_ascii_digit()) {
            return Ok(Redirect::to(login_url).with("error", "Nama atau PIN salah"));
        }
        let name_key = normalize_login_name(full_name);
        if name_key.is_empty() {
            return Ok(Redirect::to(login_url).with("error", "Nama atau PIN salah"));
        }
        let ip = request.ip().to_string();
        let limit = Limit::per(5, Duration::from_secs(15 * 60));
        let ip_key = format!("ems2:login:ip:{ip}");
        let name_ip_key = format!("ems2:login:name-ip:{ip}:{}", sha256(&name_key));
        rate_limit::check(&ip_key, limit).await??;
        rate_limit::check(&name_ip_key, limit).await??;

        let pattern = format!("%{}%", name_key.replace('%', "\\%").replace('_', "\\_"));
        let candidates = laravel::db::query!(
            "SELECT id, full_name, pin, role, division, unit_code, can_view_all_units, position, is_verified, is_active, NULL AS remember_token FROM user_rh WHERE full_name = {full_name} OR LOWER(full_name) LIKE {pattern}"
        )
        .select_as::<User>()
        .await?;

        let mut matches = Vec::new();
        for candidate in candidates {
            if normalize_login_name(&candidate.full_name) == name_key && hash::check(pin, &candidate.pin).await {
                matches.push(candidate);
            }
        }
        if matches.len() != 1 {
            rate_limit::hit(&ip_key, limit).await?;
            rate_limit::hit(&name_ip_key, limit).await?;
            return Ok(Redirect::to(login_url).with("error", "Nama atau PIN salah"));
        }
        rate_limit::clear(&ip_key).await?;
        rate_limit::clear(&name_ip_key).await?;
        matches.remove(0)
    };

    let account_unit = normalize_unit(user.unit_code.as_deref().unwrap_or(&form.login_unit));
    let account_login_url = format!("/auth/login.php?unit={account_unit}");

    if !user.is_verified {
        return Ok(Redirect::to(account_login_url).with("error", "Akun belum diverifikasi"));
    }
    if !user.is_active {
        return Ok(
            Redirect::to(account_login_url).with("error", "Akun Anda belum aktif. Silakan hubungi administrator.")
        );
    }

    let user_id = user.id;
    let active_tokens: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM remember_tokens WHERE user_id = {user_id} AND expired_at > NOW()"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    if active_tokens > 0 && !forcing {
        session.put("pending_login_user_id", user.id);
        session.put("pending_login_unit", account_unit);
        return Ok(Redirect::to(format!("/auth/login.php?confirm=1&unit={account_unit}")));
    }

    laravel::db::query!("DELETE FROM remember_tokens WHERE user_id = {user_id}")
        .delete()
        .await?;
    auth.login(&user).await?;

    let mut token_bytes = [0_u8; 32];
    getrandom::fill(&mut token_bytes).map_err(|_| laravel::Error::msg("gagal membuat token login"))?;
    let token = hex_encode(&token_bytes);
    let token_hash = hash::make(&token).await?;
    laravel::db::query!(
        "INSERT INTO remember_tokens (user_id, token_hash, expired_at) VALUES ({user_id}, {token_hash}, DATE_ADD(NOW(), INTERVAL 365 DAY))"
    )
    .insert()
    .await?;

    let intended_url: Option<String> = session.get("auth_intended_url");
    let target = intended_url
        .as_deref()
        .and_then(safe_intended_event_url)
        .map(str::to_owned)
        .unwrap_or_else(|| {
            session.forget("auth_intended_url");
            if normalize_position(user.position.as_deref()) == "trainee" {
                "/dashboard/index.php".to_owned()
            } else {
                "/dashboard/rekap_farmasi.php".to_owned()
            }
        });
    session.forget("auth_intended_url");

    Ok(Redirect::to(target).with_cookie(
        Cookie::new("remember_login", format!("{user_id}:{token}"))
            .max_age(365.days())
            .path("/")
            .http_only(true)
            .same_site(SameSite::Lax)
            .secure(request.is_secure()),
    ))
}

pub(crate) fn normalize_unit(unit: &str) -> &'static str {
    match unit.trim().to_ascii_lowercase().as_str() {
        "alta" | "rs_alta" | "rumah_sakit_alta" | "hospital_alta" => "alta",
        _ => "roxwood",
    }
}

pub(crate) fn normalize_position(position: Option<&str>) -> String {
    let normalized = position.unwrap_or_default().trim().to_ascii_lowercase();
    let normalized = normalized.split_whitespace().collect::<Vec<_>>().join(" ");
    match normalized.as_str() {
        "trainee" | "training" => "trainee".to_owned(),
        "paramedic" => "paramedic".to_owned(),
        "dokter umum" | "dr umum" | "general practitioner" | "gp" => "general_practitioner".to_owned(),
        "dokter spesialis" | "dr spesialis" | "specialist" | "specialist doctor" => "specialist".to_owned(),
        "(co.ast)" | "(co. ast)" | "co.ast" | "co. ast" | "co asst" | "co. asst" | "co-ass" | "co_asst" | "coasst" => {
            "co_asst".to_owned()
        }
        _ => normalized.replace(' ', "_"),
    }
}

pub(crate) fn resolve_division(division: Option<&str>, position: &str) -> String {
    let raw = division.unwrap_or_default().trim();
    let normalized = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    let resolved = match normalized.as_str() {
        "medis" | "medical" | "devisi medis" | "divisi medis" | "division medis" => "Medis",
        "executive" | "devisi executive" | "divisi executive" | "division executive" => "Executive",
        "secretary" | "sekertaris" | "sekretaris" | "division secretary" => "Secretary",
        "human capital" | "devisi human capital" | "divisi human capital" | "division human capital" => "Human Capital",
        "human resource" | "devisi human resource" | "divisi human resource" | "division human resource" => {
            "Human Resource"
        }
        "general affair" | "devisi general affair" | "divisi general affair" | "division general affair" => {
            "General Affair"
        }
        "medical affair" | "devisi medical affair" | "divisi medical affair" | "division medical affair" => {
            "Medical Affair"
        }
        "forensic" | "forensik" | "devisi forensic" | "divisi forensic" | "division forensic" => "Forensic",
        "disciplinary committee" | "discipline committee" | "division disciplinary committee" => {
            "Disciplinary Committee"
        }
        _ if raw.is_empty() && position == "trainee" => "Medis",
        _ => return raw.to_owned(),
    };
    resolved.to_owned()
}

fn safe_intended_event_url(candidate: &str) -> Option<&str> {
    let (path, query) = candidate.split_once('?').unwrap_or((candidate, ""));
    if path != "/dashboard/events.php"
        || (!query.is_empty()
            && !query.strip_prefix("id=").is_some_and(|id| {
                !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit()) && !id.starts_with('0')
            }))
    {
        return None;
    }
    Some(candidate)
}

fn normalize_login_name(name: &str) -> String {
    let mut name = name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    for prefix in ["dr.", "dr ", "drg.", "drg ", "prof.", "prof ", "ir.", "ir "] {
        if let Some(rest) = name.strip_prefix(prefix) {
            name = rest.trim().to_owned();
            break;
        }
    }
    let suffixes = [
        " specialist",
        " spesialis",
        " sp.",
        " sp ",
        " a. md kep.",
        " a md kep.",
        " s. ked.",
        " s ked.",
        " m.kes.",
        " m kes.",
        " ph.d.",
        " phd",
    ];
    loop {
        let previous = name.clone();
        for suffix in suffixes {
            if let Some(index) = name.rfind(suffix) {
                name.truncate(index);
                name = name.trim_end_matches([',', ' ']).to_owned();
                break;
            }
        }
        if name == previous {
            break;
        }
    }
    name
}

pub async fn logout(auth: Auth<User>) -> laravel::Result<Redirect> {
    let user = auth.user().await?;
    let unit = user
        .as_ref()
        .map(|user| normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood")))
        .unwrap_or("roxwood");
    if let Some(user) = user {
        let user_id = user.id;
        laravel::db::query!("DELETE FROM remember_tokens WHERE user_id = {user_id}")
            .delete()
            .await?;
    }
    auth.logout().await?;
    Ok(Redirect::to(format!("/auth/login.php?unit={unit}"))
        .with("success", "Anda berhasil logout")
        .without_cookie("remember_login"))
}

fn hex_encode(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(output, "{byte:02x}");
    }
    output
}

fn sha256(value: &str) -> String {
    use std::fmt::Write;
    let digest = Sha256::digest(value.as_bytes());
    let mut output = String::with_capacity(64);
    for byte in digest {
        let _ = write!(output, "{byte:02x}");
    }
    output
}

#[cfg(test)]
mod tests {
    use super::{normalize_login_name, normalize_position, resolve_division};

    #[test]
    fn normalizes_common_medical_titles_and_suffixes() {
        assert_eq!(normalize_login_name("  dr. Michael Moore, Sp.OG "), "michael moore");
        assert_eq!(normalize_login_name("PROF. Jane Doe, Ph.D."), "jane doe");
        assert_eq!(normalize_login_name("Ir. Budi Santoso"), "budi santoso");
    }

    #[test]
    fn resolves_legacy_division_aliases_and_trainee_default() {
        assert_eq!(resolve_division(None, &normalize_position(Some("Training"))), "Medis");
        assert_eq!(resolve_division(Some(" division executive "), ""), "Executive");
    }
}

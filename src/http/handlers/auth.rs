use laravel::auth::Auth;
use laravel::auth::Authenticated;
use laravel::hash::{self, Password};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::ValidRequest;
use sha2::{Digest, Sha256};
use std::time::Duration;

use crate::authorization::can_view_medical_center_monitor;
use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct LoginInput {
    #[validate(required, max_length(100))]
    full_name: String,
    #[validate(required)]
    pin: Password,
    #[validate(max_length(20))]
    #[serde(default = "default_unit")]
    login_unit: String,
}

#[laravel::query]
pub struct LoginQuery {
    unit: Option<String>,
}

fn default_unit() -> String {
    "roxwood".to_owned()
}

#[laravel::auth::page(login)]
pub async fn show_login(Query(query): Query<LoginQuery>) -> Page {
    inertia::render(
        "Auth/Login",
        props! { unit => normalize_unit(query.unit.as_deref().unwrap_or("roxwood")) },
    )
}

pub async fn dashboard(Authenticated(user): Authenticated<User>) -> Page {
    let unit = normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood"));
    let can_view_monitor = can_view_medical_center_monitor(Some(&user.full_name), user.division.as_deref());
    inertia::render(
        "Dashboard",
        props! { user => serde_json::json!({
            "name": user.full_name,
            "role": user.role,
            "unit": unit,
        }), canViewMedicalCenterMonitor => can_view_monitor },
    )
}

#[derive(Clone, laravel::db::FromRow, serde::Serialize)]
struct MedicalCenterRun {
    status: String,
    pages_fetched: u32,
    records_received: u32,
    records_stored: u32,
    records_skipped: u32,
    started_at: Option<String>,
    finished_at: Option<String>,
}

#[derive(Clone, laravel::db::FromRow, serde::Serialize)]
struct MedicalCenterCount {
    sync_state: String,
    total: u64,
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

pub async fn login(auth: Auth<User>, input: ValidRequest<LoginInput>) -> laravel::Result<Redirect> {
    let (form, request) = input.into_parts();
    let login_url = format!("/auth/login.php?unit={}", normalize_unit(&form.login_unit));
    let pin = form.pin.as_str();
    if pin.len() != 4 || !pin.bytes().all(|byte| byte.is_ascii_digit()) {
        return Ok(Redirect::to(login_url).with("error", "Nama atau PIN salah"));
    }

    let name_key = normalize_login_name(&form.full_name);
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
    let submitted_name = form.full_name.trim();
    let candidates = laravel::db::query!(
        "SELECT id, full_name, pin, role, division, unit_code, can_view_all_units, position, is_verified, is_active, NULL AS remember_token FROM user_rh WHERE full_name = {submitted_name} OR LOWER(full_name) LIKE {pattern}"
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

    let user = matches.remove(0);
    let account_unit = normalize_unit(user.unit_code.as_deref().unwrap_or(&form.login_unit));
    let account_login_url = format!("/auth/login.php?unit={account_unit}");
    rate_limit::clear(&ip_key).await?;
    rate_limit::clear(&name_ip_key).await?;

    if !user.is_verified {
        return Ok(Redirect::to(account_login_url).with("error", "Akun belum diverifikasi"));
    }
    if !user.is_active {
        return Ok(
            Redirect::to(account_login_url).with("error", "Akun Anda belum aktif. Silakan hubungi administrator.")
        );
    }

    auth.login(&user).await?;

    Ok(Redirect::to("/dashboard/index.php"))
}

fn normalize_unit(unit: &str) -> &'static str {
    match unit.trim().to_ascii_lowercase().as_str() {
        "alta" | "rs_alta" | "rumah_sakit_alta" | "hospital_alta" => "alta",
        _ => "roxwood",
    }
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
    auth.logout().await?;
    Ok(Redirect::to("/auth/login.php"))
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
    use super::normalize_login_name;

    #[test]
    fn normalizes_common_medical_titles_and_suffixes() {
        assert_eq!(normalize_login_name("  dr. Michael Moore, Sp.OG "), "michael moore");
        assert_eq!(normalize_login_name("PROF. Jane Doe, Ph.D."), "jane doe");
        assert_eq!(normalize_login_name("Ir. Budi Santoso"), "budi santoso");
    }
}

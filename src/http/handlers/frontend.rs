use laravel::prelude::*;
use laravel::view::View;

use crate::authorization::can_view_medical_center_monitor;
use crate::models::User;
use laravel::rate_limit::{self, Limit};
use std::time::Duration;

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

pub async fn csrf_token() -> View {
    view("csrf_token", ())
}

pub async fn dashboard(Authenticated(_user): Authenticated<User>, session: Session) -> laravel::view::Html {
    shell(session.get("error"), session.get("success"), session.get("status"))
}

pub async fn registration(session: Session) -> laravel::view::Html {
    shell(session.get("error"), session.get("success"), None)
}

pub async fn medical_center_monitor(
    Authenticated(user): Authenticated<User>,
    session: Session,
) -> laravel::Result<laravel::view::Html> {
    if !can_view_medical_center_monitor(Some(&user.full_name), user.division.as_deref()) {
        laravel::abort!(403, "Akses monitoring ditolak.");
    }
    Ok(shell(
        session.get("error"),
        session.get("success"),
        session.get("status"),
    ))
}

pub async fn dashboard_data(Authenticated(user): Authenticated<User>) -> laravel::Result<Json<serde_json::Value>> {
    let unit = crate::http::handlers::auth::normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood"));
    let position = crate::http::handlers::auth::normalize_position(user.position.as_deref());
    let division = crate::http::handlers::auth::resolve_division(user.division.as_deref(), &position);
    let can_view_monitor = can_view_medical_center_monitor(Some(&user.full_name), Some(&division));
    let on_cuti = crate::http::handlers::auth::user_is_on_cuti(user.id).await?;

    Ok(Json(serde_json::json!({
        "user": {
            "name": user.full_name,
            "role": user.role,
            "unit": unit,
            "division": division,
            "position": position,
            "canViewAllUnits": user.can_view_all_units.unwrap_or(false),
        },
        "canViewMedicalCenterMonitor": can_view_monitor,
        "cutiInfo": if on_cuti { Some(serde_json::json!({
            "onCuti": true,
            "message": "Anda sedang dalam masa cuti. Sistem tetap dapat diakses."
        })) } else { None },
    })))
}

pub async fn medical_center_monitor_data(
    Authenticated(user): Authenticated<User>,
) -> laravel::Result<Json<serde_json::Value>> {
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

    Ok(Json(serde_json::json!({
        "monitoringAvailable": monitoring_available,
        "latest": latest,
        "stateCounts": state_counts,
    })))
}

pub async fn farmasi_deadline(Authenticated(user): Authenticated<User>) -> laravel::Result<Response> {
    let key = format!("ems2:farmasi:deadline:{}", user.id);
    let limit = Limit::per(30, Duration::from_secs(60));
    rate_limit::check(&key, limit).await??;
    rate_limit::hit(&key, limit).await?;

    let user_id = user.id;
    let remaining: Option<i64> = laravel::db::query!(
        "SELECT TIMESTAMPDIFF(SECOND, NOW(), auto_offline_at) AS remaining FROM user_farmasi_status WHERE user_id = {user_id} AND status = 'online' AND auto_offline_at IS NOT NULL LIMIT 1"
    )
    .scalar()
    .await?;

    if let Some(remaining) = remaining.filter(|seconds| *seconds > 0) {
        return Ok(Json(serde_json::json!({
            "active": true,
            "remaining": remaining,
        }))
        .with_header("cache-control", "no-store, no-cache, must-revalidate"));
    }

    Ok(
        Json(serde_json::json!({ "active": false }))
            .with_header("cache-control", "no-store, no-cache, must-revalidate"),
    )
}

pub(crate) fn shell(error: Option<String>, success: Option<String>, status: Option<String>) -> laravel::view::Html {
    let document = std::fs::read_to_string("public/dioxus/index.html")
        .unwrap_or_else(|_| "EMS2 frontend belum dibangun. Jalankan skrip build frontend terlebih dahulu.".to_owned());
    let mut metadata = String::new();
    for (id, value) in [
        ("ems2-error", error),
        ("ems2-success", success),
        ("ems2-status", status),
    ] {
        if let Some(value) = value {
            metadata.push_str(&format!("<meta id=\"{id}\" content=\"{}\">", escape_attribute(&value)));
        }
    }
    let document = document.replacen("</head>", &format!("{metadata}</head>"), 1);
    laravel::view::Html::raw(document)
}

fn escape_attribute(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\'', "&#39;")
}

#[cfg(test)]
mod tests {
    use super::escape_attribute;

    #[test]
    fn flash_messages_are_safe_for_html_attributes() {
        assert_eq!(
            escape_attribute("<b title=\"x\">A & B</b>"),
            "&lt;b title=&quot;x&quot;&gt;A &amp; B&lt;/b&gt;"
        );
    }
}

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

#[derive(laravel::db::FromRow)]
struct OnlinePharmacyMedic {
    user_id: i64,
    medic_name: String,
    medic_jabatan: Option<String>,
    total_transaksi: u64,
}

#[derive(laravel::db::FromRow)]
struct PharmacySettings {
    max_online_medics: i32,
    max_duty_minutes: i32,
    cooldown_minutes: i32,
    updated_at: Option<String>,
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

pub async fn farmasi_fairness(Authenticated(user): Authenticated<User>) -> laravel::Result<Response> {
    let user_id = user.id;
    let self_status: Option<String> =
        laravel::db::query!("SELECT status FROM user_farmasi_status WHERE user_id = {user_id} LIMIT 1")
            .scalar()
            .await?;
    let self_status = self_status.unwrap_or_else(|| "offline".to_owned());
    let online_users = laravel::db::query!(
        "SELECT fs.user_id, ur.full_name AS medic_name, ur.position AS medic_jabatan, COUNT(s.id) AS total_transaksi FROM user_farmasi_status fs INNER JOIN user_rh ur ON ur.id = fs.user_id LEFT JOIN sales s ON s.medic_user_id = fs.user_id AND DATE(s.created_at) = CURDATE() WHERE fs.status = 'online' GROUP BY fs.user_id, ur.full_name, ur.position"
    )
    .select_as::<OnlinePharmacyMedic>()
    .await?;

    let mut payload = serde_json::json!({
        "blocked": false,
        "selisih": 0,
        "threshold": 10,
        "user_status": self_status,
    });

    if online_users.len() >= 2
        && let Some(lowest) = online_users.iter().min_by_key(|row| (row.total_transaksi, row.user_id))
        && let Some(current) = online_users.iter().find(|row| row.user_id == user_id)
    {
        let diff = current.total_transaksi.saturating_sub(lowest.total_transaksi);
        payload["selisih"] = serde_json::json!(diff);
        if diff >= 10 && lowest.user_id != user_id {
            payload["blocked"] = serde_json::json!(true);
            payload["medic_name"] = serde_json::json!(lowest.medic_name);
            payload["medic_jabatan"] = serde_json::json!(lowest.medic_jabatan);
            payload["total_transaksi"] = serde_json::json!(lowest.total_transaksi);
        }
    }

    Ok(Json(payload).with_header("cache-control", "no-store, no-cache, must-revalidate"))
}

pub async fn farmasi_settings(Authenticated(user): Authenticated<User>) -> laravel::Result<Json<serde_json::Value>> {
    let settings = laravel::db::query!(
        "SELECT COALESCE(max_online_medics, 0) AS max_online_medics, COALESCE(max_duty_minutes, 0) AS max_duty_minutes, COALESCE(cooldown_minutes, 0) AS cooldown_minutes, DATE_FORMAT(updated_at, '%Y-%m-%d %H:%i:%s') AS updated_at FROM farmasi_online_settings LIMIT 1"
    )
    .select_one_as::<PharmacySettings>()
    .await?
    .unwrap_or(PharmacySettings {
        max_online_medics: 0,
        max_duty_minutes: 0,
        cooldown_minutes: 0,
        updated_at: None,
    });

    let duration = if settings.max_duty_minutes > 0 {
        format!(
            "{:02}:{:02}:00",
            settings.max_duty_minutes / 60,
            settings.max_duty_minutes % 60
        )
    } else {
        String::new()
    };
    let division = user.division.as_deref().unwrap_or_default();
    let can_edit = can_access_farmasi_settings(division);

    Ok(Json(serde_json::json!({
        "success": true,
        "settings": {
            "max_online_medics": settings.max_online_medics,
            "max_duty_minutes": settings.max_duty_minutes,
            "cooldown_minutes": settings.cooldown_minutes,
            "updated_at": settings.updated_at,
            "max_duty_duration": duration,
        },
        "can_edit": can_edit,
    })))
}

pub async fn farmasi_status(Authenticated(user): Authenticated<User>) -> Response {
    let response = if user.full_name.is_empty() {
        Json(serde_json::json!({ "status": "offline" })).into_response()
    } else {
        match async {
            crate::pharmacy::auto_offline_expired_session(user.id).await?;
            let user_id = user.id;
            let status: Option<String> =
                laravel::db::query!("SELECT status FROM user_farmasi_status WHERE user_id = {user_id} LIMIT 1")
                    .scalar()
                    .await?;
            Ok::<_, laravel::Error>(status.unwrap_or_else(|| "offline".to_owned()))
        }
        .await
        {
            Ok(status) => Json(serde_json::json!({ "status": status })).into_response(),
            Err(_) => {
                tracing::error!("Farmasi status read failed; details redacted.");
                Json(serde_json::json!({
                    "success": false,
                    "error": "Failed to load farmasi status",
                    "status": "offline",
                }))
                .with_status(503)
                .into_response()
            }
        }
    };

    response.with_header("cache-control", "no-store, no-cache, must-revalidate")
}

#[derive(laravel::db::FromRow)]
struct LatestCooldownSale {
    medic_user_id: i64,
    medic_name: String,
    created_at_epoch: Option<i64>,
}

pub async fn global_cooldown(Authenticated(user): Authenticated<User>) -> Response {
    let now = laravel::now();
    let response = match now.in_tz("Asia/Jakarta") {
        Ok(jakarta_now) => {
            let hour = jakarta_now.format("%H").parse::<u8>().unwrap_or_default();
            if is_pharmacy_peak_hour(hour) {
                Json(serde_json::json!({ "active": false, "reason": "peak_hours" })).into_response()
            } else {
                let user_id = user.id;
                match laravel::db::query!(
                    "SELECT medic_user_id, medic_name, UNIX_TIMESTAMP(created_at) AS created_at_epoch FROM sales WHERE DATE(created_at) = CURDATE() ORDER BY created_at DESC LIMIT 1"
                )
                .select_one_as::<LatestCooldownSale>()
                .await
                {
                    Ok(sale) => {
                        Json(global_cooldown_payload(hour, user_id, now.timestamp().as_second(), sale)).into_response()
                    }
                    Err(_) => {
                        tracing::error!("Farmasi cooldown query failed; details redacted.");
                        Json(serde_json::json!({
                            "success": false,
                            "error": "Failed to load cooldown status",
                            "active": false,
                        }))
                        .with_status(503)
                        .into_response()
                    }
                }
            }
        }
        Err(_) => {
            tracing::error!("Jakarta timezone conversion failed for farmasi cooldown.");
            Json(serde_json::json!({
                "success": false,
                "error": "Failed to load cooldown status",
                "active": false,
            }))
            .with_status(503)
            .into_response()
        }
    };

    response.with_header("cache-control", "no-store, no-cache, must-revalidate")
}

fn is_pharmacy_peak_hour(hour: u8) -> bool {
    (15..18).contains(&hour) || !(3..21).contains(&hour)
}

fn global_cooldown_payload(hour: u8, user_id: i64, now: i64, sale: Option<LatestCooldownSale>) -> serde_json::Value {
    if is_pharmacy_peak_hour(hour) {
        return serde_json::json!({ "active": false, "reason": "peak_hours" });
    }

    let Some(sale) = sale else {
        return serde_json::json!({ "active": false });
    };
    let Some(sale_epoch) = sale.created_at_epoch else {
        return serde_json::json!({ "active": false });
    };
    let remain = 60 - (now - sale_epoch);
    if remain <= 0 || sale.medic_user_id != user_id {
        return serde_json::json!({ "active": false });
    }

    serde_json::json!({
        "active": true,
        "remain": remain,
        "last_by": sale.medic_name,
        "server_now": now,
        "cooldown_until": sale_epoch + 60,
    })
}

fn can_access_farmasi_settings(division: &str) -> bool {
    let compact: String = division
        .trim()
        .to_ascii_lowercase()
        .chars()
        .filter(|character| !matches!(character, ' ' | '_' | '-'))
        .collect();
    matches!(
        compact.as_str(),
        "generalaffair" | "executive" | "comitedisiplin" | "disciplinarycommittee"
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
    use super::{LatestCooldownSale, escape_attribute, global_cooldown_payload, is_pharmacy_peak_hour};

    #[test]
    fn flash_messages_are_safe_for_html_attributes() {
        assert_eq!(
            escape_attribute("<b title=\"x\">A & B</b>"),
            "&lt;b title=&quot;x&quot;&gt;A &amp; B&lt;/b&gt;"
        );
    }

    #[test]
    fn pharmacy_peak_hours_cover_the_legacy_windows() {
        for hour in [0, 2, 15, 16, 17, 21, 23] {
            assert!(is_pharmacy_peak_hour(hour));
        }
        for hour in [3, 14, 18, 20] {
            assert!(!is_pharmacy_peak_hour(hour));
        }
    }

    #[test]
    fn global_cooldown_payload_preserves_owner_and_expiry_rules() {
        let active = global_cooldown_payload(
            10,
            42,
            1_800,
            Some(LatestCooldownSale {
                medic_user_id: 42,
                medic_name: "Synthetic Medic".to_owned(),
                created_at_epoch: Some(1_750),
            }),
        );
        assert_eq!(active["active"], true);
        assert_eq!(active["remain"], 10);
        assert_eq!(active["cooldown_until"], 1_810);
        assert_eq!(active["server_now"], 1_800);

        let other_medic = global_cooldown_payload(
            10,
            7,
            1_800,
            Some(LatestCooldownSale {
                medic_user_id: 42,
                medic_name: "Synthetic Medic".to_owned(),
                created_at_epoch: Some(1_750),
            }),
        );
        assert_eq!(other_medic, serde_json::json!({ "active": false }));

        let expired = global_cooldown_payload(
            10,
            42,
            1_811,
            Some(LatestCooldownSale {
                medic_user_id: 42,
                medic_name: "Synthetic Medic".to_owned(),
                created_at_epoch: Some(1_750),
            }),
        );
        assert_eq!(expired, serde_json::json!({ "active": false }));
    }
}

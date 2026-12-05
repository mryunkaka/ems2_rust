use laravel::auth::Auth;
use laravel::prelude::*;

use crate::authorization::{can_access_pharmacy_recap, can_view_medical_center_monitor};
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

#[derive(laravel::db::FromRow)]
struct PharmacyDutyLimitSettings {
    max_duty_minutes: Option<i32>,
    cooldown_minutes: Option<i32>,
}

#[derive(laravel::db::FromRow)]
struct OnlineMedicRecord {
    user_id: i64,
    medic_name: String,
    medic_jabatan: Option<String>,
    medic_role: String,
    medic_division: Option<String>,
    medic_batch: Option<i32>,
    total_transaksi: u64,
    total_pendapatan: i64,
    bonus_40: i64,
    total_transaksi_semua: u64,
    weekly_transaksi: u64,
    current_online_seconds: i64,
    join_duration_text: String,
}

#[derive(serde::Serialize)]
struct OnlineMedic {
    user_id: i64,
    medic_name: String,
    medic_jabatan: Option<String>,
    medic_role: String,
    medic_division: Option<String>,
    medic_batch: Option<i32>,
    total_transaksi: u64,
    total_pendapatan: i64,
    bonus_40: i64,
    total_transaksi_semua: u64,
    weekly_transaksi: u64,
    current_online_seconds: i64,
    current_online_text: String,
    join_duration_text: String,
    medic_role_label: String,
    medic_division_label: String,
    medic_position_label: String,
}

#[laravel::query]
pub struct OnlineMedicsQuery {
    unit: Option<String>,
}

#[laravel::query]
pub struct PharmacyExportQuery {
    export: Option<String>,
    show_all: Option<String>,
    range: Option<String>,
    from: Option<String>,
    to: Option<String>,
}

#[derive(laravel::db::FromRow)]
struct PharmacyExportSale {
    created_at: String,
    consumer_name: String,
    medic_name: String,
    medic_jabatan: String,
    package_name: String,
    price: i64,
}

#[derive(laravel::db::FromRow, serde::Serialize)]
struct PharmacySaleRow {
    id: i64,
    created_at: String,
    consumer_name: String,
    medic_name: String,
    medic_jabatan: String,
    package_name: String,
    price: i64,
    qty_bandage: i32,
    qty_ifaks: i32,
    qty_painkiller: i32,
}

#[laravel::query]
pub struct PharmacySalesQuery {
    range: Option<String>,
    from: Option<String>,
    to: Option<String>,
    show_all: Option<String>,
}

pub async fn csrf_token() -> laravel::Result<Response> {
    let token = laravel::session::csrf_token()?;
    Ok(token.into_response())
}

pub async fn export_pharmacy_recap(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<PharmacyExportQuery>,
) -> laravel::Result<Response> {
    let export = query.export.as_deref().unwrap_or_default();
    if !matches!(export, "medic" | "all") {
        return Ok("Export tidak valid".into_response());
    }
    let now = time::OffsetDateTime::now_utc();
    let range = match crate::pharmacy::export::date_range(
        query.range.as_deref(),
        query.from.as_deref(),
        query.to.as_deref(),
        now,
    ) {
        Ok(range) => range,
        Err(_) => return Ok("Rentang tanggal tidak valid".into_response().with_status(400)),
    };
    let range = database_aligned_range(query.range.as_deref(), range).await?;
    let start = range.start;
    let end = range.end;
    let show_all = query.show_all.as_deref() == Some("1");
    let rows = if export == "medic" && !show_all && !user.full_name.is_empty() {
        let medic_name = user.full_name;
        laravel::db::query!(
            "SELECT DATE_FORMAT(created_at, '%d-%m-%Y %H:%i') AS created_at, consumer_name, medic_name, medic_jabatan, package_name, price FROM sales WHERE created_at BETWEEN {start} AND {end} AND medic_name = {medic_name} ORDER BY created_at ASC"
        )
        .select_as::<PharmacyExportSale>()
        .await
    } else {
        laravel::db::query!(
            "SELECT DATE_FORMAT(created_at, '%d-%m-%Y %H:%i') AS created_at, consumer_name, medic_name, medic_jabatan, package_name, price FROM sales WHERE created_at BETWEEN {start} AND {end} ORDER BY created_at ASC"
        )
        .select_as::<PharmacyExportSale>()
        .await
    };
    let rows = match rows {
        Ok(rows) => rows,
        Err(_) => {
            tracing::error!("Pharmacy recap export failed; details redacted.");
            return Ok("Export gagal".into_response().with_status(503));
        }
    };

    let mut document = String::from(
        "<!doctype html><html><head><meta charset=\"utf-8\"></head><body><table border='1'><tr><th>Waktu</th><th>Citizen ID Konsumen / Data Lama</th><th>Nama Medis</th><th>Jabatan</th><th>Paket</th><th>Harga</th></tr>",
    );
    for row in rows {
        let consumer = export_consumer_display(&row.consumer_name);
        document.push_str("<tr><td>");
        document.push_str(&escape_export_html(&row.created_at));
        document.push_str("</td><td>");
        document.push_str(&escape_export_html(&consumer));
        document.push_str("</td><td>");
        document.push_str(&escape_export_html(&row.medic_name));
        document.push_str("</td><td>");
        document.push_str(&escape_export_html(&row.medic_jabatan));
        document.push_str("</td><td>");
        document.push_str(&escape_export_html(&row.package_name));
        document.push_str("</td><td>");
        document.push_str(&row.price.to_string());
        document.push_str("</td></tr>");
    }
    document.push_str("</table></body></html>");

    let jakarta = time::UtcOffset::from_hms(7, 0, 0).unwrap_or(time::UtcOffset::UTC);
    let timestamp = now.to_offset(jakarta);
    let filename = format!(
        "rekap_farmasi_{:04}{:02}{:02}_{:02}{:02}{:02}.xls",
        timestamp.year(),
        u8::from(timestamp.month()),
        timestamp.day(),
        timestamp.hour(),
        timestamp.minute(),
        timestamp.second()
    );
    Ok(document
        .into_response()
        .with_header("content-type", "application/vnd.ms-excel; charset=utf-8")
        .with_header("content-disposition", format!("attachment; filename=\"{filename}\""))
        .with_header("pragma", "no-cache")
        .with_header("expires", "0"))
}

fn export_consumer_display(value: &str) -> String {
    let raw = value.trim();
    let normalized: String = raw
        .chars()
        .flat_map(char::to_uppercase)
        .filter(|character| character.is_ascii_alphanumeric())
        .collect();
    let looks_like_identifier = !normalized.is_empty()
        && !normalized.bytes().all(|byte| byte.is_ascii_digit())
        && (6..=20).contains(&normalized.len());
    if looks_like_identifier {
        normalized
    } else {
        raw.to_owned()
    }
}

fn escape_export_html(value: &str) -> String {
    let formula_safe = match value.trim_start().chars().next() {
        Some('=' | '+' | '-' | '@') => format!("'{value}"),
        _ => value.to_owned(),
    };
    formula_safe
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub async fn dashboard(auth: Auth<User>, session: Session) -> laravel::Result<Response> {
    if auth.user().await?.is_none() {
        return Ok(Redirect::to("/login").into_response());
    }
    Ok(shell(session.get("error"), session.get("success"), session.get("status")).into_response())
}

pub async fn forensic_access_page(auth: Auth<User>, session: Session) -> laravel::Result<Response> {
    if auth.user().await?.is_none() {
        return Ok(Redirect::to("/login").into_response());
    }
    Ok(shell(session.get("error"), session.get("success"), session.get("status")).into_response())
}

pub async fn forensic_private_patients_page(auth: Auth<User>, session: Session) -> laravel::Result<Response> {
    if auth.user().await?.is_none() {
        return Ok(Redirect::to("/login").into_response());
    }
    Ok(shell(session.get("error"), session.get("success"), session.get("status")).into_response())
}

pub async fn forensic_visum_page(auth: Auth<User>, session: Session) -> laravel::Result<Response> {
    if auth.user().await?.is_none() {
        return Ok(Redirect::to("/login").into_response());
    }
    Ok(shell(session.get("error"), session.get("success"), session.get("status")).into_response())
}

pub async fn forensic_archive_page(auth: Auth<User>, session: Session) -> laravel::Result<Response> {
    if auth.user().await?.is_none() {
        return Ok(Redirect::to("/login").into_response());
    }
    Ok(shell(session.get("error"), session.get("success"), session.get("status")).into_response())
}

pub async fn inbox_page(auth: Auth<User>, session: Session) -> laravel::Result<Response> {
    if auth.user().await?.is_none() {
        return Ok(Redirect::to("/login").into_response());
    }
    Ok(shell(session.get("error"), session.get("success"), session.get("status")).into_response())
}

pub async fn user_availability_page(auth: Auth<User>, session: Session) -> laravel::Result<Response> {
    if auth.user().await?.is_none() {
        return Ok(Redirect::to("/login").into_response());
    }
    Ok(shell(session.get("error"), session.get("success"), session.get("status")).into_response())
}

pub async fn ai_usage_queue_monitor_page(auth: Auth<User>, session: Session) -> laravel::Result<Response> {
    let Some(user) = auth.user().await? else {
        return Ok(Redirect::to("/login").into_response());
    };
    if !crate::authorization::is_programmer_roxwood(Some(&user.full_name)) {
        return Ok(Response::new("Akses monitoring AI ditolak.").with_status(403));
    }
    Ok(shell(session.get("error"), session.get("success"), session.get("status")).into_response())
}

#[laravel::query]
pub struct AiQueueWaitQuery {
    job_id: Option<String>,
}

#[derive(laravel::db::FromRow)]
struct OwnedAiQueueJob {
    id: i64,
}

pub async fn ai_queue_wait_page(
    auth: Auth<User>,
    Query(query): Query<AiQueueWaitQuery>,
    session: Session,
) -> laravel::Result<Response> {
    let Some(user) = auth.user().await? else {
        return Ok(Redirect::to("/login").into_response());
    };
    let Some(job_id) = query
        .job_id
        .and_then(|value| value.parse::<i64>().ok())
        .filter(|id| *id > 0)
    else {
        return Ok(Response::new("Pekerjaan tidak ditemukan.").with_status(404));
    };
    let owner_id = user.id;
    let job = laravel::db::query!(
        "SELECT id FROM system_ai_request_queue WHERE id = {job_id} AND requester_id = {owner_id} LIMIT 1"
    )
    .select_one_as::<OwnedAiQueueJob>()
    .await?;
    if job.as_ref().is_none_or(|job| job.id != job_id) {
        return Ok(Response::new("Pekerjaan tidak ditemukan.").with_status(404));
    }

    let next_key = format!("ai_queue_return_{job_id}");
    let next_url: Option<String> = session.get(&next_key);
    session.forget(&next_key);
    let metadata = [
        ("ems2-ai-queue-job", job_id.to_string()),
        ("ems2-ai-queue-next", next_url.unwrap_or_default()),
    ];
    Ok(shell_with_metadata(None, None, None, &metadata)
        .into_response()
        .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
        .with_header("pragma", "no-cache"))
}

pub async fn registration(session: Session) -> laravel::view::Html {
    shell(session.get("error"), session.get("success"), None)
}

pub async fn migration_notice(session: Session) -> laravel::view::Html {
    shell(session.get("error"), session.get("success"), None)
}

pub async fn medical_center_monitor(auth: Auth<User>, session: Session) -> laravel::Result<Response> {
    let Some(user) = auth.user().await? else {
        return Ok(Redirect::to("/login").into_response());
    };
    if !can_view_medical_center_monitor(Some(&user.full_name), user.division.as_deref()) {
        laravel::abort!(403, "Akses monitoring ditolak.");
    }
    Ok(shell(session.get("error"), session.get("success"), session.get("status")).into_response())
}

pub async fn medical_service_preview_page(auth: Auth<User>, session: Session) -> laravel::Result<Response> {
    let Some(user) = auth.user().await? else {
        return Ok(Redirect::to("/login").into_response());
    };
    if crate::http::handlers::auth::user_is_on_cuti(user.id).await? {
        return Ok(Redirect::to("/dashboard/pengajuan_cuti_resign.php").into_response());
    }
    Ok(shell(session.get("error"), session.get("success"), session.get("status")).into_response())
}

pub async fn pharmacy_recap(auth: Auth<User>, session: Session) -> laravel::Result<Response> {
    let Some(user) = auth.user().await? else {
        return Ok(Redirect::to("/login").into_response());
    };
    if !can_access_pharmacy_recap(user.position.as_deref()) {
        laravel::abort!(403, "Posisi Trainee tidak dapat mengakses Rekap Farmasi.");
    }
    if crate::http::handlers::auth::user_is_on_cuti(user.id).await? {
        laravel::abort!(403, "Akses Rekap Farmasi ditutup selama masa cuti.");
    }
    let has_visit_timestamp: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'user_rh' AND COLUMN_NAME = 'last_farmasi_web_login_at'"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    if has_visit_timestamp > 0 {
        let user_id = user.id;
        laravel::db::query!("UPDATE user_rh SET last_farmasi_web_login_at = NOW() WHERE id = {user_id}")
            .update()
            .await?;
    }
    Ok(shell(session.get("error"), session.get("success"), session.get("status")).into_response())
}

pub async fn salary_recap_page(auth: Auth<User>, session: Session) -> laravel::Result<Response> {
    let Some(user) = auth.user().await? else {
        return Ok(Redirect::to("/login").into_response());
    };
    let unit = if user.can_view_all_units.unwrap_or(false) {
        session
            .get::<String>("ems_active_unit")
            .map(|unit| crate::http::handlers::auth::normalize_unit(&unit))
            .unwrap_or_else(|| {
                crate::http::handlers::auth::normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood"))
            })
    } else {
        crate::http::handlers::auth::normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood"))
    };
    if crate::http::handlers::auth::normalize_position(user.position.as_deref()) == "trainee"
        || (!user.can_view_all_units.unwrap_or(false)
            && !crate::http::handlers::salary::page_access_allowed(&user, unit))
    {
        return Ok(Redirect::to("/dashboard").into_response());
    }
    Ok(shell(session.get("error"), session.get("success"), session.get("status")).into_response())
}

pub async fn consumer_sales_page(auth: Auth<User>, session: Session) -> laravel::Result<Response> {
    let Some(user) = auth.user().await? else {
        return Ok(Redirect::to("/login").into_response());
    };
    if !can_access_pharmacy_recap(user.position.as_deref()) {
        laravel::abort!(403, "Posisi Trainee tidak dapat mengakses Data Konsumen.");
    }
    if crate::http::handlers::auth::user_is_on_cuti(user.id).await? {
        laravel::abort!(403, "Akses Data Konsumen ditutup selama masa cuti.");
    }
    Ok(shell(session.get("error"), session.get("success"), session.get("status")).into_response())
}

pub async fn dashboard_data(
    Authenticated(user): Authenticated<User>,
    session: Session,
) -> laravel::Result<Json<serde_json::Value>> {
    let unit = crate::http::handlers::auth::normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood"));
    let position = crate::http::handlers::auth::normalize_position(user.position.as_deref());
    let division = crate::http::handlers::auth::resolve_division(user.division.as_deref(), &position);
    let can_view_monitor = can_view_medical_center_monitor(Some(&user.full_name), Some(&division));
    let can_view_pharmacy_recap = can_access_pharmacy_recap(user.position.as_deref());
    let can_view_attendance_report = crate::http::handlers::auth::normalize_position(user.position.as_deref())
        != "trainee"
        && (if user.can_view_all_units.unwrap_or(false) {
            session
                .get::<String>("ems_active_unit")
                .map(|unit| crate::http::handlers::auth::normalize_unit(&unit))
                .unwrap_or_else(|| unit)
        } else {
            unit
        }) == "roxwood";
    let salary_unit = if user.can_view_all_units.unwrap_or(false) {
        session
            .get::<String>("ems_active_unit")
            .map(|unit| crate::http::handlers::auth::normalize_unit(&unit))
            .unwrap_or(unit)
    } else {
        unit
    };
    let can_view_salary = crate::http::handlers::auth::normalize_position(user.position.as_deref()) != "trainee"
        && (user.can_view_all_units.unwrap_or(false)
            || crate::http::handlers::salary::page_access_allowed(&user, salary_unit));
    let can_view_ai_queue_monitor = crate::authorization::is_programmer_roxwood(Some(&user.full_name));
    let can_view_private_patients = crate::http::handlers::forensic_private_patients::can_view_page(&user).await;
    let can_view_forensic_visum = crate::http::handlers::forensic_visum::can_view_page(&user).await;
    let can_view_forensic_archive = crate::http::handlers::forensic_archive::can_view_page(&user).await;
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
        "canViewPharmacyRecap": can_view_pharmacy_recap && !on_cuti,
        "canViewAttendanceReport": can_view_attendance_report,
        "canViewSalary": can_view_salary,
        "canViewAiQueueMonitor": can_view_ai_queue_monitor,
        "canManageForensicAccess": crate::http::handlers::forensic_access::can_manage_access(&user),
        "canViewPrivatePatients": can_view_private_patients,
        "canViewForensicVisum": can_view_forensic_visum,
        "canViewForensicArchive": can_view_forensic_archive,
        "cutiInfo": if on_cuti { Some(serde_json::json!({
            "onCuti": true,
            "message": "Anda sedang dalam masa cuti. Sistem tetap dapat diakses."
        })) } else { None },
    })))
}

async fn database_aligned_range(
    selected: Option<&str>,
    mut range: crate::pharmacy::export::DateRange,
) -> laravel::Result<crate::pharmacy::export::DateRange> {
    if selected == Some("today") {
        let today: Option<String> = laravel::db::query!("SELECT DATE_FORMAT(CURDATE(), '%Y-%m-%d')")
            .scalar()
            .await?;
        if let Some(today) = today {
            range.start = format!("{today} 00:00:00");
            range.end = format!("{today} 23:59:59");
        }
    }
    Ok(range)
}

pub async fn pharmacy_sales(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<PharmacySalesQuery>,
    session: Session,
) -> laravel::Result<Json<serde_json::Value>> {
    if !can_access_pharmacy_recap(user.position.as_deref())
        || crate::http::handlers::auth::user_is_on_cuti(user.id).await?
    {
        laravel::abort!(403, "Akses Rekap Farmasi ditolak.");
    }

    let range = crate::pharmacy::export::date_range(
        query.range.as_deref(),
        query.from.as_deref(),
        query.to.as_deref(),
        time::OffsetDateTime::now_utc(),
    )
    .map_err(|_| laravel::Error::msg("Rentang tanggal tidak valid"))?;
    let range = database_aligned_range(query.range.as_deref(), range).await?;
    let user_unit = crate::http::handlers::auth::normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood"));
    let unit = if user.can_view_all_units.unwrap_or(false) {
        session
            .get::<String>("ems_active_unit")
            .map(|value| crate::http::handlers::auth::normalize_unit(&value))
            .unwrap_or(user_unit)
    } else {
        user_unit
    };
    let has_unit_column: i64 = laravel::db::query!(
        "SELECT COUNT(*) AS total FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'sales' AND COLUMN_NAME = 'unit_code'"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    let start = range.start;
    let end = range.end;
    let medic_name = user.full_name;
    let show_all = query.show_all.as_deref() == Some("1");
    let rows = if has_unit_column > 0 && !show_all {
        laravel::db::query!(
            "SELECT id, DATE_FORMAT(created_at, '%Y-%m-%d %H:%i:%s') AS created_at, consumer_name, medic_name, medic_jabatan, package_name, price, qty_bandage, qty_ifaks, qty_painkiller FROM sales WHERE created_at BETWEEN {start} AND {end} AND unit_code = {unit} AND medic_name = {medic_name} ORDER BY created_at DESC"
        )
        .select_as::<PharmacySaleRow>()
        .await?
    } else if has_unit_column > 0 {
        laravel::db::query!(
            "SELECT id, DATE_FORMAT(created_at, '%Y-%m-%d %H:%i:%s') AS created_at, consumer_name, medic_name, medic_jabatan, package_name, price, qty_bandage, qty_ifaks, qty_painkiller FROM sales WHERE created_at BETWEEN {start} AND {end} AND unit_code = {unit} ORDER BY created_at DESC"
        )
        .select_as::<PharmacySaleRow>()
        .await?
    } else if !show_all {
        laravel::db::query!(
            "SELECT id, DATE_FORMAT(created_at, '%Y-%m-%d %H:%i:%s') AS created_at, consumer_name, medic_name, medic_jabatan, package_name, price, qty_bandage, qty_ifaks, qty_painkiller FROM sales WHERE created_at BETWEEN {start} AND {end} AND medic_name = {medic_name} ORDER BY created_at DESC"
        )
        .select_as::<PharmacySaleRow>()
        .await?
    } else {
        laravel::db::query!(
            "SELECT id, DATE_FORMAT(created_at, '%Y-%m-%d %H:%i:%s') AS created_at, consumer_name, medic_name, medic_jabatan, package_name, price, qty_bandage, qty_ifaks, qty_painkiller FROM sales WHERE created_at BETWEEN {start} AND {end} ORDER BY created_at DESC"
        )
        .select_as::<PharmacySaleRow>()
        .await?
    };

    Ok(Json(serde_json::json!({
        "range": query.range.unwrap_or_else(|| "week4".to_owned()),
        "from": start,
        "to": end,
        "showAll": show_all,
        "sales": rows,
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

pub async fn farmasi_deadline(auth: Auth<User>, request: Request) -> laravel::Result<Response> {
    let Some(user) = auth.user().await? else {
        return Ok(Redirect::to("/login").into_response());
    };
    let key = format!("ems2:request:get_farmasi_deadline:user:{}:ip:{}", user.id, request.ip());
    let limit = Limit::per(30, Duration::from_secs(60));
    match rate_limit::attempt(&key, limit).await {
        Ok(Ok(_)) => {}
        Ok(Err(blocked)) => {
            let retry_after: Duration = blocked.retry_after().into();
            let retry_after = retry_after.as_secs().max(1);
            return Ok(Json(serde_json::json!({
                "success": false,
                "message": "Pengecekan deadline terlalu sering.",
                "retry_after": retry_after,
            }))
            .into_response()
            .with_status(StatusCode::TOO_MANY_REQUESTS)
            .with_header("retry-after", retry_after.to_string())
            .with_header("cache-control", "no-store, no-cache, must-revalidate"));
        }
        Err(_) => {
            tracing::error!("Farmasi deadline rate-limit check failed; details redacted.");
            return Ok(Json(serde_json::json!({
                "success": false,
                "message": "Pengecekan deadline sementara tidak tersedia.",
            }))
            .into_response()
            .with_status(StatusCode::SERVICE_UNAVAILABLE)
            .with_header("cache-control", "no-store, no-cache, must-revalidate"));
        }
    }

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

pub async fn farmasi_duty_limits(Authenticated(user): Authenticated<User>) -> Response {
    let result = async {
        crate::pharmacy::auto_offline_expired_session(user.id).await?;
        let settings = laravel::db::query!(
            "SELECT max_duty_minutes, cooldown_minutes FROM farmasi_online_settings ORDER BY id ASC LIMIT 1"
        )
        .select_one_as::<PharmacyDutyLimitSettings>()
        .await?
        .unwrap_or(PharmacyDutyLimitSettings {
            max_duty_minutes: None,
            cooldown_minutes: None,
        });
        let max_duty_minutes = settings.max_duty_minutes.unwrap_or_default().max(0);
        let cooldown_minutes = settings.cooldown_minutes.unwrap_or_default().max(0);
        let user_id = user.id;
        let current_session_seconds: Option<i64> = laravel::db::query!(
            "SELECT TIMESTAMPDIFF(SECOND, session_start, NOW()) AS current_session_seconds FROM user_farmasi_sessions WHERE user_id = {user_id} AND session_end IS NULL LIMIT 1"
        )
        .scalar()
        .await?;
        let current_session_seconds = current_session_seconds.unwrap_or_default().max(0);
        let max_duty_seconds = i64::from(max_duty_minutes) * 60;
        let should_auto_offline = max_duty_minutes > 0 && current_session_seconds >= max_duty_seconds;
        let seconds_since_offline: Option<i64> = if cooldown_minutes > 0 {
            laravel::db::query!(
                "SELECT TIMESTAMPDIFF(SECOND, session_end, NOW()) AS seconds_since_offline FROM user_farmasi_sessions WHERE user_id = {user_id} AND session_end IS NOT NULL ORDER BY session_end DESC LIMIT 1"
            )
            .scalar()
            .await?
        } else {
            None
        };
        let cooldown_seconds = i64::from(cooldown_minutes) * 60;
        let cooldown_remaining_seconds = seconds_since_offline
            .filter(|seconds| *seconds < cooldown_seconds)
            .map(|seconds| cooldown_seconds - seconds)
            .unwrap_or_default();
        let cooldown_remaining_minutes = (cooldown_remaining_seconds + 59) / 60;

        Ok::<_, laravel::Error>(serde_json::json!({
            "success": true,
            "current_session_seconds": current_session_seconds,
            "current_session_minutes": current_session_seconds / 60,
            "max_duty_minutes": max_duty_minutes,
            "max_duty_seconds": max_duty_seconds,
            "should_auto_offline": should_auto_offline,
            "auto_offline_reason": if should_auto_offline { "max_duty_time" } else { "" },
            "cooldown_remaining_seconds": cooldown_remaining_seconds,
            "cooldown_remaining_minutes": cooldown_remaining_minutes,
        }))
    }
    .await;

    match result {
        Ok(payload) => Json(payload).with_header("cache-control", "no-store, no-cache, must-revalidate"),
        Err(_) => {
            tracing::error!("Farmasi duty limit check failed; details redacted.");
            Json(serde_json::json!({ "success": false, "message": "Error checking limits" }))
                .with_header("cache-control", "no-store, no-cache, must-revalidate")
        }
    }
}

pub async fn ping_farmasi_activity(auth: Auth<User>) -> laravel::Result<Response> {
    let Some(user) = auth.user().await? else {
        return Ok(StatusCode::NO_CONTENT.into_response());
    };
    let user_id = user.id;
    laravel::db::query!("UPDATE user_farmasi_status SET last_activity_at = NOW() WHERE user_id = {user_id}")
        .update()
        .await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

pub async fn confirm_farmasi_online(auth: Auth<User>) -> laravel::Result<Response> {
    let Some(user) = auth.user().await? else {
        return Ok(StatusCode::UNAUTHORIZED.into_response());
    };
    match crate::pharmacy::confirm_online(user.id).await {
        Ok(()) => Ok("OK".into_response()),
        Err(_) => {
            tracing::error!("Farmasi online confirmation failed; details redacted.");
            Ok(StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
    }
}

pub async fn set_farmasi_offline(auth: Auth<User>) -> laravel::Result<Response> {
    let Some(user) = auth.user().await? else {
        return Ok(StatusCode::UNAUTHORIZED.into_response());
    };
    match crate::pharmacy::set_offline(user.id).await {
        Ok(()) => Ok("OK".into_response()),
        Err(_) => {
            tracing::error!("Farmasi offline selection failed; details redacted.");
            Ok(StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
    }
}

pub async fn auto_offline_farmasi(auth: Auth<User>) -> Response {
    let Ok(Some(user)) = auth.user().await else {
        return Json(serde_json::json!({ "success": false, "message": "Unauthorized" })).into_response();
    };
    match crate::pharmacy::auto_offline(user.id, &user.full_name).await {
        Ok(()) => Json(serde_json::json!({
            "success": true,
            "message": "Auto offline berhasil",
            "status": "offline"
        }))
        .into_response(),
        Err(_) => {
            tracing::error!("Farmasi automatic offline action failed; details redacted.");
            Json(serde_json::json!({ "success": false, "message": "Gagal auto offline" })).into_response()
        }
    }
}

pub async fn farmasi_notification(auth: Auth<User>, request: Request) -> Response {
    let Ok(Some(user)) = auth.user().await else {
        return Json(serde_json::json!({ "has_notif": false, "status": "offline" }))
            .with_header("cache-control", "no-store")
            .into_response();
    };

    let key = format!("ems2:request:check_farmasi_notif:user:{}:ip:{}", user.id, request.ip());
    let limit = Limit::per(30, Duration::from_secs(60));
    match rate_limit::attempt(&key, limit).await {
        Ok(Ok(_)) => {}
        Ok(Err(blocked)) => {
            let retry_after: Duration = blocked.retry_after().into();
            let retry_after = retry_after.as_secs().max(1);
            return Json(serde_json::json!({
                "success": false,
                "message": "Pengecekan notifikasi terlalu sering.",
                "retry_after": retry_after,
            }))
            .with_status(StatusCode::TOO_MANY_REQUESTS)
            .with_header("retry-after", retry_after.to_string())
            .with_header("cache-control", "no-store")
            .into_response();
        }
        Err(_) => {
            tracing::error!("Farmasi notification rate-limit check failed; details redacted.");
            return Json(serde_json::json!({
                "success": false,
                "message": "Pengecekan notifikasi sementara tidak tersedia.",
            }))
            .with_status(StatusCode::SERVICE_UNAVAILABLE)
            .with_header("cache-control", "no-store")
            .into_response();
        }
    }

    let user_id = user.id;
    let result = async {
        let status: Option<String> = laravel::db::query!(
            "SELECT status FROM user_farmasi_status WHERE user_id = {user_id} LIMIT 1"
        )
        .scalar()
        .await?;
        if status.as_deref().unwrap_or("offline") == "offline" {
            return Ok::<_, laravel::Error>(serde_json::json!({
                "has_notif": false,
                "status": "offline"
            }));
        }
        let message: Option<String> = laravel::db::query!(
            "SELECT message FROM user_farmasi_notifications WHERE user_id = {user_id} AND type = 'check_online' AND is_read = 0 ORDER BY created_at DESC LIMIT 1"
        )
        .scalar()
        .await?;
        Ok(serde_json::json!({
            "has_notif": message.is_some(),
            "message": message,
            "status": "online"
        }))
    }
    .await;

    match result {
        Ok(payload) => Json(payload).with_header("cache-control", "no-store").into_response(),
        Err(_) => {
            tracing::error!("Farmasi notification check failed; details redacted.");
            Json(serde_json::json!({ "success": false, "message": "Gagal memeriksa notifikasi" }))
                .with_status(StatusCode::SERVICE_UNAVAILABLE)
                .with_header("cache-control", "no-store")
                .into_response()
        }
    }
}

pub async fn toggle_farmasi_status(
    Authenticated(user): Authenticated<User>,
    Json(body): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    let Some(status) = body.get("status").and_then(serde_json::Value::as_str) else {
        return Json(serde_json::json!({ "success": false, "message": "Status tidak valid" }));
    };
    if !matches!(status, "online" | "offline") {
        return Json(serde_json::json!({ "success": false, "message": "Status tidak valid" }));
    }

    match crate::pharmacy::toggle_status(user.id, status).await {
        Ok(Some(message)) => Json(serde_json::json!({ "success": false, "message": message })),
        Ok(None) => Json(serde_json::json!({ "success": true, "status": status })),
        Err(_) => {
            tracing::error!("Farmasi status update failed; details redacted.");
            Json(serde_json::json!({ "success": false, "message": "Gagal update status" }))
        }
    }
}

pub async fn force_offline_medic(
    Authenticated(user): Authenticated<User>,
    Json(body): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    let target_user_id = body
        .get("target_user_id")
        .and_then(|value| value.as_i64().or_else(|| value.as_str()?.parse().ok()))
        .unwrap_or_default();
    let reason = body
        .get("reason")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .trim();
    if target_user_id <= 0 || reason.len() < 5 {
        return Json(serde_json::json!({ "success": false, "message": "Data tidak valid" }));
    }

    match crate::pharmacy::force_offline(
        user.id,
        &user.full_name,
        &user.role,
        user.position.as_deref(),
        target_user_id,
        reason,
    )
    .await
    {
        Ok(()) => Json(serde_json::json!({ "success": true })),
        Err(_) => {
            tracing::error!("Farmasi force-offline failed; details redacted.");
            Json(serde_json::json!({
                "success": false,
                "message": "Gagal force offline (server error)"
            }))
        }
    }
}

pub async fn save_farmasi_settings(
    Authenticated(user): Authenticated<User>,
    Json(body): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    if !can_access_farmasi_settings(user.division.as_deref().unwrap_or_default()) {
        return Json(serde_json::json!({ "success": false, "message": "Akses ditolak" }));
    }

    let max_online_medics = legacy_nonnegative_integer(body.get("max_online_medics"));
    let cooldown_minutes = legacy_nonnegative_integer(body.get("cooldown_minutes"));
    let raw_duration = body
        .get("max_duty_duration")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .trim();
    let max_duty_minutes = if raw_duration.is_empty() || raw_duration == "0" {
        legacy_nonnegative_integer(body.get("max_duty_minutes"))
    } else if let Some(minutes) = crate::pharmacy::parse_duty_duration(raw_duration) {
        minutes
    } else {
        return Json(serde_json::json!({
            "success": false,
            "message": "Format maksimal waktu jaga harus HH:MM:SS atau H:MM:SS"
        }));
    };

    match crate::pharmacy::save_settings(
        user.id,
        &user.full_name,
        max_online_medics,
        max_duty_minutes,
        cooldown_minutes,
    )
    .await
    {
        Ok(()) => Json(serde_json::json!({
            "success": true,
            "message": "Settings berhasil disimpan",
            "settings": {
                "max_online_medics": max_online_medics,
                "max_duty_minutes": max_duty_minutes,
                "cooldown_minutes": cooldown_minutes,
            }
        })),
        Err(_) => {
            tracing::error!("Farmasi settings save failed; details redacted.");
            Json(serde_json::json!({ "success": false, "message": "Gagal menyimpan settings" }))
        }
    }
}

fn legacy_nonnegative_integer(value: Option<&serde_json::Value>) -> i32 {
    let parsed = value.and_then(|value| {
        value
            .as_i64()
            .or_else(|| value.as_u64().map(|number| number.min(i64::MAX as u64) as i64))
            .or_else(|| value.as_f64().map(|number| number as i64))
            .or_else(|| value.as_str().and_then(|number| number.trim().parse::<i64>().ok()))
    });
    parsed.unwrap_or_default().clamp(0, i64::from(i32::MAX)) as i32
}

pub async fn online_medics(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<OnlineMedicsQuery>,
    session: Session,
) -> Response {
    let response = async {
        crate::pharmacy::auto_offline_expired_sessions(None).await?;

        let user_unit = crate::http::handlers::auth::normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood"));
        let effective_unit = if user.can_view_all_units.unwrap_or(false) {
            query
                .unit
                .as_deref()
                .filter(|unit| !unit.is_empty())
                .map(crate::http::handlers::auth::normalize_unit)
                .or_else(|| {
                    session
                        .get::<String>("ems_active_unit")
                        .map(|unit| crate::http::handlers::auth::normalize_unit(&unit))
                })
                .unwrap_or(user_unit)
        } else {
            user_unit
        };
        session.put("ems_active_unit", effective_unit);

        let online = laravel::db::query!(
            "SELECT ufs.user_id, ur.full_name AS medic_name, ur.position AS medic_jabatan, ur.role AS medic_role, ur.division AS medic_division, ur.batch AS medic_batch, COUNT(s.id) AS total_transaksi, COALESCE(SUM(s.price), 0) AS total_pendapatan, FLOOR(COALESCE(SUM(s.price), 0) * 0.4) AS bonus_40, (SELECT COUNT(*) FROM sales WHERE medic_user_id = ufs.user_id AND unit_code = {effective_unit}) AS total_transaksi_semua, (SELECT COUNT(*) FROM sales WHERE medic_user_id = ufs.user_id AND unit_code = {effective_unit} AND created_at >= DATE_FORMAT(NOW(), '%Y-%m-%d 00:00:00') - INTERVAL WEEKDAY(NOW()) DAY AND created_at < DATE_FORMAT(NOW(), '%Y-%m-%d 23:59:59') + INTERVAL (6 - WEEKDAY(NOW())) DAY) AS weekly_transaksi, (SELECT COALESCE(TIMESTAMPDIFF(SECOND, session_start, NOW()), 0) FROM user_farmasi_sessions WHERE user_id = ufs.user_id AND session_end IS NULL ORDER BY session_start DESC LIMIT 1) AS current_online_seconds, CASE WHEN ur.tanggal_masuk IS NULL OR ur.tanggal_masuk > CURDATE() THEN '-' WHEN TIMESTAMPDIFF(MONTH, ur.tanggal_masuk, CURDATE()) >= 1 THEN CONCAT(TIMESTAMPDIFF(MONTH, ur.tanggal_masuk, CURDATE()), ' bulan ', DATEDIFF(CURDATE(), DATE_ADD(ur.tanggal_masuk, INTERVAL TIMESTAMPDIFF(MONTH, ur.tanggal_masuk, CURDATE()) MONTH)), ' hari') WHEN DATEDIFF(CURDATE(), ur.tanggal_masuk) >= 1 THEN CONCAT(DATEDIFF(CURDATE(), ur.tanggal_masuk), ' hari') ELSE CONCAT(HOUR(NOW()), ' jam') END AS join_duration_text FROM user_farmasi_status ufs JOIN user_rh ur ON ur.id = ufs.user_id LEFT JOIN sales s ON s.medic_user_id = ufs.user_id AND DATE(s.created_at) = CURDATE() AND s.unit_code = {effective_unit} WHERE ufs.status = 'online' AND COALESCE(ur.unit_code, 'roxwood') = {effective_unit} GROUP BY ufs.user_id, ur.full_name, ur.position, ur.role, ur.division, ur.batch, ur.tanggal_masuk ORDER BY total_transaksi ASC, total_pendapatan ASC"
        )
        .select_as::<OnlineMedicRecord>()
        .await?;

        let online = online
            .into_iter()
            .map(|medic| {
                let seconds = medic.current_online_seconds;
                let hours = seconds / 3600;
                let minutes = (seconds % 3600) / 60;
                let remainder = seconds % 60;
                OnlineMedic {
                    user_id: medic.user_id,
                    medic_name: medic.medic_name,
                    medic_role_label: pharmacy_role_label(&medic.medic_role),
                    medic_division_label: pharmacy_division_label(medic.medic_division.as_deref()),
                    medic_position_label: pharmacy_position_label(medic.medic_jabatan.as_deref()),
                    current_online_text: format!("{hours}j {minutes}m {remainder}d"),
                    medic_jabatan: medic.medic_jabatan,
                    medic_role: medic.medic_role,
                    medic_division: medic.medic_division,
                    medic_batch: medic.medic_batch,
                    total_transaksi: medic.total_transaksi,
                    total_pendapatan: medic.total_pendapatan,
                    bonus_40: medic.bonus_40,
                    total_transaksi_semua: medic.total_transaksi_semua,
                    weekly_transaksi: medic.weekly_transaksi,
                    current_online_seconds: medic.current_online_seconds,
                    join_duration_text: medic.join_duration_text,
                }
            })
            .collect::<Vec<_>>();
        Ok::<_, laravel::Error>(online)
    }
    .await;

    match response {
        Ok(online) => Json(online).into_response(),
        Err(_) => {
            tracing::error!("Online pharmacy medic query failed; details redacted.");
            Json(serde_json::json!({
                "success": false,
                "error": "Failed to load online medics",
                "items": [],
            }))
            .with_status(503)
            .into_response()
        }
    }
    .with_header("cache-control", "no-store, no-cache, must-revalidate")
}

fn pharmacy_role_label(role: &str) -> String {
    match role
        .trim()
        .to_ascii_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .as_str()
    {
        "staff" => "Staff".to_owned(),
        "interviewer & trainer" | "interviewer and trainer" | "interviewer trainer" | "i&t" | "i & t" | "it" => {
            "Interviewer & Trainer".to_owned()
        }
        "probation manager" | "probation_manager" => "Probation Manager".to_owned(),
        "staff manager" | "assistant manager" | "assisten manager" => "Assisten Manager".to_owned(),
        "lead manager" => "Lead Manager".to_owned(),
        "manager" | "head manager" => "Head Manager".to_owned(),
        "vice director" => "Vice Director".to_owned(),
        "director" => "Director".to_owned(),
        _ => role
            .split_whitespace()
            .map(|word| {
                let mut characters = word.chars();
                characters
                    .next()
                    .map(|first| first.to_uppercase().chain(characters).collect::<String>())
                    .unwrap_or_default()
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}

fn pharmacy_division_label(division: Option<&str>) -> String {
    let Some(division) = division else {
        return "-".to_owned();
    };
    let normalized = division
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    match normalized.as_str() {
        "medis" | "medical" | "devisi medis" | "divisi medis" | "division medis" => "Medis".to_owned(),
        "executive" | "devisi executive" | "divisi executive" | "division executive" => "Executive".to_owned(),
        "secretary" | "sekertaris" | "sekretaris" | "devisi sekertaris" | "divisi sekertaris"
        | "division secretary" => "Secretary".to_owned(),
        "human capital" | "devisi human capital" | "divisi human capital" | "division human capital" => {
            "Human Capital".to_owned()
        }
        "human resource" | "devisi human resource" | "divisi human resource" | "division human resource" => {
            "Human Resource".to_owned()
        }
        "disciplinary committee"
        | "discipline committee"
        | "disiplin committee"
        | "disiplin committe"
        | "deivisi disiplin committe"
        | "devisi disiplin committe"
        | "divisi disiplin committe"
        | "division disciplinary committee" => "Disciplinary Committee".to_owned(),
        "general affair" | "devisi general affair" | "divisi general affair" | "division general affair" => {
            "General Affair".to_owned()
        }
        "medical affair"
        | "devisi medical affair"
        | "divisi medical affair"
        | "division medical affair"
        | "specialist medical authority"
        | "devisi specialist medical authority"
        | "divisi specialist medical authority"
        | "division specialist medical authority" => "Medical Affair".to_owned(),
        "forensic" | "forensik" | "devisi forensic" | "divisi forensic" | "division forensic" => "Forensic".to_owned(),
        _ => division.trim().to_owned(),
    }
}

fn pharmacy_position_label(position: Option<&str>) -> String {
    match crate::http::handlers::auth::normalize_position(position).as_str() {
        "trainee" => "Trainee".to_owned(),
        "paramedic" => "Paramedic".to_owned(),
        "co_asst" => "Co. Asst".to_owned(),
        "general_practitioner" => "Dokter Umum".to_owned(),
        "specialist" => "Dokter Spesialis".to_owned(),
        "" => "-".to_owned(),
        _ => position.unwrap_or_default().to_owned(),
    }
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
    shell_with_metadata(error, success, status, &[])
}

fn shell_with_metadata(
    error: Option<String>,
    success: Option<String>,
    status: Option<String>,
    extra: &[(&str, String)],
) -> laravel::view::Html {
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
    for (id, value) in extra {
        metadata.push_str(&format!("<meta id=\"{id}\" content=\"{}\">", escape_attribute(value)));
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
    use super::{
        LatestCooldownSale, escape_attribute, escape_export_html, export_consumer_display, global_cooldown_payload,
        is_pharmacy_peak_hour,
    };

    #[test]
    fn flash_messages_are_safe_for_html_attributes() {
        assert_eq!(
            escape_attribute("<b title=\"x\">A & B</b>"),
            "&lt;b title=&quot;x&quot;&gt;A &amp; B&lt;/b&gt;"
        );
    }

    #[test]
    fn pharmacy_export_normalizes_legacy_identifiers_and_escapes_formula_or_html_content() {
        assert_eq!(export_consumer_display(" ab-123456-xy "), "AB123456XY");
        assert_eq!(export_consumer_display("1234567890"), "1234567890");
        assert_eq!(escape_export_html("<img src=x>"), "&lt;img src=x&gt;");
        assert_eq!(escape_export_html(" =1+1"), "&#39; =1+1");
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

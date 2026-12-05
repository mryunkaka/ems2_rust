use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use serde::Serialize;
use std::time::Duration;
use time::{OffsetDateTime, UtcOffset, format_description};

use crate::models::User;

#[laravel::query]
pub struct ActivityQuery {
    unit: Option<String>,
}

#[derive(Serialize)]
struct Activity {
    id: String,
    #[serde(rename = "type")]
    activity_type: String,
    medic_name: String,
    description: String,
    timestamp: i64,
    time_ago: String,
}

#[derive(laravel::db::FromRow)]
struct RawActivity {
    source: String,
    raw_id: String,
    activity_type: Option<String>,
    medic_name: Option<String>,
    description: Option<String>,
    timestamp: Option<i64>,
}

#[derive(laravel::db::FromRow)]
struct PromotionActivity {
    raw_id: String,
    medic_name: Option<String>,
    from_position: Option<String>,
    to_position: Option<String>,
    status: Option<String>,
    timestamp: Option<i64>,
}

#[derive(laravel::db::FromRow)]
struct NewAccountActivity {
    raw_id: String,
    medic_name: Option<String>,
    position: Option<String>,
    role: Option<String>,
    batch: Option<i64>,
    timestamp: Option<i64>,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<ActivityQuery>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let unit = effective_unit(&user, &session, query.unit.as_deref());
    let key = format!("ems2:request:get_activities:user:{}:ip:{}", user.id, request.ip());
    let limit = Limit::per(30, Duration::from_secs(60));
    match rate_limit::attempt(&key, limit).await {
        Ok(Ok(_)) => {}
        Ok(Err(blocked)) => {
            let retry_after: Duration = blocked.retry_after().into();
            let retry_after = retry_after.as_secs().max(1);
            return Ok(Json(serde_json::json!({
                "success": false,
                "message": "Aktivitas dipanggil terlalu sering. Coba lagi sebentar.",
                "retry_after": retry_after,
            }))
            .into_response()
            .with_status(429)
            .with_header("retry-after", retry_after.to_string())
            .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
            .with_header("pragma", "no-cache"));
        }
        Err(_) => {
            tracing::error!("Activity feed rate-limit check failed; details redacted.");
            return Ok(Json(serde_json::json!({
                "success": false,
                "message": "Aktivitas sementara tidak tersedia.",
            }))
            .into_response()
            .with_status(503)
            .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
            .with_header("pragma", "no-cache"));
        }
    }

    match collect_activities(unit).await {
        Ok(activities) => Ok(Json(activities)
            .into_response()
            .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
            .with_header("pragma", "no-cache")),
        Err(_) => Ok(Json(serde_json::json!({
            "message": "Failed to load activities",
            "items": []
        }))
        .into_response()
        .with_status(503)
        .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")),
    }
}

async fn collect_activities(unit: &str) -> laravel::Result<Vec<Activity>> {
    use laravel::db;

    let user_has_unit = table_exists("user_rh").await? && column_exists("user_rh", "unit_code").await?;
    let sales_has_unit = table_exists("ems_sales").await? && column_exists("ems_sales", "unit_code").await?;
    let mut activities = Vec::new();

    if table_exists("farmasi_activities").await? {
        let rows: Vec<RawActivity> = if user_has_unit {
            db::query!("SELECT 'farmasi' AS source, CAST(fa.id AS CHAR) AS raw_id, fa.activity_type AS activity_type, fa.medic_name AS medic_name, fa.description AS description, UNIX_TIMESTAMP(fa.created_at) AS timestamp FROM farmasi_activities fa LEFT JOIN user_rh ur ON ur.id = fa.medic_user_id WHERE COALESCE(ur.unit_code, 'roxwood') = {unit} ORDER BY fa.created_at DESC LIMIT 30")
                .select_as().await?
        } else {
            db::query!("SELECT 'farmasi' AS source, CAST(fa.id AS CHAR) AS raw_id, fa.activity_type AS activity_type, fa.medic_name AS medic_name, fa.description AS description, UNIX_TIMESTAMP(fa.created_at) AS timestamp FROM farmasi_activities fa ORDER BY fa.created_at DESC LIMIT 30")
                .select_as().await?
        };
        extend(&mut activities, rows);
    }

    if table_exists("cuti_requests").await? {
        let pending: Vec<RawActivity> = if user_has_unit {
            db::query!("SELECT 'cuti_request' AS source, CAST(cr.id AS CHAR) AS raw_id, 'leave_request' AS activity_type, u.full_name AS medic_name, CONCAT('Mengajukan cuti ', COALESCE(cr.request_code, CONCAT('#', cr.id)), ' (', DATE_FORMAT(cr.start_date, '%d %b'), ' - ', DATE_FORMAT(cr.end_date, '%d %b'), ')') AS description, UNIX_TIMESTAMP(cr.created_at) AS timestamp FROM cuti_requests cr INNER JOIN user_rh u ON u.id = cr.user_id WHERE cr.status = 'pending' AND COALESCE(u.unit_code, 'roxwood') = {unit} ORDER BY cr.created_at DESC LIMIT 15")
                .select_as().await?
        } else {
            db::query!("SELECT 'cuti_request' AS source, CAST(cr.id AS CHAR) AS raw_id, 'leave_request' AS activity_type, u.full_name AS medic_name, CONCAT('Mengajukan cuti ', COALESCE(cr.request_code, CONCAT('#', cr.id)), ' (', DATE_FORMAT(cr.start_date, '%d %b'), ' - ', DATE_FORMAT(cr.end_date, '%d %b'), ')') AS description, UNIX_TIMESTAMP(cr.created_at) AS timestamp FROM cuti_requests cr INNER JOIN user_rh u ON u.id = cr.user_id WHERE cr.status = 'pending' ORDER BY cr.created_at DESC LIMIT 15")
                .select_as().await?
        };
        extend(&mut activities, pending);

        let reviewed: Vec<RawActivity> = if user_has_unit {
            db::query!("SELECT 'cuti_review' AS source, CAST(cr.id AS CHAR) AS raw_id, CASE WHEN cr.status = 'approved' THEN 'leave_approved' ELSE 'leave_rejected' END AS activity_type, u.full_name AS medic_name, CONCAT('Pengajuan cuti ', CASE WHEN cr.status = 'approved' THEN 'disetujui ' ELSE 'ditolak ' END, COALESCE(cr.request_code, CONCAT('#', cr.id)), ' (', DATE_FORMAT(cr.start_date, '%d %b'), ' - ', DATE_FORMAT(cr.end_date, '%d %b'), ')') AS description, UNIX_TIMESTAMP(COALESCE(cr.approved_at, cr.updated_at, cr.created_at)) AS timestamp FROM cuti_requests cr INNER JOIN user_rh u ON u.id = cr.user_id WHERE cr.status IN ('approved', 'rejected') AND COALESCE(u.unit_code, 'roxwood') = {unit} ORDER BY COALESCE(cr.approved_at, cr.updated_at, cr.created_at) DESC LIMIT 15")
                .select_as().await?
        } else {
            db::query!("SELECT 'cuti_review' AS source, CAST(cr.id AS CHAR) AS raw_id, CASE WHEN cr.status = 'approved' THEN 'leave_approved' ELSE 'leave_rejected' END AS activity_type, u.full_name AS medic_name, CONCAT('Pengajuan cuti ', CASE WHEN cr.status = 'approved' THEN 'disetujui ' ELSE 'ditolak ' END, COALESCE(cr.request_code, CONCAT('#', cr.id)), ' (', DATE_FORMAT(cr.start_date, '%d %b'), ' - ', DATE_FORMAT(cr.end_date, '%d %b'), ')') AS description, UNIX_TIMESTAMP(COALESCE(cr.approved_at, cr.updated_at, cr.created_at)) AS timestamp FROM cuti_requests cr INNER JOIN user_rh u ON u.id = cr.user_id WHERE cr.status IN ('approved', 'rejected') ORDER BY COALESCE(cr.approved_at, cr.updated_at, cr.created_at) DESC LIMIT 15")
                .select_as().await?
        };
        extend(&mut activities, reviewed);
    }

    if table_exists("user_rh").await?
        && column_exists("user_rh", "cuti_status").await?
        && column_exists("user_rh", "cuti_approved_at").await?
    {
        let rows: Vec<RawActivity> = if user_has_unit {
            db::query!("SELECT 'user_on_leave' AS source, CAST(id AS CHAR) AS raw_id, 'on_leave' AS activity_type, full_name AS medic_name, CONCAT('Sedang cuti', CASE WHEN cuti_start_date IS NOT NULL AND cuti_end_date IS NOT NULL THEN CONCAT(' ', DATE_FORMAT(cuti_start_date, '%d %b'), ' - ', DATE_FORMAT(cuti_end_date, '%d %b')) ELSE '' END) AS description, UNIX_TIMESTAMP(cuti_approved_at) AS timestamp FROM user_rh WHERE cuti_status = 'active' AND cuti_approved_at IS NOT NULL AND COALESCE(unit_code, 'roxwood') = {unit} ORDER BY cuti_approved_at DESC LIMIT 15")
                .select_as().await?
        } else {
            db::query!("SELECT 'user_on_leave' AS source, CAST(id AS CHAR) AS raw_id, 'on_leave' AS activity_type, full_name AS medic_name, CONCAT('Sedang cuti', CASE WHEN cuti_start_date IS NOT NULL AND cuti_end_date IS NOT NULL THEN CONCAT(' ', DATE_FORMAT(cuti_start_date, '%d %b'), ' - ', DATE_FORMAT(cuti_end_date, '%d %b')) ELSE '' END) AS description, UNIX_TIMESTAMP(cuti_approved_at) AS timestamp FROM user_rh WHERE cuti_status = 'active' AND cuti_approved_at IS NOT NULL ORDER BY cuti_approved_at DESC LIMIT 15")
                .select_as().await?
        };
        extend(&mut activities, rows);
    }

    if table_exists("resign_requests").await? {
        let pending: Vec<RawActivity> = if user_has_unit {
            db::query!("SELECT 'resign_request' AS source, CAST(rr.id AS CHAR) AS raw_id, 'resign_request' AS activity_type, u.full_name AS medic_name, CONCAT('Mengajukan resign ', COALESCE(rr.request_code, CONCAT('#', rr.id))) AS description, UNIX_TIMESTAMP(rr.created_at) AS timestamp FROM resign_requests rr INNER JOIN user_rh u ON u.id = rr.user_id WHERE rr.status = 'pending' AND COALESCE(u.unit_code, 'roxwood') = {unit} ORDER BY rr.created_at DESC LIMIT 15")
                .select_as().await?
        } else {
            db::query!("SELECT 'resign_request' AS source, CAST(rr.id AS CHAR) AS raw_id, 'resign_request' AS activity_type, u.full_name AS medic_name, CONCAT('Mengajukan resign ', COALESCE(rr.request_code, CONCAT('#', rr.id))) AS description, UNIX_TIMESTAMP(rr.created_at) AS timestamp FROM resign_requests rr INNER JOIN user_rh u ON u.id = rr.user_id WHERE rr.status = 'pending' ORDER BY rr.created_at DESC LIMIT 15")
                .select_as().await?
        };
        extend(&mut activities, pending);

        let reviewed: Vec<RawActivity> = if user_has_unit {
            db::query!("SELECT 'resign_approved' AS source, CAST(rr.id AS CHAR) AS raw_id, 'resign' AS activity_type, u.full_name AS medic_name, CONCAT('Resign disetujui ', COALESCE(rr.request_code, CONCAT('#', rr.id))) AS description, UNIX_TIMESTAMP(rr.approved_at) AS timestamp FROM resign_requests rr INNER JOIN user_rh u ON u.id = rr.user_id WHERE rr.status = 'approved' AND rr.approved_at IS NOT NULL AND COALESCE(u.unit_code, 'roxwood') = {unit} ORDER BY rr.approved_at DESC LIMIT 15")
                .select_as().await?
        } else {
            db::query!("SELECT 'resign_approved' AS source, CAST(rr.id AS CHAR) AS raw_id, 'resign' AS activity_type, u.full_name AS medic_name, CONCAT('Resign disetujui ', COALESCE(rr.request_code, CONCAT('#', rr.id))) AS description, UNIX_TIMESTAMP(rr.approved_at) AS timestamp FROM resign_requests rr INNER JOIN user_rh u ON u.id = rr.user_id WHERE rr.status = 'approved' AND rr.approved_at IS NOT NULL ORDER BY rr.approved_at DESC LIMIT 15")
                .select_as().await?
        };
        extend(&mut activities, reviewed);
    }

    if table_exists("position_promotion_requests").await? {
        for (status, source, kind, verb, limit) in [
            (
                "pending",
                "promotion_request",
                "promotion_request",
                "Mengajukan kenaikan jabatan ",
                15,
            ),
            (
                "reviewed",
                "promotion_review",
                "promotion_review",
                "Pengajuan jabatan ",
                15,
            ),
        ] {
            let rows: Vec<PromotionActivity> = if status == "pending" {
                if user_has_unit {
                    db::query!("SELECT CAST(r.id AS CHAR) AS raw_id, u.full_name AS medic_name, r.from_position, r.to_position, r.status, UNIX_TIMESTAMP(r.submitted_at) AS timestamp FROM position_promotion_requests r INNER JOIN user_rh u ON u.id = r.user_id WHERE r.status = 'pending' AND COALESCE(u.unit_code, 'roxwood') = {unit} ORDER BY r.submitted_at DESC LIMIT 15")
                        .select_as().await?
                } else {
                    db::query!("SELECT CAST(r.id AS CHAR) AS raw_id, u.full_name AS medic_name, r.from_position, r.to_position, r.status, UNIX_TIMESTAMP(r.submitted_at) AS timestamp FROM position_promotion_requests r INNER JOIN user_rh u ON u.id = r.user_id WHERE r.status = 'pending' ORDER BY r.submitted_at DESC LIMIT 15")
                        .select_as().await?
                }
            } else if user_has_unit {
                db::query!("SELECT CAST(r.id AS CHAR) AS raw_id, u.full_name AS medic_name, r.from_position, r.to_position, r.status, UNIX_TIMESTAMP(r.reviewed_at) AS timestamp FROM position_promotion_requests r INNER JOIN user_rh u ON u.id = r.user_id WHERE r.status IN ('approved', 'rejected') AND r.reviewed_at IS NOT NULL AND COALESCE(u.unit_code, 'roxwood') = {unit} ORDER BY r.reviewed_at DESC LIMIT 15")
                    .select_as().await?
            } else {
                db::query!("SELECT CAST(r.id AS CHAR) AS raw_id, u.full_name AS medic_name, r.from_position, r.to_position, r.status, UNIX_TIMESTAMP(r.reviewed_at) AS timestamp FROM position_promotion_requests r INNER JOIN user_rh u ON u.id = r.user_id WHERE r.status IN ('approved', 'rejected') AND r.reviewed_at IS NOT NULL ORDER BY r.reviewed_at DESC LIMIT 15")
                    .select_as().await?
            };
            for row in rows {
                let from = position_label(row.from_position.as_deref().unwrap_or_default());
                let to = position_label(row.to_position.as_deref().unwrap_or_default());
                let description = if status == "pending" {
                    format!("{verb}{from} -> {to}")
                } else {
                    format!(
                        "{verb}{from} -> {to}{}",
                        if row.status.as_deref() == Some("approved") {
                            " disetujui"
                        } else {
                            " ditolak"
                        }
                    )
                };
                activities.push(activity(
                    source,
                    row.raw_id,
                    if status == "pending" {
                        kind
                    } else if row.status.as_deref() == Some("approved") {
                        "promotion_approved"
                    } else {
                        "promotion_rejected"
                    },
                    row.medic_name,
                    Some(description),
                    row.timestamp,
                ));
            }
            let _ = limit;
        }
    }

    if table_exists("medical_records").await? {
        let rows: Vec<RawActivity> = if user_has_unit {
            db::query!("SELECT 'medical_record' AS source, CAST(mr.id AS CHAR) AS raw_id, 'medical_record' AS activity_type, COALESCE(cb.full_name, 'Medis') AS medic_name, 'Input rekam medis' AS description, UNIX_TIMESTAMP(mr.created_at) AS timestamp FROM medical_records mr LEFT JOIN user_rh cb ON cb.id = mr.created_by WHERE COALESCE(cb.unit_code, 'roxwood') = {unit} ORDER BY mr.created_at DESC LIMIT 15")
                .select_as().await?
        } else {
            db::query!("SELECT 'medical_record' AS source, CAST(mr.id AS CHAR) AS raw_id, 'medical_record' AS activity_type, COALESCE(cb.full_name, 'Medis') AS medic_name, 'Input rekam medis' AS description, UNIX_TIMESTAMP(mr.created_at) AS timestamp FROM medical_records mr LEFT JOIN user_rh cb ON cb.id = mr.created_by ORDER BY mr.created_at DESC LIMIT 15")
                .select_as().await?
        };
        extend(&mut activities, rows);
    }

    if table_exists("ems_sales").await? {
        let rows: Vec<RawActivity> = if sales_has_unit {
            db::query!("SELECT 'ems_service' AS source, CAST(id AS CHAR) AS raw_id, 'medical_service' AS activity_type, medic_name, CONCAT('Input layanan ', service_type) AS description, UNIX_TIMESTAMP(created_at) AS timestamp FROM ems_sales WHERE unit_code = {unit} ORDER BY created_at DESC LIMIT 20")
                .select_as().await?
        } else {
            db::query!("SELECT 'ems_service' AS source, CAST(id AS CHAR) AS raw_id, 'medical_service' AS activity_type, medic_name, CONCAT('Input layanan ', service_type) AS description, UNIX_TIMESTAMP(created_at) AS timestamp FROM ems_sales ORDER BY created_at DESC LIMIT 20")
                .select_as().await?
        };
        extend(&mut activities, rows);
    }

    if table_exists("user_rh").await? {
        let rows: Vec<NewAccountActivity> = if user_has_unit {
            db::query!("SELECT CAST(id AS CHAR) AS raw_id, full_name AS medic_name, position, role, batch, UNIX_TIMESTAMP(created_at) AS timestamp FROM user_rh WHERE created_at IS NOT NULL AND COALESCE(unit_code, 'roxwood') = {unit} ORDER BY created_at DESC LIMIT 20")
                .select_as().await?
        } else {
            db::query!("SELECT CAST(id AS CHAR) AS raw_id, full_name AS medic_name, position, role, batch, UNIX_TIMESTAMP(created_at) AS timestamp FROM user_rh WHERE created_at IS NOT NULL ORDER BY created_at DESC LIMIT 20")
                .select_as().await?
        };
        for row in rows {
            let mut labels = Vec::new();
            if let Some(position) = row.position.as_deref().filter(|value| !value.is_empty()) {
                labels.push(position_label(position));
            }
            if let Some(role) = row.role.as_deref().filter(|value| !value.is_empty()) {
                labels.push(role_label(role));
            }
            if let Some(batch) = row.batch.filter(|batch| *batch != 0) {
                labels.push(format!("Batch {batch}"));
            }
            let description = if labels.is_empty() {
                "Akun baru dibuat".to_owned()
            } else {
                format!("Akun baru dibuat ({})", labels.join(", "))
            };
            activities.push(activity(
                "account_created",
                row.raw_id,
                "account_created",
                row.medic_name,
                Some(description),
                row.timestamp,
            ));
        }
    }

    let alta = unit == "alta";
    if !alta && table_exists("medical_applicants").await? {
        let rows: Vec<RawActivity> = db::query!("SELECT 'applicant_new' AS source, CAST(id AS CHAR) AS raw_id, 'applicant_new' AS activity_type, ic_name AS medic_name, 'Pendaftar baru mengisi form rekrutmen' AS description, UNIX_TIMESTAMP(created_at) AS timestamp FROM medical_applicants ORDER BY created_at DESC LIMIT 20")
            .select_as().await?;
        extend(&mut activities, rows);
    }
    if !alta && table_exists("applicant_final_decisions").await? && table_exists("medical_applicants").await? {
        let rows: Vec<RawActivity> = db::query!("SELECT 'applicant_final' AS source, CAST(afd.id AS CHAR) AS raw_id, CASE WHEN afd.final_result = 'lolos' THEN 'candidate_accepted' ELSE 'candidate_rejected' END AS activity_type, ma.ic_name AS medic_name, CONCAT('Keputusan akhir kandidat: ', CASE WHEN afd.final_result = 'lolos' THEN 'diterima' ELSE 'ditolak' END) AS description, UNIX_TIMESTAMP(afd.decided_at) AS timestamp FROM applicant_final_decisions afd INNER JOIN medical_applicants ma ON ma.id = afd.applicant_id WHERE afd.decided_at IS NOT NULL ORDER BY afd.decided_at DESC LIMIT 20")
            .select_as().await?;
        extend(&mut activities, rows);
    }

    activities.retain(|activity| activity.timestamp > 0);
    activities.sort_by(|a, b| b.timestamp.cmp(&a.timestamp).then_with(|| b.id.cmp(&a.id)));
    activities.truncate(30);
    for activity in &mut activities {
        activity.time_ago = time_ago(activity.timestamp);
    }
    Ok(activities)
}

fn extend(activities: &mut Vec<Activity>, rows: Vec<RawActivity>) {
    activities.extend(rows.into_iter().map(|row| {
        activity(
            &row.source,
            row.raw_id,
            row.activity_type.as_deref().unwrap_or("generic"),
            row.medic_name,
            row.description,
            row.timestamp,
        )
    }));
}

fn activity(
    source: &str,
    raw_id: String,
    kind: &str,
    name: Option<String>,
    description: Option<String>,
    timestamp: Option<i64>,
) -> Activity {
    Activity {
        id: format!("{source}-{raw_id}"),
        activity_type: kind.to_owned(),
        medic_name: name
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "System".to_owned()),
        description: description
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "Aktivitas terbaru".to_owned()),
        timestamp: timestamp.unwrap_or_default(),
        time_ago: String::new(),
    }
}

async fn table_exists(table: &str) -> laravel::Result<bool> {
    let count: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name = {table}")
        .scalar().await?.unwrap_or_default();
    Ok(count > 0)
}

async fn column_exists(table: &str, column: &str) -> laravel::Result<bool> {
    let count: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM information_schema.columns WHERE table_schema = DATABASE() AND table_name = {table} AND column_name = {column}")
        .scalar().await?.unwrap_or_default();
    Ok(count > 0)
}

fn effective_unit(user: &User, session: &Session, requested_unit: Option<&str>) -> &'static str {
    if user.can_view_all_units.unwrap_or(false) {
        if let Some(unit) =
            requested_unit.filter(|unit| matches!(unit.trim().to_ascii_lowercase().as_str(), "roxwood" | "alta"))
        {
            session.put("ems_active_unit", crate::http::handlers::auth::normalize_unit(unit));
        }
        session
            .get::<String>("ems_active_unit")
            .map(|unit| crate::http::handlers::auth::normalize_unit(&unit))
            .unwrap_or_else(|| {
                crate::http::handlers::auth::normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood"))
            })
    } else {
        crate::http::handlers::auth::normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood"))
    }
}

fn position_label(position: &str) -> String {
    match position.trim().to_ascii_lowercase().as_str() {
        "trainee" => "Trainee".to_owned(),
        "paramedic" => "Paramedic".to_owned(),
        "co_asst" | "(co.ast)" => "Co. Asst".to_owned(),
        "general_practitioner" | "dokter umum" => "Dokter Umum".to_owned(),
        "specialist" | "dokter spesialis" => "Dokter Spesialis".to_owned(),
        "" => "-".to_owned(),
        _ => position.to_owned(),
    }
}

fn role_label(role: &str) -> String {
    match role.trim().to_ascii_lowercase().as_str() {
        "staff" => "Staff".to_owned(),
        "interviewer & trainer" => "Interviewer & Trainer".to_owned(),
        "probation manager" => "Probation Manager".to_owned(),
        "assisten manager" => "Assisten Manager".to_owned(),
        "lead manager" => "Lead Manager".to_owned(),
        "head manager" => "Head Manager".to_owned(),
        "vice director" => "Vice Director".to_owned(),
        "director" => "Director".to_owned(),
        _ => role
            .split_whitespace()
            .map(|part| {
                let mut chars = part.chars();
                chars
                    .next()
                    .map(|first| first.to_uppercase().to_string() + chars.as_str())
                    .unwrap_or_default()
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}

fn time_ago(timestamp: i64) -> String {
    let diff = OffsetDateTime::now_utc().unix_timestamp() - timestamp;
    if diff < 60 {
        "Baru saja".to_owned()
    } else if diff < 3600 {
        format!("{} menit lalu", diff / 60)
    } else if diff < 86400 {
        format!("{} jam lalu", diff / 3600)
    } else {
        let time = OffsetDateTime::from_unix_timestamp(timestamp)
            .unwrap_or(OffsetDateTime::UNIX_EPOCH)
            .to_offset(UtcOffset::from_hms(7, 0, 0).expect("valid Jakarta offset"));
        let format =
            format_description::parse_borrowed::<2>("[day padding:zero] [month repr:short] [hour repr:24]:[minute]")
                .expect("valid activity time format");
        time.format(&format)
            .unwrap_or_else(|_| "Waktu tidak tersedia".to_owned())
    }
}

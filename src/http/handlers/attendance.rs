use chrono::Datelike;
use laravel::auth::Authenticated;
use laravel::db;
use laravel::http::Download;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{OrAbort, Query, Session};
use laravel::validation::invalid;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;

use crate::integrations::duty_hours;
use crate::models::UserRh;

#[laravel::query]
pub struct AttendanceFilters {
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
    #[validate(one_of("current_week", "last_week", "daily", "weekly", "monthly", "custom"))]
    range: Option<String>,
    #[validate(date)]
    start: Option<String>,
    #[validate(date)]
    end: Option<String>,
    #[validate(one_of("local", "source"))]
    view: Option<String>,
}

#[derive(Serialize)]
struct AttendanceRow {
    id: i32,
    name: String,
    citizen_id: Option<String>,
    position: Option<String>,
    sessions: i64,
    seconds: i64,
    formatted_time: Option<String>,
    last_duty: Option<String>,
    rank: Option<usize>,
    awards: Vec<RankAward>,
}

#[derive(Clone, Serialize)]
struct RankAward {
    month: String,
    rank: usize,
}

#[derive(Serialize)]
struct WorkSession {
    start: String,
    end: Option<String>,
    seconds: i64,
    active: bool,
    started_at_ms: i64,
}

#[derive(Serialize)]
struct WorkSummary {
    period_seconds: i64,
    all_seconds: i64,
    today_sessions: Vec<WorkSession>,
    needs_review: bool,
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<AttendanceFilters>,
) -> laravel::Result<Page> {
    let id = user.id as i32;
    let position: Option<String> = db::query!("SELECT position FROM user_rh WHERE id={id}")
        .select_one()
        .await?
        .or_abort(403)?
        .try_get("position")?;
    if super::promotion_requests::normalize_position(position.as_deref().unwrap_or_default()) == "trainee" {
        laravel::abort!(403);
    }
    render(&user, filters, false).await
}

pub async fn report(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Query(filters): Query<AttendanceFilters>,
) -> laravel::Result<Page> {
    authorize_report(&user, &session, filters.unit.as_deref()).await?;
    render(&user, filters, true).await
}

pub async fn export(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Query(filters): Query<AttendanceFilters>,
) -> laravel::Result<Download> {
    authorize_report(&user, &session, filters.unit.as_deref()).await?;
    export_report(&user, filters).await
}

#[laravel::query]
pub struct LegacyAttendanceExport {
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
    r#type: Option<String>,
    start: Option<String>,
    end: Option<String>,
}

pub async fn legacy_export(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Query(filters): Query<LegacyAttendanceExport>,
) -> laravel::Result<Download> {
    authorize_report(&user, &session, filters.unit.as_deref()).await?;
    let now = chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now())
        .with_timezone(&chrono::FixedOffset::east_opt(7 * 3600).unwrap());
    let filters = legacy_filters(filters, &now.date_naive().to_string())?;
    export_report(&user, filters).await
}

fn legacy_filters(input: LegacyAttendanceExport, today: &str) -> laravel::Result<AttendanceFilters> {
    let kind = input.r#type.as_deref().unwrap_or("monthly");
    let kind = match kind {
        "daily" | "weekly" | "monthly" | "custom" => kind,
        _ => "daily",
    };
    let start = input.start.as_deref().unwrap_or(today).trim();
    let end = input.end.as_deref().unwrap_or(today).trim();
    let valid_date = |value: &str| chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").is_ok();
    if (kind == "daily" && !valid_date(start))
        || (kind == "custom" && (!valid_date(start) || !valid_date(end) || start > end))
    {
        laravel::abort!(400);
    }
    Ok(AttendanceFilters {
        unit: input.unit,
        range: Some(kind.into()),
        start: matches!(kind, "daily" | "custom").then(|| start.to_owned()),
        end: (kind == "custom").then(|| end.to_owned()),
        view: None,
    })
}

async fn export_report(user: &UserRh, filters: AttendanceFilters) -> laravel::Result<Download> {
    let (start, end, range, _) = load(user, filters, true).await?;
    let report = duty_report(&range, &start, &end).await?;
    let now = chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now())
        .with_timezone(&chrono::FixedOffset::east_opt(7 * 3600).unwrap());
    let bytes = match attendance_workbook(&report, &now.format("%d/%m/%Y %H:%M").to_string()) {
        Ok(bytes) => bytes,
        Err(_) => laravel::abort!(500),
    };
    let kind = match range.as_str() {
        "daily" => "daily",
        "weekly" | "current_week" | "last_week" => "weekly",
        "custom" => "custom",
        _ => "monthly",
    };
    Ok(Download::new(
        format!(
            "laporan-absensi-{}-{kind}-{}.xlsx",
            crate::http::unit_scope::hospital(),
            now.format("%Y%m%d-%H%M%S")
        ),
        bytes,
    ))
}

fn attendance_workbook(report: &duty_hours::Report, exported: &str) -> Result<Vec<u8>, rust_xlsxwriter::XlsxError> {
    use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder};
    let rows = report_rows(&report);
    let mut workbook = rust_xlsxwriter::Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.set_name("Laporan Absensi")?;
    let title = rust_xlsxwriter::Format::new()
        .set_bold()
        .set_font_size(16)
        .set_align(FormatAlign::Center)
        .set_font_color(rust_xlsxwriter::Color::RGB(0x0F766E));
    let header = rust_xlsxwriter::Format::new()
        .set_bold()
        .set_align(FormatAlign::Center)
        .set_border(FormatBorder::Thin)
        .set_border_color(Color::RGB(0x99F6E4))
        .set_font_color(rust_xlsxwriter::Color::White)
        .set_background_color(rust_xlsxwriter::Color::RGB(0x0D9488));
    let subtitle = Format::new()
        .set_align(FormatAlign::Center)
        .set_font_color(Color::RGB(0x64748B));
    sheet.merge_range(
        0,
        0,
        0,
        6,
        &format!(
            "LAPORAN ABSENSI MEDIS {}",
            crate::http::unit_scope::hospital_name().to_uppercase()
        ),
        &title,
    )?;
    sheet.merge_range(
        1,
        0,
        1,
        6,
        &format!("Periode: {} — {}", report.date_range.from, report.date_range.to),
        &subtitle,
    )?;
    sheet.merge_range(
        2,
        0,
        2,
        6,
        &format!("Jumlah medis: {} | Diekspor: {exported}", rows.len()),
        &subtitle,
    )?;
    for (column, label) in [
        "Rank",
        "Nama Medis",
        "Citizen ID",
        "Jabatan",
        "Total Jam",
        "Total Sesi",
        "Duty Terakhir",
    ]
    .iter()
    .enumerate()
    {
        sheet.write_string_with_format(4, column as u16, *label, &header)?;
    }
    for (index, row) in rows.iter().enumerate() {
        let n = index as u32 + 5;
        let color = match row.rank {
            Some(1) => Some(0xFEF3C7),
            Some(2) => Some(0xE2E8F0),
            Some(3) => Some(0xFFEDD5),
            _ => None,
        };
        let format = match color {
            Some(rgb) => Format::new()
                .set_border(FormatBorder::Thin)
                .set_background_color(Color::RGB(rgb)),
            None => Format::new().set_border(FormatBorder::Thin),
        };
        sheet.write_number_with_format(n, 0, (index + 1) as f64, &format)?;
        sheet.write_string_with_format(n, 1, &row.name, &format)?;
        sheet.write_string_with_format(n, 2, row.citizen_id.as_deref().unwrap_or("-"), &format)?;
        sheet.write_string_with_format(n, 3, position_label(row.position.as_deref()), &format)?;
        sheet.write_string_with_format(n, 4, row.formatted_time.as_deref().unwrap_or("0 Jam 0 Menit"), &format)?;
        sheet.write_number_with_format(n, 5, row.sessions as f64, &format)?;
        sheet.write_string_with_format(n, 6, row.last_duty.as_deref().unwrap_or("-"), &format)?;
    }
    sheet.set_freeze_panes(5, 0)?;
    sheet.autofilter(4, 0, (rows.len() + 4) as u32, 6)?;
    for (column, width) in [8.0, 28.0, 16.0, 25.0, 20.0, 14.0, 22.0].into_iter().enumerate() {
        sheet.set_column_width(column as u16, width)?;
    }
    workbook.save_to_buffer()
}

#[cfg(test)]
mod workbook_tests {
    use super::{LegacyAttendanceExport, attendance_workbook, legacy_filters, position_label};
    use std::io::{Cursor, Read};

    #[test]
    fn attendance_position_labels_follow_source_aliases() {
        for (position, label) in [
            ("Training", "Trainee"),
            ("Co. Asst", "Co. Asst"),
            ("GP", "Dokter Umum"),
            ("Dr Umum", "Dokter Umum"),
            ("Specialist Doctor", "Dokter Spesialis"),
        ] {
            assert_eq!(position_label(Some(position)), label);
        }
    }

    #[test]
    fn legacy_export_maps_periods_and_dates() {
        let filters = |kind: &str, start: &str, end: &str| LegacyAttendanceExport {
            unit: None,
            r#type: Some(kind.into()),
            start: Some(start.into()),
            end: Some(end.into()),
        };
        let daily = legacy_filters(filters("daily", "2026-12-03", "ignored"), "2026-12-14").unwrap();
        assert_eq!(daily.range.as_deref(), Some("daily"));
        assert_eq!(daily.start.as_deref(), Some("2026-12-03"));
        assert!(daily.end.is_none());
        let custom = legacy_filters(filters("custom", "2026-12-01", "2026-12-07"), "2026-12-14").unwrap();
        assert_eq!(custom.end.as_deref(), Some("2026-12-07"));
        let weekly = legacy_filters(filters("weekly", "ignored", "ignored"), "2026-12-14").unwrap();
        assert_eq!(weekly.range.as_deref(), Some("weekly"));
        assert!(weekly.start.is_none());
    }

    #[test]
    fn attendance_export_contains_source_headers_summary_and_filters() {
        let report = serde_json::from_value(serde_json::json!({
            "period": "custom_range", "date_range": { "from": "2026-12-01", "to": "2026-12-31" },
            "rows": [{ "name": "QA Medic", "role": "paramedic", "total_seconds": 3600,
                "formatted_duty_time": "1 Jam 0 Menit", "total_sessions": 2, "last_duty_at": "2026-12-10" }]
        }))
        .unwrap();
        let bytes = attendance_workbook(&report, "14/12/2026 10:00").unwrap();
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut strings = String::new();
        zip.by_name("xl/sharedStrings.xml")
            .unwrap()
            .read_to_string(&mut strings)
            .unwrap();
        for expected in [
            "LAPORAN ABSENSI MEDIS ROXWOOD",
            "Jumlah medis: 1 | Diekspor: 14/12/2026 10:00",
            "Nama Medis",
            "Citizen ID",
            "Total Sesi",
            "QA Medic",
            "Paramedic",
        ] {
            assert!(strings.contains(expected), "missing {expected}");
        }
        let mut sheet = String::new();
        zip.by_name("xl/worksheets/sheet1.xml")
            .unwrap()
            .read_to_string(&mut sheet)
            .unwrap();
        assert!(sheet.contains("autoFilter ref=\"A5:G6\""));
        assert!(sheet.contains("ySplit=\"5\""));
    }
}

async fn render(user: &UserRh, filters: AttendanceFilters, report: bool) -> laravel::Result<Page> {
    let source = !report && filters.view.as_deref() != Some("local");
    let (start, end, range, local_rows) = load(user, filters, report).await?;
    let work_summary = if report {
        None
    } else {
        Some(if source {
            source_work_summary(user, &start, &end).await?
        } else {
            work_summary(user, &start, &end).await?
        })
    };
    let mut error = None;
    let mut rows = local_rows;
    if source {
        rows = source_work_rows(user, &start, &end).await?;
    }
    let mut display_start = start.clone();
    let mut display_end = end.clone();
    if report {
        match duty_report(&range, &start, &end).await {
            Ok(remote) => {
                if let Some(date) = date_only(&remote.date_range.from) {
                    display_start = date;
                }
                if let Some(date) = date_only(&remote.date_range.to) {
                    display_end = date;
                }
                rows = report_rows(&remote);
                add_rank_awards(&mut rows, &range, &display_start).await;
            }
            Err(_) => {
                rows.clear();
                error = Some(
                    "Data absensi belum dapat dimuat dari Medical Center. Periksa koneksi dan konfigurasi API."
                        .to_owned(),
                );
            }
        }
    }
    Ok(inertia::render(
        "Attendance",
        props! { rows, start => display_start, end => display_end, range, report, source, error, work_summary },
    ))
}

async fn source_work_rows(_user: &UserRh, start: &str, end: &str) -> laravel::Result<Vec<AttendanceRow>> {
    db::query!(
        r#"WITH sessions AS (
          SELECT COALESCE(local_user_id, -source_user_id) AS user_id, medic_name, medic_jabatan,
            session_start, duration_seconds FROM ems2_work_session_snapshots
          UNION ALL
          SELECT w.user_id, w.medic_name, w.medic_jabatan, w.session_start, w.duration_seconds::bigint
            FROM user_farmasi_sessions w WHERE NOT EXISTS (
              SELECT 1 FROM ems2_work_session_snapshots s
              WHERE s.local_user_id=w.user_id AND s.session_start=w.session_start
            )
        )
        SELECT user_id AS id, MAX(medic_name) AS full_name,
        MAX(medic_jabatan) AS position, COUNT(*)::bigint AS sessions,
        COALESCE(SUM(duration_seconds),0)::bigint AS seconds,
        TO_CHAR(MAX(session_start),'YYYY-MM-DD HH24:MI') AS last_duty
        FROM sessions
        WHERE session_start >= {start}::date
          AND session_start < {end}::date + INTERVAL '1 day'
        GROUP BY user_id
        ORDER BY seconds DESC, full_name, user_id"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| -> laravel::Result<AttendanceRow> {
        Ok(AttendanceRow {
            id: row.try_get("id")?,
            name: row.try_get("full_name")?,
            citizen_id: None,
            position: row.try_get("position")?,
            sessions: row.try_get("sessions")?,
            seconds: row.try_get("seconds")?,
            formatted_time: None,
            last_duty: row.try_get("last_duty")?,
            rank: None,
            awards: Vec::new(),
        })
    })
    .collect()
}

async fn source_work_summary(user: &UserRh, start: &str, end: &str) -> laravel::Result<WorkSummary> {
    let id = user.id as i32;
    let totals = db::query!(r#"SELECT
        COALESCE(SUM(duration_seconds) FILTER (WHERE session_start >= {start}::date AND session_start < {end}::date + INTERVAL '1 day'), 0)::bigint AS period_seconds,
        COALESCE(SUM(duration_seconds), 0)::bigint AS all_seconds
        FROM (
          SELECT session_start, duration_seconds FROM ems2_work_session_snapshots WHERE local_user_id={id}
          UNION ALL
          SELECT w.session_start, w.duration_seconds::bigint FROM user_farmasi_sessions w
          WHERE w.user_id={id} AND NOT EXISTS (
            SELECT 1 FROM ems2_work_session_snapshots s
            WHERE s.local_user_id=w.user_id AND s.session_start=w.session_start
          )
        ) sessions"#)
        .select_one().await?.or_abort(500)?;
    let today_sessions = db::query!(
        r#"SELECT TO_CHAR(session_start,'HH24:MI:SS') AS start,
        TO_CHAR(session_end,'HH24:MI:SS') AS end, session_end IS NULL AS active,
        (EXTRACT(EPOCH FROM (session_start AT TIME ZONE 'Asia/Jakarta')) * 1000)::bigint AS started_at_ms,
        CASE WHEN session_end IS NULL THEN
          GREATEST(EXTRACT(EPOCH FROM ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - session_start))::bigint, 0)
        ELSE COALESCE(duration_seconds, 0)::bigint END AS seconds
        FROM (
          SELECT session_start, session_end, duration_seconds FROM ems2_work_session_snapshots WHERE local_user_id={id}
          UNION ALL
          SELECT w.session_start, w.session_end, w.duration_seconds::bigint FROM user_farmasi_sessions w
          WHERE w.user_id={id} AND NOT EXISTS (
            SELECT 1 FROM ems2_work_session_snapshots s
            WHERE s.local_user_id=w.user_id AND s.session_start=w.session_start
          )
        ) sessions
        WHERE session_start::date=(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date
        ORDER BY session_start"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| -> laravel::Result<WorkSession> {
        Ok(WorkSession {
            start: row.try_get("start")?,
            end: row.try_get("end")?,
            seconds: row.try_get("seconds")?,
            active: row.try_get("active")?,
            started_at_ms: row.try_get("started_at_ms")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let needs_review = db::query!(r#"WITH entries AS (
        SELECT session_start,session_end,duration_seconds FROM ems2_work_session_snapshots WHERE local_user_id={id}
        UNION ALL
        SELECT w.session_start,w.session_end,w.duration_seconds::bigint FROM user_farmasi_sessions w
        WHERE w.user_id={id} AND NOT EXISTS (
          SELECT 1 FROM ems2_work_session_snapshots s
          WHERE s.local_user_id=w.user_id AND s.session_start=w.session_start
        )
      ), ordered AS (
        SELECT *, MAX(session_end) OVER (ORDER BY session_start
          ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING) AS previous_end FROM entries
      )
      SELECT EXISTS (SELECT 1 FROM ordered WHERE duration_seconds>86400 OR session_start<previous_end
        OR session_end<session_start OR (session_end IS NOT NULL AND
          ABS(EXTRACT(EPOCH FROM (session_end-session_start))-COALESCE(duration_seconds,0))>1))
      OR EXISTS (SELECT 1 FROM user_farmasi_sessions w JOIN ems2_work_session_snapshots s
        ON s.local_user_id=w.user_id AND s.session_start=w.session_start WHERE w.user_id={id}
        AND (w.session_end IS DISTINCT FROM s.session_end OR w.duration_seconds::bigint IS DISTINCT FROM s.duration_seconds))
      AS needs_review"#).select_one().await?.or_abort(500)?.try_get::<bool>("needs_review")?;
    Ok(WorkSummary {
        period_seconds: totals.try_get("period_seconds")?,
        all_seconds: totals.try_get("all_seconds")?,
        today_sessions,
        needs_review,
    })
}

async fn work_summary(user: &UserRh, start: &str, end: &str) -> laravel::Result<WorkSummary> {
    let id = user.id as i32;
    let totals = db::query!(r#"SELECT
        COALESCE(SUM(duration_seconds) FILTER (WHERE session_start >= {start}::date AND session_start < {end}::date + INTERVAL '1 day'), 0)::bigint AS period_seconds,
        COALESCE(SUM(duration_seconds), 0)::bigint AS all_seconds
        FROM user_farmasi_sessions WHERE user_id={id}"#).select_one().await?.or_abort(500)?;
    let today_sessions = db::query!(r#"SELECT TO_CHAR(session_start,'HH24:MI:SS') AS start,
        TO_CHAR(session_end,'HH24:MI:SS') AS end, session_end IS NULL AS active,
        (EXTRACT(EPOCH FROM (session_start AT TIME ZONE 'Asia/Jakarta')) * 1000)::bigint AS started_at_ms,
        CASE WHEN session_end IS NULL THEN
          GREATEST(EXTRACT(EPOCH FROM ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - session_start))::bigint, 0)
        ELSE COALESCE(duration_seconds, 0)::bigint END AS seconds
        FROM user_farmasi_sessions WHERE user_id={id} AND session_start::date=(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date
        ORDER BY session_start"#).select().await?.into_iter().map(|row| -> laravel::Result<WorkSession> {
            Ok(WorkSession { start: row.try_get("start")?, end: row.try_get("end")?, seconds: row.try_get("seconds")?, active: row.try_get("active")?, started_at_ms: row.try_get("started_at_ms")? })
        }).collect::<laravel::Result<Vec<_>>>()?;
    Ok(WorkSummary {
        period_seconds: totals.try_get("period_seconds")?,
        all_seconds: totals.try_get("all_seconds")?,
        today_sessions,
        needs_review: false,
    })
}

async fn authorize_report(user: &UserRh, session: &Session, requested: Option<&str>) -> laravel::Result<()> {
    let id = user.id as i32;
    let (unit, can_choose) = crate::http::unit_scope::selected_in_session(user, requested, session, true).await?;
    if !can_choose && requested.is_some_and(|requested| requested != unit) {
        laravel::abort!(403);
    }
    let row = db::query!(r#"SELECT position FROM user_rh WHERE id={id}"#)
        .select_one()
        .await?
        .or_abort(403)?;
    let position: Option<String> = row.try_get("position")?;
    if !unit.eq_ignore_ascii_case(crate::http::unit_scope::hospital())
        || super::promotion_requests::normalize_position(position.as_deref().unwrap_or_default()) == "trainee"
    {
        laravel::abort!(403);
    }
    Ok(())
}

async fn duty_report(range: &str, start: &str, end: &str) -> laravel::Result<duty_hours::Report> {
    let enabled = db::query!("SELECT COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='all_external_apis'),1)=1 AND COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='medical_center'),1)=1 AS enabled")
        .select_one().await?.or_abort(500)?.try_get::<bool>("enabled")?;
    if !enabled {
        laravel::abort!(503);
    }
    let period = if range == "weekly" { "1_week" } else { "custom_range" };
    duty_hours::fetch(period, start, end).await
}

fn report_rows(report: &duty_hours::Report) -> Vec<AttendanceRow> {
    report
        .rows
        .iter()
        .enumerate()
        .map(|(index, row)| {
            let staff = row.registered_staff.as_ref();
            let position = row.role.as_deref().or_else(|| staff.map(|s| s.position.as_str()));
            AttendanceRow {
                id: index as i32 + 1,
                name: staff
                    .map(|s| s.full_name.clone())
                    .or_else(|| row.name.clone())
                    .unwrap_or_else(|| "-".into()),
                citizen_id: staff.and_then(|s| s.citizen_id.clone()),
                position: position.map(|value| position_label(Some(value)).to_owned()),
                sessions: row.total_sessions.max(0),
                seconds: row.total_seconds.max(0),
                formatted_time: row.formatted_duty_time.clone(),
                last_duty: row.last_duty_at.clone(),
                rank: (index < 3 && row.total_seconds > 0).then_some(index + 1),
                awards: Vec::new(),
            }
        })
        .collect()
}

fn position_label(position: Option<&str>) -> &str {
    let normalized = super::promotion_requests::normalize_position(position.unwrap_or_default());
    match normalized.as_str() {
        "general_practitioner" => "Dokter Umum",
        "specialist" => "Dokter Spesialis",
        "co_asst" | "co_ass" => "Co. Asst",
        "paramedic" => "Paramedic",
        "trainee" => "Trainee",
        _ => position.unwrap_or("-"),
    }
}

fn citizen_hash(id: &str) -> String {
    Sha256::digest(id.trim().to_ascii_uppercase().as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

type RankHistory = HashMap<String, HashMap<String, usize>>;
static RANK_HISTORY_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn date_only(value: &str) -> Option<String> {
    let date = value.get(..10)?;
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .ok()
        .map(|d| d.to_string())
}

async fn add_rank_awards(rows: &mut [AttendanceRow], range: &str, report_start: &str) {
    let _guard = RANK_HISTORY_LOCK.lock().await;
    let path = "storage/app/private/attendance_top3_history.json";
    let mut history: RankHistory = tokio::fs::read(path)
        .await
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let today = chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now())
        .with_timezone(&chrono::FixedOffset::east_opt(7 * 3600).unwrap());
    let month = report_start.get(..7).unwrap_or_default().to_owned();
    let first = today.date_naive().with_day(1).unwrap();
    if let Some(previous_end) = first.pred_opt() {
        let previous_key = previous_end.format("%Y-%m").to_string();
        if !history.contains_key(&previous_key) {
            let previous_start = previous_end.with_day(1).unwrap();
            if let Ok(report) = duty_report("custom", &previous_start.to_string(), &previous_end.to_string()).await {
                let ranks = report
                    .rows
                    .iter()
                    .take(3)
                    .enumerate()
                    .filter_map(|(i, row)| {
                        let id = row
                            .registered_staff
                            .as_ref()?
                            .citizen_id
                            .as_deref()?
                            .trim()
                            .to_ascii_uppercase();
                        if id.is_empty() || row.total_seconds <= 0 {
                            return None;
                        }
                        Some((citizen_hash(&id), i + 1))
                    })
                    .collect();
                history.insert(previous_key, ranks);
                if let Ok(bytes) = serde_json::to_vec(&history) {
                    let temporary = "storage/app/private/attendance_top3_history.tmp";
                    use tokio::io::AsyncWriteExt;
                    if let Ok(mut file) = tokio::fs::OpenOptions::new()
                        .write(true)
                        .create(true)
                        .truncate(true)
                        .mode(0o600)
                        .open(temporary)
                        .await
                    {
                        if file.write_all(&bytes).await.is_ok() {
                            drop(file);
                            let _ = tokio::fs::rename(temporary, path).await;
                        }
                    }
                }
            }
        }
    }
    apply_rank_awards(rows, range, &month, &history);
}

fn apply_rank_awards(rows: &mut [AttendanceRow], range: &str, month: &str, history: &RankHistory) {
    for row in rows {
        if range == "monthly" {
            if let Some(rank) = row.rank {
                row.awards.push(RankAward {
                    month: month.to_owned(),
                    rank,
                });
            }
        }
        if let Some(id) = row.citizen_id.as_deref().map(str::trim).filter(|id| !id.is_empty()) {
            let hash = citizen_hash(id);
            for (previous_month, ranks) in history {
                if let Some(&rank) = ranks.get(&hash) {
                    row.awards.push(RankAward {
                        month: previous_month.clone(),
                        rank,
                    });
                }
            }
            row.awards.sort_by(|a, b| b.month.cmp(&a.month));
        }
    }
}

#[cfg(test)]
mod award_tests {
    use super::{AttendanceRow, RankHistory, apply_rank_awards, citizen_hash};
    use std::collections::HashMap;

    #[test]
    fn awards_keep_each_historical_month_and_current_rank() {
        let mut rows = vec![AttendanceRow {
            id: 1,
            name: "QA".into(),
            citizen_id: Some("ABC123".into()),
            position: None,
            sessions: 1,
            seconds: 3600,
            formatted_time: None,
            last_duty: None,
            rank: Some(1),
            awards: Vec::new(),
        }];
        let hash = citizen_hash("abc123");
        let history: RankHistory = HashMap::from([
            ("2026-10".into(), HashMap::from([(hash.clone(), 3)])),
            ("2026-11".into(), HashMap::from([(hash, 2)])),
        ]);
        apply_rank_awards(&mut rows, "monthly", "2026-12", &history);
        let awards: Vec<_> = rows[0].awards.iter().map(|a| (a.month.as_str(), a.rank)).collect();
        assert_eq!(awards, vec![("2026-12", 1), ("2026-11", 2), ("2026-10", 3)]);
    }
}

async fn load(
    _user: &UserRh,
    filters: AttendanceFilters,
    report: bool,
) -> laravel::Result<(String, String, String, Vec<AttendanceRow>)> {
    let range = filters.range.clone().unwrap_or_else(|| {
        if report {
            "monthly".into()
        } else {
            "current_week".into()
        }
    });
    if range == "custom" && (filters.start.is_none() || filters.end.is_none()) {
        invalid!(start => "Pilih tanggal awal dan akhir.");
    }
    if range == "custom" && matches!((&filters.start, &filters.end), (Some(start), Some(end)) if start > end) {
        invalid!(end => "Tanggal akhir harus setelah tanggal awal.");
    }
    let anchor = if report && range == "monthly" {
        None
    } else {
        filters.start.clone()
    };
    let end = filters.end.clone();
    let period = range.as_str();
    let window = db::query!(r#"WITH clock AS (
        SELECT COALESCE({anchor}::date, (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date) AS day
    ) SELECT TO_CHAR(CASE
        WHEN {period}='custom' THEN day
        WHEN {period}='daily' THEN day
        WHEN {period}='monthly' THEN DATE_TRUNC('month', day)::date
        WHEN {period}='weekly' THEN DATE_TRUNC('week', day)::date
        WHEN {period}='last_week' THEN DATE_TRUNC('week', (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'))::date - 7
        ELSE DATE_TRUNC('week', (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'))::date END, 'YYYY-MM-DD') AS start_date,
      TO_CHAR(CASE
        WHEN {period}='custom' THEN {end}::date
        WHEN {period}='daily' THEN day
        WHEN {period}='monthly' THEN (DATE_TRUNC('month', day) + INTERVAL '1 month - 1 day')::date
        WHEN {period}='weekly' THEN DATE_TRUNC('week', day)::date + 6
        WHEN {period}='last_week' THEN DATE_TRUNC('week', (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'))::date - 1
        ELSE DATE_TRUNC('week', (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'))::date + 6 END, 'YYYY-MM-DD') AS end_date
      FROM clock"#).select_one().await?.or_abort(500)?;
    let start: String = window.try_get("start_date")?;
    let end: String = window.try_get("end_date")?;
    if report {
        return Ok((start, end, range, Vec::new()));
    }
    let rows = db::query!(
        r#"SELECT s.user_id AS id, MAX(s.medic_name) AS full_name, u.citizen_id,
             MAX(s.medic_jabatan) AS position, COUNT(*)::bigint AS sessions,
             COALESCE(SUM(s.duration_seconds), 0)::bigint AS seconds,
             TO_CHAR(MAX(s.session_start), 'YYYY-MM-DD HH24:MI') AS last_duty
           FROM user_farmasi_sessions s JOIN user_rh u ON u.id = s.user_id
           WHERE s.session_start >= {start}::date
             AND s.session_start < {end}::date + INTERVAL '1 day'
           GROUP BY s.user_id, u.citizen_id
           ORDER BY seconds DESC, full_name, s.user_id"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| -> laravel::Result<AttendanceRow> {
        Ok(AttendanceRow {
            id: row.try_get("id")?,
            name: row.try_get("full_name")?,
            citizen_id: row.try_get("citizen_id")?,
            position: row.try_get("position")?,
            sessions: row.try_get("sessions")?,
            seconds: row.try_get("seconds")?,
            formatted_time: None,
            last_duty: row.try_get("last_duty")?,
            rank: None,
            awards: Vec::new(),
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    Ok((start, end, range, rows))
}

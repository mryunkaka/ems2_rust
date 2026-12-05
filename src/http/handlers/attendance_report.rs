use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use laravel::prelude::*;
use serde::Serialize;
use sha2::{Digest, Sha256};
use time::Date;

use crate::integrations::duty_hours::{self, Report};
use crate::models::User;

#[derive(Default)]
#[laravel::query]
pub struct AttendanceQuery {
    #[serde(rename = "type")]
    kind: Option<String>,
    start: Option<String>,
    end: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AttendanceResponse {
    period_label: String,
    report: Report,
    current_ranks: HashMap<String, usize>,
    historical_ranks: HashMap<String, Vec<RankAward>>,
}

#[derive(Clone, Serialize)]
struct RankAward {
    month: String,
    rank: i32,
}

type History = HashMap<String, HashMap<String, i32>>;

pub async fn page(Authenticated(user): Authenticated<User>, session: Session) -> Response {
    if crate::http::handlers::auth::normalize_position(user.position.as_deref()) == "trainee" {
        return laravel::abort(403).into_response();
    }
    if effective_unit(&user, &session) != "roxwood" {
        return Redirect::to("/dashboard").into_response();
    }
    crate::http::handlers::frontend::shell(session.get("error"), session.get("success"), session.get("status"))
        .into_response()
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<AttendanceQuery>,
    session: Session,
) -> Response {
    if !authorized(&user, &session) {
        return laravel::abort(403).into_response();
    }
    let (kind, period, start, end) = match period_range(&query, jakarta_today()) {
        Ok(range) => range,
        Err(message) => {
            return Json(serde_json::json!({"message": message}))
                .with_status(400)
                .into_response();
        }
    };
    if duty_hours::DutyHoursApiConfig::configured()
        .key
        .as_deref()
        .is_none_or(|key| key.trim().is_empty())
    {
        return Json(serde_json::json!({"message": "API key laporan absensi belum dikonfigurasi di server."}))
            .with_status(503)
            .into_response();
    }
    let mut report = match duty_hours::fetch(&period, &start, &end).await {
        Ok(report) => report,
        Err(_) => {
            tracing::error!("Attendance report API request failed");
            return Json(serde_json::json!({"message": "Data absensi belum dapat dimuat dari Medical Center."}))
                .with_status(502)
                .into_response();
        }
    };
    label_report_positions(&mut report);
    let history = load_history().await;
    let historical_by_hash = history
        .iter()
        .flat_map(|(month, ranks)| {
            ranks.iter().map(move |(hash, rank)| {
                (
                    hash.clone(),
                    RankAward {
                        month: month.clone(),
                        rank: *rank,
                    },
                )
            })
        })
        .fold(HashMap::<String, Vec<RankAward>>::new(), |mut result, (hash, award)| {
            result.entry(hash).or_default().push(award);
            result
        });
    let current_ranks = if kind == "monthly" {
        top_ranks(&report)
    } else {
        HashMap::new()
    };
    let historical_ranks = report
        .rows
        .iter()
        .filter_map(|row| {
            let id = row
                .registered_staff
                .as_ref()?
                .citizen_id
                .as_deref()?
                .trim()
                .to_ascii_uppercase();
            if id.is_empty() {
                return None;
            }
            let hash = sha256_hex(id.as_bytes());
            historical_by_hash.get(&hash).map(|awards| (id, awards.clone()))
        })
        .collect();
    let body = AttendanceResponse {
        period_label: period_label(&kind).to_owned(),
        report,
        current_ranks,
        historical_ranks,
    };
    Json(body)
        .with_header("cache-control", "no-store, max-age=0")
        .into_response()
}

pub async fn export(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<AttendanceQuery>,
    session: Session,
) -> Response {
    if !authorized(&user, &session) {
        return laravel::abort(403).into_response();
    }
    let (kind, period, start, end) = match period_range(&query, jakarta_today()) {
        Ok(range) => range,
        Err(message) => return Response::new(message).with_status(400),
    };
    if duty_hours::DutyHoursApiConfig::configured()
        .key
        .as_deref()
        .is_none_or(|key| key.trim().is_empty())
    {
        return Response::new("API key laporan absensi belum dikonfigurasi di server.").with_status(503);
    }
    let mut report = match duty_hours::fetch(&period, &start, &end).await {
        Ok(report) => report,
        Err(_) => {
            tracing::error!("Attendance report export API request failed");
            return Response::new("Data absensi belum dapat dimuat dari Medical Center.").with_status(502);
        }
    };
    label_report_positions(&mut report);
    match build_xlsx(&report) {
        Ok(bytes) => {
            let now = laravel::now().in_tz("Asia/Jakarta").ok();
            let date = now
                .as_ref()
                .map(|time| time.format("%Y%m%d-%H%M%S"))
                .unwrap_or_else(|| "export".to_owned());
            Response::new(bytes)
                .with_header(
                    "content-type",
                    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
                )
                .with_header(
                    "content-disposition",
                    format!("attachment; filename=\"laporan-absensi-roxwood-{kind}-{date}.xlsx\""),
                )
                .with_header("cache-control", "no-store, max-age=0")
                .with_header("pragma", "no-cache")
        }
        Err(_) => {
            tracing::error!("Attendance report XLSX generation failed");
            laravel::abort(500).into_response()
        }
    }
}

fn authorized(user: &User, session: &Session) -> bool {
    crate::http::handlers::auth::normalize_position(user.position.as_deref()) != "trainee"
        && effective_unit(user, session) == "roxwood"
}

fn effective_unit(user: &User, session: &Session) -> &'static str {
    if user.can_view_all_units.unwrap_or(false) {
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

fn period_range(query: &AttendanceQuery, today: Date) -> Result<(String, String, String, String), &'static str> {
    let kind = query.kind.as_deref().unwrap_or("monthly");
    let kind = if ["daily", "weekly", "monthly", "custom"].contains(&kind) {
        kind
    } else {
        "daily"
    }
    .to_owned();
    let month_start =
        Date::from_calendar_date(today.year(), today.month(), 1).map_err(|_| "Tanggal laporan tidak valid.")?;
    let month_end = Date::from_calendar_date(today.year(), today.month(), today.month().length(today.year()))
        .map_err(|_| "Tanggal laporan tidak valid.")?;
    let start = query.start.clone().unwrap_or_else(|| {
        if kind == "monthly" {
            format_date(month_start)
        } else {
            format_date(today)
        }
    });
    let end = query.end.clone().unwrap_or_else(|| {
        if kind == "monthly" {
            format_date(month_end)
        } else {
            format_date(today)
        }
    });
    match kind.as_str() {
        "daily" => {
            let date = parse_date(&start).ok_or("Rentang tanggal tidak valid.")?;
            Ok((kind, "custom_range".to_owned(), format_date(date), format_date(date)))
        }
        "weekly" => Ok((kind, "1_week".to_owned(), String::new(), String::new())),
        "monthly" => Ok((
            kind,
            "custom_range".to_owned(),
            format_date(month_start),
            format_date(month_end),
        )),
        "custom" => {
            let from = parse_date(&start).ok_or("Rentang tanggal tidak valid.")?;
            let until = parse_date(&end).ok_or("Rentang tanggal tidak valid.")?;
            if from > until {
                return Err("Rentang tanggal tidak valid.");
            }
            Ok((kind, "custom_range".to_owned(), format_date(from), format_date(until)))
        }
        _ => unreachable!(),
    }
}

fn parse_date(value: &str) -> Option<Date> {
    let format = time::format_description::parse_borrowed::<1>("[year]-[month]-[day]").ok()?;
    let date = Date::parse(value, &format).ok()?;
    (date.format(&format).ok()?.as_str() == value).then_some(date)
}

fn format_date(date: Date) -> String {
    date.format(&time::format_description::parse_borrowed::<1>("[year]-[month]-[day]").expect("fixed date format"))
        .unwrap_or_default()
}

fn jakarta_today() -> Date {
    let date = laravel::now()
        .in_tz("Asia/Jakarta")
        .map(|now| now.format("%Y-%m-%d"))
        .unwrap_or_else(|_| laravel::now().format("%Y-%m-%d"));
    parse_date(&date).expect("framework date is valid")
}

fn sha256_hex(value: &[u8]) -> String {
    Sha256::digest(value).iter().map(|byte| format!("{byte:02x}")).collect()
}

fn period_label(kind: &str) -> &'static str {
    match kind {
        "daily" => "Harian",
        "weekly" => "Mingguan",
        "monthly" => "Bulanan",
        _ => "Custom",
    }
}

fn label_report_positions(report: &mut Report) {
    for row in &mut report.rows {
        let position = row
            .role
            .as_deref()
            .or_else(|| row.registered_staff.as_ref().map(|staff| staff.position.as_str()));
        let normalized = crate::http::handlers::auth::normalize_position(position);
        row.role = Some(
            match normalized.as_str() {
                "trainee" => "Trainee",
                "paramedic" => "Paramedic",
                "co_asst" | "co_ass" => "Co. Asst",
                "general_practitioner" => "Dokter Umum",
                "specialist" => "Dokter Spesialis",
                "" => "-",
                _ => position.unwrap_or("-"),
            }
            .to_owned(),
        );
    }
}

fn top_ranks(report: &Report) -> HashMap<String, usize> {
    report
        .rows
        .iter()
        .take(3)
        .take_while(|row| row.total_seconds > 0)
        .enumerate()
        .filter_map(|(rank, row)| {
            row.registered_staff
                .as_ref()?
                .citizen_id
                .as_deref()
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .map(|id| (id.to_ascii_uppercase(), rank + 1))
        })
        .collect()
}

async fn load_history() -> History {
    let now = jakarta_today();
    let previous = previous_month(now);
    let month = format!("{:04}-{:02}", previous.year(), u8::from(previous.month()));
    let mut history = history_path()
        .and_then(|path| fs::read(path).ok())
        .and_then(|data| serde_json::from_slice::<History>(&data).ok())
        .unwrap_or_default();
    let new_ranks = if !history.contains_key(&month) {
        if let (Some(start), Some(end)) = (
            Date::from_calendar_date(previous.year(), previous.month(), 1).ok(),
            Date::from_calendar_date(
                previous.year(),
                previous.month(),
                previous.month().length(previous.year()),
            )
            .ok(),
        ) {
            duty_hours::fetch("custom_range", &format_date(start), &format_date(end))
                .await
                .ok()
                .map(|report| top_hashes(&report))
        } else {
            None
        }
    } else {
        None
    };
    if let Some(ranks) = new_ranks {
        history.insert(month, ranks);
        if let Some(path) = history_path() {
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Ok(bytes) = serde_json::to_vec(&history) {
                let stamp = laravel::now().format("%s%f");
                let temp = path.with_extension(format!("json.{}.tmp", stamp));
                if fs::write(&temp, bytes).is_ok() {
                    let _ = fs::rename(temp, path);
                }
            }
        }
    }
    history
}

fn history_path() -> Option<PathBuf> {
    Some(
        std::env::var_os("EMS_ATTENDANCE_TOP3_HISTORY_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("storage/cache/attendance_top3_history.json")),
    )
}

fn previous_month(date: Date) -> Date {
    let first = Date::from_calendar_date(date.year(), date.month(), 1).unwrap_or(date);
    first.previous_day().unwrap_or(first)
}

fn top_hashes(report: &Report) -> HashMap<String, i32> {
    report
        .rows
        .iter()
        .filter(|row| row.total_seconds > 0)
        .take(3)
        .enumerate()
        .filter_map(|(index, row)| {
            let id = row
                .registered_staff
                .as_ref()?
                .citizen_id
                .as_deref()?
                .trim()
                .to_ascii_uppercase();
            if id.is_empty() {
                return None;
            }
            let hash = sha256_hex(id.as_bytes());
            Some((hash, index as i32 + 1))
        })
        .collect()
}

fn build_xlsx(report: &Report) -> Result<Vec<u8>, rust_xlsxwriter::XlsxError> {
    use rust_xlsxwriter::{Color, Format, FormatAlign, Workbook};
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet().set_name("Laporan Absensi")?;
    let title = Format::new()
        .set_bold()
        .set_font_size(16)
        .set_font_color(Color::RGB(0x0F766E))
        .set_align(FormatAlign::Center);
    let muted = Format::new()
        .set_font_color(Color::RGB(0x64748B))
        .set_align(FormatAlign::Center);
    let header = Format::new()
        .set_bold()
        .set_font_color(Color::White)
        .set_background_color(Color::RGB(0x0D9488))
        .set_align(FormatAlign::Center);
    sheet.merge_range(0, 0, 0, 6, "LAPORAN ABSENSI MEDIS ROXWOOD", &title)?;
    let period_title = format!("Periode: {} — {}", report.date_range.from, report.date_range.to);
    let summary_title = format!("Jumlah medis: {}", report.rows.len());
    sheet.merge_range(1, 0, 1, 6, &period_title, &muted)?;
    sheet.merge_range(2, 0, 2, 6, &summary_title, &muted)?;
    for (column, value) in [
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
        sheet.write_string_with_format(4, column as u16, *value, &header)?;
    }
    for (index, row) in report.rows.iter().enumerate() {
        let staff = row.registered_staff.as_ref();
        let r = index as u32 + 5;
        let row_format = if index < 3 && row.total_seconds > 0 {
            Format::new().set_background_color(Color::RGB([0xFEF3C7, 0xE2E8F0, 0xFFEDD5][index]))
        } else {
            Format::new()
        };
        sheet.write_number_with_format(r, 0, (index + 1) as f64, &row_format)?;
        sheet.write_string_with_format(
            r,
            1,
            staff
                .map(|s| s.full_name.as_str())
                .or(row.name.as_deref())
                .unwrap_or("-"),
            &row_format,
        )?;
        sheet.write_string_with_format(
            r,
            2,
            staff.and_then(|s| s.citizen_id.as_deref()).unwrap_or("-"),
            &row_format,
        )?;
        sheet.write_string_with_format(
            r,
            3,
            row.role
                .as_deref()
                .or(staff.map(|s| s.position.as_str()))
                .unwrap_or("-"),
            &row_format,
        )?;
        sheet.write_string_with_format(
            r,
            4,
            row.formatted_duty_time.as_deref().unwrap_or("0 Jam 0 Menit"),
            &row_format,
        )?;
        sheet.write_number_with_format(r, 5, row.total_sessions as f64, &row_format)?;
        sheet.write_string_with_format(r, 6, row.last_duty_at.as_deref().unwrap_or("-"), &row_format)?;
    }
    let last = report.rows.len().max(1) as u32 + 4;
    sheet.set_freeze_panes(5, 0)?;
    sheet.autofilter(4, 0, last, 6)?;
    for (column, width) in [8.0, 28.0, 16.0, 25.0, 20.0, 14.0, 22.0].into_iter().enumerate() {
        sheet.set_column_width(column as u16, width)?;
    }
    workbook.save_to_buffer()
}

#[cfg(test)]
mod tests {
    use super::{AttendanceQuery, build_xlsx, parse_date, period_range, previous_month, top_hashes, top_ranks};
    use crate::integrations::duty_hours::{DateRange, RegisteredStaff, Report, ReportRow};
    use calamine::{DataType, Reader, open_workbook_auto_from_rs};
    use std::io::Cursor;
    use time::{Date, Month};

    #[test]
    fn validates_periods_and_normalizes_daily_and_monthly_ranges() {
        let today = Date::from_calendar_date(2026, Month::December, 5).unwrap();
        let daily = AttendanceQuery {
            kind: Some("daily".into()),
            start: Some("2026-02-30".into()),
            ..Default::default()
        };
        assert!(period_range(&daily, today).is_err());
        let weekly = AttendanceQuery {
            kind: Some("weekly".into()),
            ..Default::default()
        };
        assert_eq!(period_range(&weekly, today).unwrap().1, "1_week");
        let custom = AttendanceQuery {
            kind: Some("custom".into()),
            start: Some("2026-12-05".into()),
            end: Some("2026-12-04".into()),
        };
        assert!(period_range(&custom, today).is_err());
        let monthly = AttendanceQuery {
            kind: Some("monthly".into()),
            start: None,
            end: None,
        };
        let value = period_range(&monthly, today).unwrap();
        assert_eq!(value.1, "custom_range");
        assert!(parse_date(&value.2).is_some());
        assert_eq!(value.2, "2026-12-01");
        assert_eq!(value.3, "2026-12-31");
    }

    #[test]
    fn top_three_requires_positive_duty_and_citizen_id() {
        let report = Report {
            period: "custom_range".into(),
            date_range: DateRange::default(),
            summary: serde_json::Value::Null,
            rows: vec![row(20, Some("A")), row(10, None), row(0, Some("C")), row(5, Some("D"))],
        };
        assert_eq!(top_ranks(&report).get("A"), Some(&1));
        assert!(!top_ranks(&report).contains_key("D"));
    }

    #[test]
    fn persisted_monthly_awards_never_store_raw_citizen_ids() {
        let report = Report {
            period: "month".to_owned(),
            date_range: DateRange::default(),
            summary: serde_json::Value::Null,
            rows: vec![row(60, Some("RH001"))],
        };
        let ranks = top_hashes(&report);
        let key = ranks.keys().next().unwrap();
        assert_eq!(key.len(), 64);
        assert!(!ranks.contains_key("RH001"));
        assert_eq!(ranks.get(key), Some(&1));
    }

    #[test]
    fn previous_month_handles_year_boundary() {
        let date = Date::from_calendar_date(2026, Month::January, 12).unwrap();
        let previous = previous_month(date);
        assert_eq!((previous.year(), previous.month()), (2025, Month::December));
    }

    #[test]
    fn xlsx_export_contains_legacy_report_columns_and_staff_values() {
        let report = Report {
            period: "custom_range".to_owned(),
            date_range: DateRange {
                from: "2026-12-01".to_owned(),
                to: "2026-12-31".to_owned(),
            },
            summary: serde_json::Value::Null,
            rows: vec![row(3600, Some("RH001"))],
        };
        let bytes = build_xlsx(&report).unwrap();
        let mut workbook = open_workbook_auto_from_rs(Cursor::new(bytes)).unwrap();
        assert_eq!(workbook.sheet_names(), ["Laporan Absensi"]);
        let sheet = workbook.worksheet_range("Laporan Absensi").unwrap();
        assert_eq!(sheet.get((4, 0)).unwrap().as_string().as_deref(), Some("Rank"));
        assert_eq!(sheet.get((4, 6)).unwrap().as_string().as_deref(), Some("Duty Terakhir"));
        assert_eq!(sheet.get((5, 1)).unwrap().as_string().as_deref(), Some("Medis"));
        assert_eq!(sheet.get((5, 2)).unwrap().as_string().as_deref(), Some("RH001"));
    }

    fn row(seconds: i64, citizen_id: Option<&str>) -> ReportRow {
        ReportRow {
            name: None,
            role: None,
            role_name: None,
            total_seconds: seconds,
            formatted_duty_time: None,
            total_sessions: 0,
            last_duty_at: None,
            hospital: Some("roxwood".into()),
            citizen_id: None,
            staff_id: None,
            user_id: None,
            registered_staff: Some(RegisteredStaff {
                id: 1,
                full_name: "Medis".into(),
                citizen_id: citizen_id.map(str::to_owned),
                position: "paramedic".into(),
            }),
        }
    }
}

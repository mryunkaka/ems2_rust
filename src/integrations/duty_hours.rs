use laravel::http::client::Client;
use laravel::time::ToSpan;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

const DUTY_HOURS_URL: &str = "https://medicalcenterime.my.id/api/duty-hours";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct Report {
    pub period: String,
    pub date_range: DateRange,
    #[serde(default, skip_serializing)]
    pub summary: Value,
    pub rows: Vec<ReportRow>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DateRange {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportRow {
    pub name: Option<String>,
    pub role: Option<String>,
    #[serde(skip_serializing)]
    pub role_name: Option<String>,
    #[serde(default, deserialize_with = "deserialize_i64")]
    pub total_seconds: i64,
    pub formatted_duty_time: Option<String>,
    #[serde(default, deserialize_with = "deserialize_i64")]
    pub total_sessions: i64,
    pub last_duty_at: Option<String>,
    #[serde(skip_serializing)]
    pub hospital: Option<String>,
    #[serde(skip_serializing)]
    pub citizen_id: Option<String>,
    #[serde(skip_serializing)]
    pub staff_id: Option<String>,
    #[serde(skip_serializing)]
    #[serde(default, deserialize_with = "deserialize_option_i64")]
    pub user_id: Option<i64>,
    #[serde(default)]
    pub registered_staff: Option<RegisteredStaff>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegisteredStaff {
    pub id: i64,
    pub full_name: String,
    pub citizen_id: Option<String>,
    pub position: String,
}

#[derive(Clone, laravel::db::FromRow)]
struct LocalStaff {
    id: i64,
    full_name: String,
    citizen_id: Option<String>,
    position: Option<String>,
}

#[derive(Deserialize)]
struct ApiPayload {
    success: bool,
    data: Vec<ReportRow>,
    period: Option<String>,
    date_range: Option<DateRange>,
    summary: Option<Value>,
    pagination: Option<Pagination>,
}

#[derive(Deserialize)]
struct Pagination {
    has_next: bool,
}

pub async fn fetch(period: &str, start: &str, end: &str) -> laravel::Result<Report> {
    let key = crate::http::handlers::api_controls::credential("duty").unwrap_or_default();
    let key = key.trim();
    if key.is_empty() {
        return Err(report_error("API key laporan absensi belum dikonfigurasi di server."));
    }
    fetch_with_key(key, period, start, end).await
}

pub async fn fetch_with_key(key: &str, period: &str, start: &str, end: &str) -> laravel::Result<Report> {
    let mut report = fetch_raw_with_key(key, period, start, end).await?;
    let unit = crate::http::unit_scope::hospital();
    let local = laravel::db::query!("SELECT id::bigint AS id, full_name, citizen_id, position FROM user_rh WHERE COALESCE(NULLIF(LOWER(TRIM(unit_code)), ''), 'roxwood') = {unit} AND TRIM(COALESCE(citizen_id, '')) <> ''")
        .select_as::<LocalStaff>().await?;
    report.rows = map_rows(report.rows, local, unit);
    Ok(report)
}

pub async fn fetch_identity_rows() -> laravel::Result<Vec<ReportRow>> {
    let key = crate::http::handlers::api_controls::credential("duty").unwrap_or_default();
    if key.trim().is_empty() {
        return Err(report_error("API key laporan absensi belum dikonfigurasi di server."));
    }
    let today: String =
        laravel::db::query!("SELECT (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date::text AS today")
            .select_one()
            .await?
            .unwrap()
            .try_get("today")?;
    let report = fetch_raw_with_key(key.trim(), "custom_range", "1970-01-01", &today).await?;
    Ok(report
        .rows
        .into_iter()
        .filter(|row| {
            row.hospital.as_deref().is_some_and(|hospital| {
                hospital
                    .trim()
                    .eq_ignore_ascii_case(crate::http::unit_scope::hospital())
            })
        })
        .collect())
}

pub(crate) async fn probe(key: &str) -> bool {
    let today = (chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now()) + chrono::Duration::hours(7))
        .date_naive()
        .to_string();
    request_report(key, "custom_range", &today, &today).await.is_ok()
}

// The same period is requested by many dashboards. Cache only successful, unit-filtered reports.
async fn fetch_raw_with_key(key: &str, period: &str, start: &str, end: &str) -> laravel::Result<Report> {
    use sha2::{Digest, Sha256};
    use std::sync::{Arc, LazyLock};
    use std::time::{Duration, Instant};
    use tokio::sync::Mutex;
    type Entry = Arc<Mutex<Option<(Instant, Report)>>>;
    static REPORTS: LazyLock<Mutex<HashMap<[u8; 32], Entry>>> = LazyLock::new(Default::default);
    if std::env::var("APP_ENV").as_deref() != Ok("production") {
        return request_report(key, period, start, end).await;
    }
    let unit = crate::http::unit_scope::hospital();
    let hash: [u8; 32] = Sha256::digest(format!("{unit}\0{period}\0{start}\0{end}\0{key}").as_bytes()).into();
    let entry = {
        let mut cache = REPORTS.lock().await;
        if cache.len() >= 24 && !cache.contains_key(&hash) {
            if let Some(old) = cache.keys().next().copied() {
                cache.remove(&old);
            }
        }
        cache.entry(hash).or_default().clone()
    };
    let mut slot = entry.lock().await;
    if let Some((at, report)) = slot.as_ref() {
        if at.elapsed() < Duration::from_secs(60) {
            return Ok(report.clone());
        }
    }
    let mut report = request_report(key, period, start, end).await?;
    report.rows.retain(|row| {
        row.hospital
            .as_deref()
            .is_some_and(|h| h.trim().eq_ignore_ascii_case(unit))
    });
    report.summary = Value::Null;
    *slot = Some((Instant::now(), report.clone()));
    Ok(report)
}

async fn request_report(key: &str, period: &str, start: &str, end: &str) -> laravel::Result<Report> {
    let mut page = 1usize;
    let mut first = None;
    let mut all_rows = Vec::new();
    loop {
        let mut request = Client::for_provider()
            .timeout(45.seconds())
            .connect_timeout(10.seconds())
            .get(DUTY_HOURS_URL)
            .header("Accept", "application/json")
            .header("Cache-Control", "no-cache")
            .header("X-API-Key", key)
            .query([("period", period), ("per_page", "1000")]);
        if period == "custom_range" {
            request = request.query([("start_date", start), ("end_date", end)]);
        }
        if page > 1 {
            request = request.query([("page", page.to_string())]);
        }
        let response = request
            .await
            .map_err(|_| report_error("Gagal mengambil data absensi dari Medical Center."))?
            .ensure_successful()
            .map_err(|_| report_error("Gagal mengambil data absensi dari Medical Center."))?;
        let mut payload = response
            .json::<ApiPayload>()
            .map_err(|_| report_error("Respons laporan absensi dari Medical Center tidak valid."))?;
        if !payload.success {
            return Err(report_error("Respons laporan absensi dari Medical Center tidak valid."));
        }
        let has_next = payload.pagination.as_ref().is_some_and(|p| p.has_next);
        all_rows.append(&mut payload.data);
        if first.is_none() {
            first = Some(payload);
        }
        if !has_next {
            break;
        }
        if page >= 100 {
            return Err(report_error("Laporan absensi melebihi batas halaman."));
        }
        page += 1;
    }
    let payload = first.ok_or_else(|| report_error("Respons laporan absensi tidak valid."))?;

    Ok(Report {
        period: payload.period.unwrap_or_else(|| period.to_owned()),
        date_range: payload.date_range.unwrap_or_default(),
        summary: payload.summary.unwrap_or(Value::Null),
        rows: all_rows,
    })
}

pub async fn unit_totals(unit: &str, start: &str, end: &str, allowed: &HashSet<i64>) -> Value {
    let key = crate::http::handlers::api_controls::credential("duty").unwrap_or_default();
    if key.trim().is_empty() {
        return serde_json::json!({"success":false});
    }
    unit_totals_with_key(key.trim(), unit, start, end, allowed)
        .await
        .unwrap_or_else(|_| serde_json::json!({"success":false}))
}

pub async fn unit_totals_with_key(
    key: &str,
    unit: &str,
    start: &str,
    end: &str,
    allowed: &HashSet<i64>,
) -> laravel::Result<Value> {
    if !matches!(unit, "roxwood" | "alta") {
        return Err(report_error("Unit tidak valid."));
    }
    let report = fetch_raw_with_key(key, "custom_range", start, end).await?;
    let local = laravel::db::query!(
        r#"SELECT id::bigint AS id, full_name, citizen_id, position FROM user_rh
           WHERE COALESCE(NULLIF(LOWER(TRIM(unit_code)), ''), 'roxwood') = {unit}
             AND TRIM(COALESCE(citizen_id, '')) <> ''"#
    )
    .select_as::<LocalStaff>()
    .await?;
    // Alta is absent from some reports. Missing coverage must not become zero hours.
    let mut seconds = HashMap::<i64, i64>::new();
    if unit == "roxwood" {
        seconds.extend(allowed.iter().map(|id| (*id, 0)));
    }
    for row in map_rows(report.rows, local, unit) {
        if let Some(staff) = row.registered_staff.filter(|staff| allowed.contains(&staff.id)) {
            *seconds.entry(staff.id).or_default() += row.total_seconds.max(0);
        }
    }
    let formatted: HashMap<i64, String> = seconds
        .iter()
        .map(|(id, value)| (*id, format!("{} jam {:02} menit", value / 3600, (value % 3600) / 60)))
        .collect();
    Ok(serde_json::json!({"success":true,"seconds":seconds,"duty_hours":formatted}))
}

fn map_rows(remote_rows: Vec<ReportRow>, local: Vec<LocalStaff>, unit: &str) -> Vec<ReportRow> {
    let mut staff_by_id: HashMap<String, Vec<LocalStaff>> = HashMap::new();
    let mut staff_by_name: HashMap<String, Vec<LocalStaff>> = HashMap::new();
    for staff in local {
        if !is_medical_position(staff.position.as_deref()) {
            continue;
        }
        if let Some(id) = staff
            .citizen_id
            .as_deref()
            .map(normalize_id)
            .filter(|id| !id.is_empty())
        {
            staff_by_id.entry(id).or_default().push(staff.clone());
        }
        let name = name_key(&staff.full_name);
        if !name.is_empty() {
            staff_by_name.entry(name).or_default().push(staff);
        }
    }

    let mut rows = Vec::new();
    for mut row in remote_rows {
        if !row
            .hospital
            .as_deref()
            .is_some_and(|hospital| hospital.trim().eq_ignore_ascii_case(unit))
        {
            continue;
        }
        let mut matches = HashMap::<i64, LocalStaff>::new();
        for external_id in [&row.citizen_id, &row.staff_id]
            .into_iter()
            .flatten()
            .map(|id| normalize_id(id))
            .filter(|id| !id.is_empty())
            .collect::<HashSet<_>>()
        {
            for staff in staff_by_id.get(&external_id).into_iter().flatten() {
                matches.insert(staff.id, staff.clone());
            }
        }
        let conflict = matches.len() > 1;
        let mut registered = if matches.len() == 1 {
            matches.into_values().next()
        } else {
            None
        };
        if registered.is_none() && !conflict && unit == "roxwood" {
            let name_matches = staff_by_name.get(&name_key(row.name.as_deref().unwrap_or_default()));
            if let Some([staff]) = name_matches.map(Vec::as_slice) {
                registered = Some(staff.clone());
            } else if is_remote_medical_role(row.role_name.as_deref()) {
                registered = Some(LocalStaff {
                    id: -row.user_id.unwrap_or_default().saturating_abs(),
                    full_name: row.name.clone().unwrap_or_else(|| "-".to_owned()),
                    citizen_id: row.citizen_id.clone(),
                    position: row.role.clone(),
                });
            } else {
                continue;
            }
        }
        if let Some(staff) = registered {
            row.registered_staff = Some(RegisteredStaff {
                id: staff.id,
                full_name: staff.full_name,
                citizen_id: staff.citizen_id,
                position: staff.position.unwrap_or_else(|| "-".to_owned()),
            });
            rows.push(row);
        }
    }
    rows.sort_by_key(|row| std::cmp::Reverse(row.total_seconds));
    rows
}

pub fn is_medical_position(position: Option<&str>) -> bool {
    let normalized = crate::http::handlers::promotion_requests::normalize_position(position.unwrap_or_default());
    matches!(
        normalized.as_str(),
        "trainee" | "paramedic" | "co_asst" | "general_practitioner" | "specialist"
    )
}

fn is_remote_medical_role(role: Option<&str>) -> bool {
    let role = role.unwrap_or_default().trim().to_ascii_lowercase();
    matches!(
        role.as_str(),
        "trainee"
            | "paramedic"
            | "perawat"
            | "co_ass"
            | "co_asst"
            | "general_practitioner"
            | "dokter_umum"
            | "specialist"
            | "dokter_spesialis"
    )
}

fn normalize_id(id: &str) -> String {
    id.trim().to_ascii_uppercase()
}

fn deserialize_i64<'de, D>(deserializer: D) -> Result<i64, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(match value {
        Value::Null => 0,
        Value::Number(number) => number.as_i64().unwrap_or_default(),
        Value::String(text) => text.trim().parse().unwrap_or_default(),
        _ => 0,
    })
}

fn deserialize_option_i64<'de, D>(deserializer: D) -> Result<Option<i64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(match value {
        Value::Null => None,
        Value::Number(number) => number.as_i64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    })
}

fn name_key(name: &str) -> String {
    let mut value = name.trim().to_owned();
    if value.get(..2).is_some_and(|prefix| prefix.eq_ignore_ascii_case("rh")) {
        let rest = value[2..].trim_start();
        if let Some(rest) = rest.strip_prefix('-') {
            value = rest.trim().to_owned();
        }
    }
    let parts = value.split(',').collect::<Vec<_>>();
    if parts.len() > 1 {
        let suffix = parts.last().unwrap_or(&"").trim().to_ascii_lowercase().replace('.', "");
        if ["s ked", "sked", "a md kep", "amdkep", "md", "mbbs"].contains(&suffix.as_str()) {
            value = parts[..parts.len() - 1].join(" ");
        }
    }
    value
        .chars()
        .flat_map(char::to_uppercase)
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn report_error(message: &str) -> laravel::Error {
    laravel::Error::new(502, std::io::Error::other(message.to_owned()))
}

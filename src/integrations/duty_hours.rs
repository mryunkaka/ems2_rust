use laravel::http::client::Client;
use laravel::time::{ExactDuration, ToSpan};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

const DUTY_HOURS_URL: &str = "https://medicalcenterime.my.id/api/duty-hours";

#[derive(Clone)]
pub struct DutyHoursApiConfig {
    pub key: Option<String>,
    pub timeout: ExactDuration,
}

impl DutyHoursApiConfig {
    pub fn configured() -> Self {
        let config = laravel::config();
        let section = config.section::<crate::config::services::DutyHoursApi>();
        Self {
            key: section.key.clone(),
            timeout: section.timeout,
        }
    }
}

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
}

pub async fn fetch(period: &str, start: &str, end: &str) -> laravel::Result<Report> {
    fetch_with_config(&DutyHoursApiConfig::configured(), period, start, end).await
}

pub async fn fetch_with_config(
    config: &DutyHoursApiConfig,
    period: &str,
    start: &str,
    end: &str,
) -> laravel::Result<Report> {
    let key = config
        .key
        .as_deref()
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .ok_or_else(|| report_error("API key laporan absensi belum dikonfigurasi di server."))?;
    let mut request = Client::for_provider()
        .timeout(config.timeout)
        .connect_timeout(10.seconds())
        .get(DUTY_HOURS_URL)
        .header("Accept", "application/json")
        .header("Cache-Control", "no-cache")
        .header("X-API-Key", key)
        .query([("period", period), ("per_page", "1000")]);
    if period == "custom_range" {
        request = request.query([("start_date", start), ("end_date", end)]);
    }
    let response = request
        .await
        .map_err(|_| report_error("Gagal mengambil data absensi dari Medical Center."))?
        .ensure_successful()
        .map_err(|_| report_error("Gagal mengambil data absensi dari Medical Center."))?;
    let payload = response
        .json::<ApiPayload>()
        .map_err(|_| report_error("Respons laporan absensi dari Medical Center tidak valid."))?;
    if !payload.success {
        return Err(report_error("Respons laporan absensi dari Medical Center tidak valid."));
    }

    let local = laravel::db::query!("SELECT id, full_name, citizen_id, position FROM user_rh WHERE COALESCE(NULLIF(LOWER(TRIM(unit_code)), ''), 'roxwood') = 'roxwood' AND TRIM(COALESCE(citizen_id, '')) <> ''")
        .select_as::<LocalStaff>().await?;
    let rows = map_rows(payload.data, local);
    Ok(Report {
        period: payload.period.unwrap_or_else(|| period.to_owned()),
        date_range: payload.date_range.unwrap_or_default(),
        summary: payload.summary.unwrap_or(Value::Null),
        rows,
    })
}

fn map_rows(remote_rows: Vec<ReportRow>, local: Vec<LocalStaff>) -> Vec<ReportRow> {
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
            .is_some_and(|hospital| hospital.trim().eq_ignore_ascii_case("roxwood"))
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
        if registered.is_none() && !conflict {
            let name_matches = staff_by_name.get(&name_key(row.name.as_deref().unwrap_or_default()));
            if let Some([staff]) = name_matches.map(Vec::as_slice) {
                registered = Some(staff.clone());
            } else if is_medical_position(row.role_name.as_deref()) {
                registered = Some(LocalStaff {
                    id: row.user_id.unwrap_or_default(),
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
    matches!(
        crate::http::handlers::auth::normalize_position(position).as_str(),
        "trainee" | "paramedic" | "perawat" | "co_ass" | "co_asst" | "general_practitioner" | "specialist"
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

#[cfg(test)]
mod tests {
    use super::{LocalStaff, ReportRow, is_medical_position, map_rows, name_key, normalize_id};

    #[test]
    fn normalizes_identity_keys_without_collapsing_distinct_names() {
        assert_eq!(normalize_id(" rh-01a "), "RH-01A");
        assert_eq!(name_key("RH - Jane Doe, S.Ked."), "JANE DOE");
        assert_eq!(name_key("rh- Jane Doe, A. Md. Kep."), "JANE DOE");
        assert_ne!(name_key("Jane Doe"), name_key("Jane Do"));
    }

    #[test]
    fn allows_only_medical_staff_positions() {
        assert!(is_medical_position(Some("Dokter Umum")));
        assert!(is_medical_position(Some("Co. Asst")));
        assert!(!is_medical_position(Some("Staff")));
    }

    #[test]
    fn maps_by_identity_or_unique_name_and_discards_foreign_and_conflicted_rows() {
        let local = vec![
            staff(1, "Alice Medis", "RH-01", "Paramedic"),
            staff(2, "Jane Doe", "RH-02", "Dokter Umum"),
            staff(3, "Alice Medis", "RH-03", "Paramedic"),
            staff(4, "Bukan Medis", "RH-04", "Finance"),
        ];
        let rows = map_rows(
            vec![
                remote("roxwood", "Remote label", "RH-01", "OTHER", 90, "doctor"),
                remote("roxwood", "Jane Doe, S.Ked.", "", "", 80, "unknown"),
                remote(
                    "roxwood",
                    "Ambiguous Alice",
                    "RH-01",
                    "RH-03",
                    70,
                    "general_practitioner",
                ),
                remote("alta", "Foreign", "RH-01", "", 60, "paramedic"),
                remote("roxwood", "Unregistered Doctor", "", "", 50, "Dokter Spesialis"),
                remote("roxwood", "Unregistered Staff", "", "", 40, "finance"),
            ],
            local,
        );
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].registered_staff.as_ref().unwrap().id, 1);
        assert_eq!(rows[1].registered_staff.as_ref().unwrap().id, 2);
        assert_eq!(
            rows[2].registered_staff.as_ref().unwrap().full_name,
            "Unregistered Doctor"
        );
        let serialized = serde_json::to_value(&rows[0]).unwrap();
        assert!(serialized.get("staff_id").is_none());
        assert!(serialized.get("user_id").is_none());
        assert!(serialized.get("hospital").is_none());
    }

    #[test]
    fn nullable_or_string_counters_match_legacy_integer_casts() {
        let null_counter: ReportRow = serde_json::from_value(serde_json::json!({
            "total_seconds": null,
            "total_sessions": "3",
            "hospital": "roxwood"
        }))
        .unwrap();
        assert_eq!(null_counter.total_seconds, 0);
        assert_eq!(null_counter.total_sessions, 3);
    }

    fn staff(id: i64, name: &str, citizen_id: &str, position: &str) -> LocalStaff {
        LocalStaff {
            id,
            full_name: name.to_owned(),
            citizen_id: Some(citizen_id.to_owned()),
            position: Some(position.to_owned()),
        }
    }

    fn remote(
        hospital: &str,
        name: &str,
        citizen_id: &str,
        staff_id: &str,
        total_seconds: i64,
        role_name: &str,
    ) -> ReportRow {
        ReportRow {
            name: Some(name.to_owned()),
            role: Some(role_name.to_owned()),
            role_name: Some(role_name.to_owned()),
            total_seconds,
            formatted_duty_time: Some("1 Jam".to_owned()),
            total_sessions: 1,
            last_duty_at: None,
            hospital: Some(hospital.to_owned()),
            citizen_id: (!citizen_id.is_empty()).then(|| citizen_id.to_owned()),
            staff_id: (!staff_id.is_empty()).then(|| staff_id.to_owned()),
            user_id: Some(99),
            registered_staff: None,
        }
    }
}

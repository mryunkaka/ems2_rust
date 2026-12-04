use laravel::http::client;
use laravel::time::{ExactDuration, ToSpan};
use serde_json::Value;
use std::collections::HashMap;
use std::collections::HashSet;
use std::io;
use url::Url;

mod normalize;
mod sync;
pub use normalize::{NormalizedRecord, normalize_record};
pub use sync::{ImportReport, import_records, record_fetch_failure};

#[derive(Clone, laravel::db::FromRow)]
struct LocalStaff {
    id: i64,
    full_name: String,
    citizen_id: Option<String>,
}

/// Resolve remote staff identities against Roxwood user_rh entries and enrich
/// normalized server-side values before a mirror writer stores them.
pub async fn resolve_local_staff_batch(records: &mut [NormalizedRecord]) -> laravel::Result<()> {
    let mut cache = HashMap::new();
    for record in records {
        resolve_one_record(record, &mut cache).await?;
    }
    Ok(())
}

async fn resolve_one_record(
    record: &mut NormalizedRecord,
    cache: &mut HashMap<(String, String), Option<LocalStaff>>,
) -> laravel::Result<()> {
    let mut team = record.remote_team.as_array().cloned().unwrap_or_default();
    let mut team_matches = Vec::with_capacity(team.len());
    for member in &mut team {
        let person_value = member.clone();
        let local = find_local_staff(&person_value, cache).await?;
        let (remote_name, _, _) = normalize::person_identifiers(&person_value);
        let mut member_object = member.as_object().cloned().unwrap_or_default();
        if !member.is_object() {
            member_object.insert("remote_name".to_owned(), Value::String(remote_name.clone()));
        }
        if let Some(local) = &local {
            member_object.insert("local_id".to_owned(), serde_json::json!(local.id));
            member_object.insert("local_name".to_owned(), Value::String(local.full_name.clone()));
            member_object.insert(
                "local_citizen_id".to_owned(),
                Value::String(local.citizen_id.clone().unwrap_or_default()),
            );
        } else {
            member_object.insert("local_id".to_owned(), Value::Null);
            member_object.insert("local_name".to_owned(), Value::String(String::new()));
            member_object.insert("unmapped".to_owned(), Value::Bool(true));
        }
        *member = Value::Object(member_object);
        team_matches.push((remote_name, local));
    }
    record.remote_team = Value::Array(team.clone());

    let dpjp_local = find_local_staff(&record.remote_dpjp, cache).await?;
    if let (Some(local), Some(object)) = (&dpjp_local, record.remote_dpjp.as_object_mut()) {
        object.insert("local_id".to_owned(), serde_json::json!(local.id));
        object.insert("local_name".to_owned(), Value::String(local.full_name.clone()));
        object.insert(
            "local_citizen_id".to_owned(),
            Value::String(local.citizen_id.clone().unwrap_or_default()),
        );
    }

    let mut assistant_values = record.remote_assistants.as_object().cloned().unwrap_or_default();
    let mut assistant_ids = Vec::new();
    for (_, assistant) in assistant_values.iter_mut() {
        let mut local = find_local_staff(assistant, cache).await?;
        let (remote_name, _, _) = normalize::person_identifiers(assistant);
        if local.is_none() && !remote_name.is_empty() {
            local = team_matches
                .iter()
                .find(|(team_name, _staff)| !team_name.is_empty() && team_name.eq_ignore_ascii_case(&remote_name))
                .and_then(|(_, staff)| staff.clone());
        }
        if let Some(local) = local {
            if local.id > 0 && !assistant_ids.contains(&local.id) {
                assistant_ids.push(local.id);
            }
            if let Some(object) = assistant.as_object_mut() {
                object.insert("local_id".to_owned(), serde_json::json!(local.id));
                object.insert("local_name".to_owned(), Value::String(local.full_name.clone()));
                object.insert(
                    "local_citizen_id".to_owned(),
                    Value::String(local.citizen_id.unwrap_or_default()),
                );
                object.remove("unmapped");
            }
        }
    }
    record.remote_assistants = Value::Object(assistant_values.clone());

    let mut creator_local = find_local_staff(&record.remote_creator, cache).await?;
    if creator_local.is_none() {
        creator_local = find_local_staff(&record.remote_first_responder, cache).await?;
    }
    set_column(&mut record.columns, "remote_team_json", Value::Array(team));
    set_column(&mut record.columns, "remote_dpjp_json", record.remote_dpjp.clone());
    set_column(
        &mut record.columns,
        "remote_assistants_json",
        Value::Object(assistant_values),
    );
    set_column(
        &mut record.columns,
        "doctor_id",
        dpjp_local
            .as_ref()
            .map(|staff| serde_json::json!(staff.id))
            .unwrap_or(Value::Null),
    );
    set_column(
        &mut record.columns,
        "assistant_id",
        assistant_ids
            .first()
            .map(|id| serde_json::json!(id))
            .unwrap_or(Value::Null),
    );
    set_column(
        &mut record.columns,
        "created_by",
        creator_local
            .map(|staff| serde_json::json!(staff.id))
            .unwrap_or(Value::Null),
    );
    set_column(
        &mut record.columns,
        "remote_local_assistant_ids",
        serde_json::json!(assistant_ids),
    );
    Ok(())
}

async fn find_local_staff(
    value: &Value,
    cache: &mut HashMap<(String, String), Option<LocalStaff>>,
) -> laravel::Result<Option<LocalStaff>> {
    let (_, citizen_id, staff_id) = normalize::person_identifiers(value);
    let mut ids = [citizen_id, staff_id]
        .into_iter()
        .map(|value| value.trim().to_ascii_uppercase())
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>();
    ids.sort();
    ids.dedup();
    if ids.is_empty() {
        return Ok(None);
    }
    let cache_key = (ids[0].clone(), ids.get(1).cloned().unwrap_or_default());
    if let Some(found) = cache.get(&cache_key) {
        return Ok(found.clone());
    }
    let id_a = ids.first().cloned().unwrap_or_default();
    let id_b = ids.get(1).cloned().unwrap_or_default();
    let rows = laravel::db::query!(
        "SELECT id, full_name, citizen_id FROM user_rh WHERE UPPER(TRIM(citizen_id)) IN ({id_a}, {id_b}) AND COALESCE(NULLIF(LOWER(TRIM(unit_code)), ''), 'roxwood') = 'roxwood'"
    )
    .select_as::<LocalStaff>()
    .await
    .map_err(|_| laravel::Error::new(500, io::Error::other("Medical Center staff lookup failed.")))?;
    let found = if rows.len() == 1 { rows.into_iter().next() } else { None };
    cache.insert(cache_key, found.clone());
    Ok(found)
}

fn set_column(columns: &mut serde_json::Map<String, Value>, key: &str, value: Value) {
    columns.insert(key.to_owned(), value);
}

#[derive(Clone)]
pub struct MedicalCenterApiConfig {
    pub url: String,
    pub key: Option<String>,
    pub timeout: ExactDuration,
    pub max_pages: u32,
}

impl MedicalCenterApiConfig {
    pub fn configured() -> Self {
        let configuration = laravel::config();
        let section = configuration.section::<crate::config::services::MedicalCenterApi>();
        Self {
            url: section.url.clone(),
            key: section.key.clone(),
            timeout: section.timeout,
            max_pages: section.max_pages,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FetchResult {
    pub records: Vec<Value>,
    pub pages: u32,
    pub last_page: u32,
}

pub async fn pull_snapshot() -> laravel::Result<ImportReport> {
    let report = laravel::cache::lock("medical-center:pull", 2.hours())?
        .get(pull_snapshot_unlocked)
        .await?;
    report.ok_or_else(|| laravel::Error::new(409, io::Error::other("Medical Center pull is already running.")))
}

async fn pull_snapshot_unlocked() -> laravel::Result<ImportReport> {
    let config = MedicalCenterApiConfig::configured();
    let fetched = match fetch_all(&config).await {
        Ok(fetched) => fetched,
        Err(_) => {
            record_fetch_failure(0, 0).await?;
            return Err(laravel::Error::new(
                502,
                io::Error::other("Medical Center pull failed; details redacted."),
            ));
        }
    };
    let normalized = fetched.records.iter().map(normalize_record).collect();
    import_records(fetched.pages, normalized).await
}

pub fn validate_endpoint(value: &str) -> laravel::Result<Url> {
    let url = Url::parse(value).map_err(|_| api_error("Medical Center API URL is invalid."))?;
    let valid_hospital = url
        .query_pairs()
        .any(|(key, value)| key == "hospital" && value == "roxwood");
    if url.scheme() != "https"
        || url.host_str() != Some("medicalcenterime.my.id")
        || url.path() != "/api/rekam-medis"
        || url.port_or_known_default() != Some(443)
        || !url.username().is_empty()
        || url.password().is_some()
        || !valid_hospital
    {
        return Err(api_error(
            "Medical Center API must use its HTTPS Roxwood records endpoint.",
        ));
    }
    Ok(url)
}

pub async fn fetch_all(config: &MedicalCenterApiConfig) -> laravel::Result<FetchResult> {
    let base_url = validate_endpoint(&config.url)?;
    let api_key = config
        .key
        .as_deref()
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .ok_or_else(|| api_error("Medical Center API key is not configured."))?;
    let max_pages = config.max_pages.max(1);
    let mut records = Vec::new();
    let mut seen_ids = HashSet::new();
    let mut page = 1u32;
    let mut pages = 0u32;

    let last_page = loop {
        let mut request_url = base_url.clone();
        if page > 1 {
            request_url.query_pairs_mut().append_pair("page", &page.to_string());
        }
        let request = client::get(request_url.as_str())
            .header("Accept", "application/json")
            .header("X-API-Key", api_key)
            .timeout(config.timeout);
        let response = request
            .await
            .map_err(|_| api_error("Medical Center API request failed."))?
            .ensure_successful()
            .map_err(|_| api_error("Medical Center API returned an unsuccessful status."))?;
        let payload = response
            .json::<Value>()
            .map_err(|_| api_error("Medical Center API response is not valid JSON."))?;
        let Some(data) = payload.get("data").and_then(Value::as_array) else {
            return Err(api_error("Medical Center API response does not match its contract."));
        };
        if payload.get("success").and_then(Value::as_bool) != Some(true) {
            return Err(api_error("Medical Center API response does not indicate success."));
        }

        pages += 1;
        let meta = payload.get("meta").and_then(Value::as_object);
        let last_page = meta
            .and_then(|meta| meta.get("last_page"))
            .and_then(Value::as_u64)
            .and_then(|value| u32::try_from(value).ok())
            .unwrap_or(page)
            .max(1);

        for record in data {
            if !record.is_object()
                || record
                    .get("hospital")
                    .and_then(Value::as_str)
                    .is_none_or(|hospital| !hospital.trim().eq_ignore_ascii_case("roxwood"))
            {
                continue;
            }
            let Some(id) = record.get("id").map(value_as_string).filter(|id| !id.is_empty()) else {
                continue;
            };
            if seen_ids.insert(id) {
                records.push(record.clone());
            }
        }

        if page >= last_page {
            break last_page;
        }
        if pages >= max_pages {
            return Err(api_error(
                "Medical Center API pagination exceeded its configured limit.",
            ));
        }
        page += 1;
    };
    Ok(FetchResult {
        records,
        pages,
        last_page,
    })
}

pub fn remote_detail_url(remote_id: &str) -> Option<String> {
    if remote_id.is_empty()
        || !remote_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    {
        return None;
    }
    Some(format!("https://medicalcenterime.my.id/staff/operations/{remote_id}"))
}

fn value_as_string(value: &Value) -> String {
    match value {
        Value::String(value) => value.trim().to_owned(),
        Value::Number(value) => value.to_string(),
        _ => String::new(),
    }
}

fn api_error(message: &'static str) -> laravel::Error {
    laravel::Error::new(502, io::Error::other(message))
}

#[cfg(test)]
mod tests {
    use super::{remote_detail_url, validate_endpoint};

    #[test]
    fn only_accepts_the_fixed_https_roxwood_endpoint() {
        assert!(validate_endpoint("https://medicalcenterime.my.id/api/rekam-medis?hospital=roxwood").is_ok());
        assert!(validate_endpoint("http://medicalcenterime.my.id/api/rekam-medis?hospital=roxwood").is_err());
        assert!(validate_endpoint("https://example.test/api/rekam-medis?hospital=roxwood").is_err());
        assert!(validate_endpoint("https://medicalcenterime.my.id/api/rekam-medis?hospital=alta").is_err());
        assert!(validate_endpoint("https://user@medicalcenterime.my.id/api/rekam-medis?hospital=roxwood").is_err());
    }

    #[test]
    fn detail_links_only_accept_safe_remote_ids() {
        assert_eq!(
            remote_detail_url("ID_123-x").as_deref(),
            Some("https://medicalcenterime.my.id/staff/operations/ID_123-x")
        );
        assert!(remote_detail_url("../private").is_none());
        assert!(remote_detail_url("").is_none());
    }
}

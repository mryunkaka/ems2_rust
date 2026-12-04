use laravel::http::client;
use laravel::time::ExactDuration;
use serde_json::Value;
use std::collections::HashSet;
use std::io;
use url::Url;

mod normalize;
pub use normalize::{NormalizedRecord, normalize_record};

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

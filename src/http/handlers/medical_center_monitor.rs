use laravel::OrAbort;
use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use serde::Serialize;

use crate::models::UserRh;

async fn can_monitor(user: &UserRh) -> laravel::Result<bool> {
    if user.is_programmer_roxwood() {
        return Ok(true);
    }
    let row = db::query!("SELECT division FROM user_rh WHERE id={user.id}::bigint")
        .select_one()
        .await?;
    let division = row
        .and_then(|row| row.try_get::<Option<String>>("division").ok().flatten())
        .unwrap_or_default();
    Ok(super::organization_structure::division(&division) == "Executive")
}

#[derive(Serialize)]
struct SyncRun {
    status: String,
    started: String,
    finished: String,
    pages: i64,
    received: i64,
    stored: i64,
    skipped: i64,
    has_error: bool,
}

#[derive(Serialize)]
struct CacheCounts {
    synced: i64,
    needs_review: i64,
    stale: i64,
    failed: i64,
}

pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    if !can_monitor(&user).await? {
        laravel::abort!(403);
    }
    let unit = crate::http::unit_scope::hospital();
    let counts = db::query!(
        r#"SELECT
      count(*) FILTER (WHERE sync_state='synced') AS synced,
      count(*) FILTER (WHERE sync_state='needs_review') AS needs_review,
      count(*) FILTER (WHERE sync_state='stale') AS stale
      FROM medical_record_integrations WHERE provider='medical_center' AND lower(hospital_code)=lower({unit})"#
    )
    .select_one()
    .await?
    .or_abort(500)?;
    let latest = db::query!(
        r#"SELECT status,started_at::text AS started,finished_at::text AS finished,
      pages_fetched,records_received,records_stored,records_skipped,error_message IS NOT NULL AS has_error
      FROM medical_record_api_sync_runs WHERE provider='medical_center' AND lower(hospital_code)=lower({unit})
      ORDER BY id DESC LIMIT 1"#
    )
    .select_one()
    .await?
    .map(|r| -> laravel::Result<SyncRun> {
        Ok(SyncRun {
            status: r.try_get("status")?,
            started: r.try_get("started")?,
            finished: r.try_get("finished")?,
            pages: r.try_get("pages_fetched")?,
            received: r.try_get("records_received")?,
            stored: r.try_get("records_stored")?,
            skipped: r.try_get("records_skipped")?,
            has_error: r.try_get("has_error")?,
        })
    })
    .transpose()?;
    let counts = CacheCounts {
        synced: counts.try_get("synced")?,
        needs_review: counts.try_get("needs_review")?,
        stale: counts.try_get("stale")?,
        failed: i64::from(latest.as_ref().is_some_and(|run| run.status == "failed")),
    };
    Ok(inertia::render(
        "MedicalCenterMonitor",
        props! { counts, latest, unit, configured => endpoint().is_some() },
    ))
}

use laravel::http::client;
use laravel::prelude::Redirect;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

static PULLING: AtomicBool = AtomicBool::new(false);

pub(super) fn configured() -> bool {
    endpoint().is_some()
}

pub(super) async fn probe(key: &str) -> bool {
    let Some(base) = endpoint_url() else { return false };
    let unit = crate::http::unit_scope::hospital();
    let Ok(Ok(data)) = tokio::time::timeout(Duration::from_secs(20), fetch_page(&base, key, unit, 1)).await else {
        return false;
    };
    data.get("success").and_then(Value::as_bool) != Some(false)
        && page_data(&data).is_some_and(|(rows, _)| rows.iter().all(|row| record(row, unit).is_some()))
}

fn endpoint() -> Option<(String, String)> {
    Some((endpoint_url()?, super::api_controls::credential("records")?))
}

fn endpoint_url() -> Option<String> {
    let raw = std::env::var("EMS_MEDICAL_CENTER_URL").ok()?;

    let url = url::Url::parse(&raw).ok()?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return None;
    }
    Some(raw)
}

struct RemoteRecord {
    id: String,
    patient: Option<String>,
    event: Option<String>,
    created: Option<String>,
    updated: Option<String>,
    payload: String,
    hash: String,
}
fn timestamp(value: Option<&Value>) -> Option<String> {
    let s = value?.as_str()?;
    if let Ok(t) = chrono::DateTime::parse_from_rfc3339(s) {
        return Some(
            t.with_timezone(&chrono::FixedOffset::east_opt(7 * 3600)?)
                .naive_local()
                .format("%Y-%m-%d %H:%M:%S")
                .to_string(),
        );
    }
    for format in ["%Y-%m-%d %H:%M:%S", "%Y-%m-%dT%H:%M:%S", "%Y-%m-%d"] {
        if let Ok(t) = chrono::NaiveDateTime::parse_from_str(s, format) {
            return Some(t.format("%Y-%m-%d %H:%M:%S").to_string());
        }
        if let Ok(t) = chrono::NaiveDate::parse_from_str(s, format) {
            return t
                .and_hms_opt(0, 0, 0)
                .map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string());
        }
    }
    None
}
fn record(value: &Value, unit: &str) -> Option<RemoteRecord> {
    let id = value.get("id")?;
    let id = match id {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    if id.is_empty() || id.len() > 100 {
        return None;
    }
    if unit == "alta" && value.get("hospital").and_then(Value::as_str).is_none() {
        return None;
    }
    if let Some(hospital) = value.get("hospital").and_then(Value::as_str) {
        if !hospital.eq_ignore_ascii_case(unit) {
            return None;
        }
    }
    let patient = value
        .get("nama_pasien")
        .and_then(Value::as_str)
        .map(|s| s.chars().take(255).collect());
    let payload = serde_json::to_string(value).ok()?;
    let hash = Sha256::digest(payload.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Some(RemoteRecord {
        id,
        patient,
        event: timestamp(value.get("tanggal_waktu")),
        created: timestamp(value.get("created_at")),
        updated: timestamp(value.get("updated_at")),
        payload,
        hash,
    })
}
fn page_data(value: &Value) -> Option<(&Vec<Value>, Option<u64>)> {
    if let Some(rows) = value.as_array() {
        return Some((rows, None));
    }
    let rows = value.get("data").or_else(|| value.get("records"))?.as_array()?;
    let last = value
        .pointer("/meta/last_page")
        .or_else(|| value.pointer("/pagination/total_pages"))
        .or_else(|| value.get("last_page"))
        .and_then(Value::as_u64);
    Some((rows, last))
}

#[derive(serde::Deserialize, serde::Serialize)]
pub struct CachedRecord {
    pub payload: Value,
    pub record_code: String,
    pub patient_name: String,
    pub event: Option<String>,
    pub created: Option<String>,
    pub updated: Option<String>,
    #[serde(flatten)]
    pub fields: serde_json::Map<String, Value>,
}

pub async fn import_cached_records(
    records: Vec<CachedRecord>,
    apply: bool,
    complete: bool,
) -> laravel::Result<(usize, usize, usize, usize)> {
    let mut seen = std::collections::HashSet::new();
    let mut valid = Vec::new();
    let mut skipped = 0;
    for cached in records {
        let Some(r) = record(&cached.payload, "roxwood") else {
            skipped += 1;
            continue;
        };
        if cached.record_code.trim().is_empty()
            || cached.record_code.chars().count() > 100
            || r.patient.as_deref() != Some(cached.patient_name.as_str())
            || !seen.insert(r.id.clone())
        {
            skipped += 1;
            continue;
        }
        valid.push((r.id, cached));
    }
    if complete && (valid.is_empty() || skipped != 0) {
        return Err(laravel::Error::from(std::io::Error::other(
            "Cache lengkap kosong atau tidak valid. Tidak ada perubahan.",
        )));
    }
    let received = valid.len() as i64;
    let ids =
        serde_json::to_string(&seen).map_err(|_| laravel::Error::from(std::io::Error::other("Cache tidak valid.")))?;
    db::transaction(async |tx| {
        db::query!(tx, "SELECT pg_advisory_xact_lock(875321907, 2)").statement().await?;
        let mut missing = 0;
        let mut inserted = 0;
        for (id, cached) in valid {
            let exists = db::query!(tx, "SELECT remote_record_id FROM medical_center_source_cache WHERE hospital_code='roxwood' AND remote_record_id={id}")
                .select_one().await?.is_some();
            if !exists { missing += 1; }
            if !apply { continue; }
            let data = serde_json::to_string(&cached)
                .map_err(|_| laravel::Error::from(std::io::Error::other("Cache tidak valid.")))?;
            db::query!(tx, "INSERT INTO medical_center_source_cache (hospital_code,remote_record_id,record_code,patient_name,event_at,data,is_current) VALUES ('roxwood',{id},{cached.record_code},{cached.patient_name},CAST({cached.event} AS timestamp),{data}::jsonb,true) ON CONFLICT (hospital_code,remote_record_id) DO UPDATE SET record_code=EXCLUDED.record_code,patient_name=EXCLUDED.patient_name,event_at=EXCLUDED.event_at,data=EXCLUDED.data,is_current=true,captured_at=CURRENT_TIMESTAMP WHERE medical_center_source_cache.data IS DISTINCT FROM EXCLUDED.data OR NOT medical_center_source_cache.is_current")
                .statement().await?;
            if !exists { inserted += 1; }
        }
        let retired = if apply && complete {
            db::query!(tx, "UPDATE medical_center_source_cache SET is_current=false WHERE hospital_code='roxwood' AND is_current AND remote_record_id NOT IN (SELECT jsonb_array_elements_text({ids}::jsonb)) RETURNING remote_record_id")
                .select().await?.len()
        } else { 0 };
        if apply && complete {
            db::query!(tx, "INSERT INTO medical_record_api_sync_runs (provider,hospital_code,status,pages_fetched,records_received,records_stored,records_skipped,started_at,finished_at) VALUES ('ems2_cache','roxwood','synced',1,{received},{received},0,CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')")
                .statement().await?;
        }
        Ok((missing, inserted, skipped, retired))
    }).await
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyPull {
    #[validate(required, one_of("manual_pull"))]
    action: String,
}

pub async fn legacy_pull(
    user: Authenticated<UserRh>,
    laravel::prelude::Valid(form): laravel::prelude::Valid<LegacyPull>,
) -> laravel::Result<Redirect> {
    if form.action != "manual_pull" {
        laravel::abort!(400);
    }
    pull(user).await
}

pub async fn pull(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Redirect> {
    if !can_monitor(&user).await? {
        laravel::abort!(403);
    }
    let status = pull_unit(crate::http::unit_scope::hospital()).await?;
    Ok(Redirect::to("/dashboard/medical-center-monitoring").with(
        "status",
        match status {
            "synced" => "Sinkronisasi Medical Center selesai.",
            "busy" => "Sinkronisasi Medical Center sedang berjalan.",
            "disabled" => "Integrasi Medical Center belum dikonfigurasi atau dinonaktifkan.",
            _ => "Sinkronisasi belum selesai. Periksa riwayat.",
        },
    ))
}

pub async fn pull_unit(unit: &str) -> laravel::Result<&'static str> {
    if unit != crate::http::unit_scope::hospital() {
        return Ok("disabled");
    }
    let Some((base, token)) = endpoint() else {
        return Ok("disabled");
    };
    let enabled=db::query!("SELECT COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='all_external_apis'),1)=1 AND COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='medical_center'),1)=1 AS enabled")
        .select_one().await?.unwrap().try_get::<bool>("enabled")?;
    if !enabled {
        return Ok("disabled");
    }
    if PULLING
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Ok("busy");
    }
    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            PULLING.store(false, Ordering::Release);
        }
    }
    let _guard = Guard;
    db::transaction(async |tx| {
        // Remote pagination can take minutes. Never share the AI queue admission lock.
        let locked: bool = db::query!(tx, "SELECT pg_try_advisory_xact_lock(875321907, 1) AS locked")
            .select_one()
            .await?
            .unwrap()
            .try_get("locked")?;
        if !locked {
            return Ok("busy");
        }
        pull_records(unit, &base, &token).await
    })
    .await
}

async fn fetch_page(base: &str, token: &str, unit: &str, page: u64) -> Result<Value, &'static str> {
    let page = page.to_string();
    for attempt in 0..4 {
        let mut delay = Duration::from_secs(1 << attempt);
        let response = client::get(base)
            .header("X-API-Key", token)
            .header("Accept", "application/json")
            .user_agent("EMS2-Rust/1.0")
            .configure_transport(|transport| transport.redirect(client::reqwest::redirect::Policy::none()))
            .timeout(Duration::from_secs(45))
            .query(&[("hospital", unit), ("page", &page)])
            .await;
        match response {
            Ok(response) if response.status().is_success() => {
                return response
                    .json()
                    .map_err(|_| "Respons Medical Center bukan JSON yang valid.");
            }
            Ok(response) => match response.status().as_u16() {
                401 | 403 => return Err("Medical Center menolak kredensial API."),
                429 if attempt == 3 => return Err("Batas permintaan Medical Center tercapai."),
                429 => {
                    let retry_after = response
                        .headers()
                        .get("retry-after")
                        .and_then(|v| v.to_str().ok())
                        .and_then(|v| v.parse::<u64>().ok())
                        .unwrap_or(60);
                    delay = Duration::from_secs(retry_after.clamp(1, 120));
                }
                500..=599 => {}
                _ => return Err("Medical Center mengembalikan status HTTP gagal."),
            },
            Err(_) => {}
        }
        if attempt < 3 {
            tokio::time::sleep(delay).await;
        }
    }
    Err("Koneksi Medical Center gagal atau melewati batas waktu.")
}

async fn pull_records(unit: &str, base: &str, token: &str) -> laravel::Result<&'static str> {
    let mut pages: i64 = 0;
    let mut received: i64 = 0;
    let mut stored: i64 = 0;
    let mut skipped: i64 = 0;
    let mut error: Option<&str> = None;
    let mut seen = std::collections::HashSet::new();
    let mut records = Vec::new();
    let started = chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now())
        .with_timezone(&chrono::FixedOffset::east_opt(7 * 3600).unwrap())
        .naive_local()
        .format("%Y-%m-%d %H:%M:%S")
        .to_string();
    let mut page = 1u64;
    let mut expected_total = None;
    let mut expected_last = None;
    loop {
        let data = match fetch_page(base, token, unit, page).await {
            Ok(data) => data,
            Err(message) => {
                error = Some(message);
                break;
            }
        };
        if data.get("success").and_then(Value::as_bool) == Some(false)
            || data
                .pointer("/meta/current_page")
                .and_then(Value::as_u64)
                .is_some_and(|n| n != page)
        {
            error = Some("Metadata halaman Medical Center tidak valid.");
            break;
        }
        let Some((rows, last)) = page_data(&data) else {
            error = Some("Format respons provider tidak dikenali.");
            break;
        };
        let total = data.pointer("/meta/total").and_then(Value::as_u64);
        if (page > 1 && (total != expected_total || last != expected_last)) || last.is_some_and(|n| n < page || n > 50)
        {
            error = Some("Pagination Medical Center berubah atau melebihi batas.");
            break;
        }
        expected_total = total;
        expected_last = last;
        pages += 1;
        received += rows.len() as i64;
        records.extend(rows.iter().cloned());
        if last.unwrap_or(1) <= page {
            if expected_total.is_some_and(|n| n != received as u64) {
                error = Some("Jumlah rekam Medical Center tidak lengkap.");
            }
            break;
        }
        if page >= 50 {
            error = Some("Batas 50 halaman tercapai.");
            break;
        }
        page += 1;
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    if error.is_none() && records.is_empty() {
        error = Some("Respons Medical Center kosong.");
    }
    if error.is_none() {
        for value in &records {
            let Some(r) = record(value, unit) else {
                skipped += 1;
                continue;
            };
            if !seen.insert(r.id.clone()) {
                skipped += 1;
                continue;
            }
            let newer_mirror = db::query!(
                "SELECT id FROM medical_records
                WHERE source_provider='medical_center' AND source_hospital={unit} AND remote_record_id={r.id}
                AND remote_updated_at IS NOT NULL
                AND (CAST({r.updated} AS timestamp) IS NULL OR remote_updated_at > CAST({r.updated} AS timestamp))"
            )
            .select_one()
            .await?
            .is_some();
            if newer_mirror {
                skipped += 1;
                continue;
            }
            let accepted = db::query!("INSERT INTO medical_record_integrations (provider,hospital_code,remote_record_id,remote_event_at,remote_created_at,remote_updated_at,patient_name,record_payload_json,payload_hash,sync_state,last_pulled_at) VALUES ('medical_center',{unit},{r.id},CAST({r.event} AS timestamp),CAST({r.created} AS timestamp),CAST({r.updated} AS timestamp),{r.patient},{r.payload},{r.hash},'synced',CURRENT_TIMESTAMP) ON CONFLICT (provider,hospital_code,remote_record_id) DO UPDATE SET remote_event_at=EXCLUDED.remote_event_at,remote_created_at=EXCLUDED.remote_created_at,remote_updated_at=EXCLUDED.remote_updated_at,patient_name=EXCLUDED.patient_name,record_payload_json=EXCLUDED.record_payload_json,payload_hash=EXCLUDED.payload_hash,sync_state='synced',last_pulled_at=CURRENT_TIMESTAMP,last_error=NULL
                WHERE medical_record_integrations.remote_updated_at IS NULL
                   OR (EXCLUDED.remote_updated_at IS NOT NULL
                       AND medical_record_integrations.remote_updated_at <= EXCLUDED.remote_updated_at)
                RETURNING id")
                .select_one().await?;
            if accepted.is_none() {
                skipped += 1;
                continue;
            }
            match serde_json::from_str::<Value>(&r.payload) {
                Ok(value) => {
                    if !crate::actions::medical_center::sync_mirror(
                        &value,
                        unit,
                        r.event.as_deref(),
                        r.created.as_deref(),
                        r.updated.as_deref(),
                        false,
                    )
                    .await?
                    {
                        skipped += 1;
                    }
                }
                Err(_) => {
                    skipped += 1;
                }
            }
            stored += 1;
        }
    }
    if error.is_none() && skipped == 0 && !seen.is_empty() {
        let ids = serde_json::to_string(&seen).unwrap_or_default();
        db::query!("UPDATE medical_record_integrations SET sync_state='stale',last_error='Tidak ditemukan pada penarikan terakhir.' WHERE provider='medical_center' AND lower(hospital_code)=lower({unit}) AND remote_record_id NOT IN (SELECT jsonb_array_elements_text({ids}::jsonb))")
            .statement().await?;
        db::query!("UPDATE medical_records SET remote_sync_state='stale',remote_last_error='Tidak ditemukan pada penarikan terakhir.' WHERE source_provider='medical_center' AND lower(source_hospital)=lower({unit}) AND remote_record_id NOT IN (SELECT jsonb_array_elements_text({ids}::jsonb))")
            .statement().await?;
    }
    let status = if error.is_some() {
        if stored > 0 { "needs_review" } else { "failed" }
    } else if skipped > 0 {
        "needs_review"
    } else {
        "synced"
    };
    db::query!("INSERT INTO medical_record_api_sync_runs (provider,hospital_code,status,pages_fetched,records_received,records_stored,records_skipped,error_message,started_at,finished_at) VALUES ('medical_center',{unit},{status},{pages},{received},{stored},{skipped},{error},CAST({started} AS timestamp),CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')").statement().await?;
    Ok(status)
}

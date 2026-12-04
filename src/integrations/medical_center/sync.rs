use super::{NormalizedRecord, resolve_local_staff_batch};
use laravel::db::{self, sqlx::AssertSqlSafe};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::HashSet;

const PROVIDER: &str = "medical_center";
const HOSPITAL: &str = "roxwood";
const SAFE_FAILURE: &str = "Medical Center pull failed; details redacted.";
const MIRROR_COLUMNS: &[&str] = &[
    "source_provider",
    "source_hospital",
    "remote_record_id",
    "remote_record_url",
    "remote_event_at",
    "remote_created_at",
    "remote_updated_at",
    "remote_sync_state",
    "remote_last_pulled_at",
    "remote_last_error",
    "remote_payload_json",
    "remote_medical_details_json",
    "remote_team_json",
    "remote_dpjp_json",
    "remote_assistants_json",
    "remote_photos_json",
    "record_code",
    "patient_name",
    "patient_citizen_id",
    "patient_occupation",
    "patient_dob",
    "patient_phone",
    "patient_gender",
    "patient_blood_type",
    "remote_record_number",
    "patient_address",
    "patient_status",
    "remote_location",
    "remote_diagnosis",
    "remote_anamnesis",
    "remote_past_medical_history",
    "remote_family_history",
    "remote_allergy_history",
    "remote_medication_history",
    "remote_general_condition",
    "remote_gcs",
    "remote_blood_pressure",
    "remote_pulse",
    "remote_respiratory_rate",
    "remote_temperature",
    "remote_oxygen_saturation",
    "remote_operation_name",
    "remote_operation_start_at",
    "remote_operation_end_at",
    "remote_operation_steps",
    "remote_operation_result",
    "remote_anesthesia_type",
    "remote_anesthesia_officer",
    "remote_preop_medications",
    "remote_postop_medications",
    "remote_laboratory_result",
    "remote_radiology_result",
    "remote_postop_advice",
    "remote_aldrete",
    "ktp_file_path",
    "mri_file_path",
    "visum_letter_file_path",
    "medical_result_html",
    "doctor_id",
    "assistant_id",
    "operasi_type",
    "jenis_operasi",
    "created_by",
    "created_at",
    "updated_at",
];

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ImportReport {
    pub status: String,
    pub pages_fetched: u32,
    pub records_received: u32,
    pub records_stored: u32,
    pub records_skipped: u32,
    pub records_deleted: u32,
}

#[derive(Clone, laravel::db::FromRow)]
struct ExistingMirror {
    id: i64,
}

#[derive(Clone, laravel::db::FromRow)]
struct MissingMirror {
    id: i64,
    remote_record_id: String,
}

/// Store one fully fetched upstream snapshot. All mirror changes, including
/// delete-missing, share one database transaction. The caller must only pass a
/// FetchResult returned after every upstream page has been validated.
pub async fn import_records(pages_fetched: u32, mut records: Vec<NormalizedRecord>) -> laravel::Result<ImportReport> {
    let started_at = jakarta_now();
    let records_received = u32::try_from(records.len()).unwrap_or(u32::MAX);
    let mut seen = HashSet::new();
    let before = records.len();
    records.retain(|record| !record.remote_id.trim().is_empty() && seen.insert(record.remote_id.trim().to_owned()));
    let mut report = ImportReport {
        status: "synced".to_owned(),
        pages_fetched,
        records_received,
        records_stored: 0,
        records_skipped: u32::try_from(before.saturating_sub(records.len())).unwrap_or(u32::MAX),
        records_deleted: 0,
    };

    let failure_stage = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(0));
    let result = async {
        resolve_local_staff_batch(&mut records).await?;
        let now = jakarta_now();
        let connection = db::default_connection()?;
        failure_stage.store(1, std::sync::atomic::Ordering::Relaxed);
        let transaction_stage = failure_stage.clone();
        connection
            .transaction(async |tx| {
                transaction_stage.store(2, std::sync::atomic::Ordering::Relaxed);
                ensure_tables(tx).await?;
                for record in &records {
                    transaction_stage.store(3, std::sync::atomic::Ordering::Relaxed);
                    if import_one(tx, record, &now).await? {
                        report.records_stored = report.records_stored.saturating_add(1);
                    } else {
                        report.records_skipped = report.records_skipped.saturating_add(1);
                    }
                    if record.columns.get("remote_sync_state").and_then(Value::as_str) == Some("needs_review") {
                        report.status = "needs_review".to_owned();
                    }
                }
                transaction_stage.store(4, std::sync::atomic::Ordering::Relaxed);
                report.records_deleted = delete_missing(tx, &seen).await?;
                transaction_stage.store(5, std::sync::atomic::Ordering::Relaxed);
                write_sync_run_in_transaction(tx, &report, &started_at, &jakarta_now()).await?;
                Ok(())
            })
            .await?;
        Ok::<(), laravel::Error>(())
    }
    .await;

    if result.is_err() {
        report.status = "failed".to_owned();
        report.records_stored = 0;
        report.records_deleted = 0;
        mark_stale().await;
        write_sync_run(&report, Some(SAFE_FAILURE), &started_at, &jakarta_now()).await?;
        return Err(laravel::Error::new(
            500,
            std::io::Error::other(format!(
                "Medical Center {} failed; details redacted.",
                match failure_stage.load(std::sync::atomic::Ordering::Relaxed) {
                    0 => "staff resolution",
                    1 => "transactional database import",
                    2 => "cache table check",
                    3 => "record upsert",
                    4 => "delete-missing cleanup",
                    5 => "sync-run audit",
                    _ => "unknown import phase",
                }
            )),
        ));
    }
    Ok(report)
}

/// Record an upstream failure without attempting delete-missing. Upstream
/// response details are intentionally excluded from the audit row.
pub async fn record_fetch_failure(pages_fetched: u32, records_received: u32) -> laravel::Result<()> {
    let started_at = jakarta_now();
    mark_stale().await;
    let report = ImportReport {
        status: "failed".to_owned(),
        pages_fetched,
        records_received,
        records_stored: 0,
        records_skipped: 0,
        records_deleted: 0,
    };
    write_sync_run(&report, Some(SAFE_FAILURE), &started_at, &jakarta_now()).await
}

async fn ensure_tables(tx: &mut laravel::db::AnyTransaction<'_>) -> laravel::Result<()> {
    let count: i64 = db::query!(
        tx,
        "SELECT COUNT(*) AS total FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name IN ('medical_record_integrations', 'medical_records', 'medical_record_api_sync_runs', 'medical_record_assistants')"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    if count != 4 {
        return Err(laravel::Error::new(
            500,
            std::io::Error::other("Medical Center cache tables are unavailable."),
        ));
    }
    Ok(())
}

async fn import_one(
    tx: &mut laravel::db::AnyTransaction<'_>,
    record: &NormalizedRecord,
    now: &str,
) -> laravel::Result<bool> {
    let id = record.remote_id.trim();
    let payload = serde_json::to_string(&record.remote_payload)
        .map_err(|_| laravel::Error::new(500, std::io::Error::other("Medical Center payload encoding failed.")))?;
    let payload_hash = hex_sha256(payload.as_bytes());
    let event_at = column_text(&record.columns, "remote_event_at");
    let created_at = column_text(&record.columns, "remote_created_at");
    let updated_at = column_text(&record.columns, "remote_updated_at");
    let patient_name = column_text(&record.columns, "patient_name");
    let state = column_text(&record.columns, "remote_sync_state").unwrap_or_else(|| "needs_review".to_owned());
    let error_text = column_text(&record.columns, "remote_last_error");

    let integration_exists = db::query!(
        tx,
        "SELECT id FROM medical_record_integrations WHERE provider = {PROVIDER} AND hospital_code = {HOSPITAL} AND remote_record_id = {id} LIMIT 1"
    )
    .select_one_as::<ExistingMirror>()
    .await?
    .is_some();
    let payload_value = Value::String(payload.clone());
    if integration_exists {
        db::query!(
            tx,
            "UPDATE medical_record_integrations SET remote_event_at = {event_at}, remote_created_at = {created_at}, remote_updated_at = {updated_at}, patient_name = {patient_name}, record_payload_json = {payload_value}, payload_hash = {payload_hash}, sync_state = {state}, last_pulled_at = {now}, last_error = {error_text} WHERE provider = {PROVIDER} AND hospital_code = {HOSPITAL} AND remote_record_id = {id}"
        ).update().await?;
    } else {
        db::query!(
            tx,
            "INSERT INTO medical_record_integrations (provider, hospital_code, remote_record_id, remote_event_at, remote_created_at, remote_updated_at, patient_name, record_payload_json, payload_hash, sync_state, last_pulled_at, last_error) VALUES ({PROVIDER}, {HOSPITAL}, {id}, {event_at}, {created_at}, {updated_at}, {patient_name}, {payload_value}, {payload_hash}, {state}, {now}, {error_text})"
        ).insert().await?;
    }

    let mirror = db::query!(
        tx,
        "SELECT id FROM medical_records WHERE source_provider = {PROVIDER} AND source_hospital = {HOSPITAL} AND remote_record_id = {id} LIMIT 1"
    )
    .select_one_as::<ExistingMirror>()
    .await?;
    if mirror.is_none()
        && patient_name.as_deref().is_some_and(|name| !name.is_empty())
        && let Some(event_at) = event_at.as_deref()
    {
        let operation_type = column_text(&record.columns, "operasi_type").unwrap_or_else(|| "minor".to_owned());
        let duplicate = db::query!(
            tx,
            "SELECT id FROM medical_records WHERE source_provider = {PROVIDER} AND source_hospital = {HOSPITAL} AND patient_name = {patient_name} AND operasi_type = {operation_type} AND remote_event_at = {event_at} ORDER BY id ASC LIMIT 1"
        ).select_one_as::<ExistingMirror>().await?.is_some();
        if duplicate {
            return Ok(false);
        }
    }

    let mut values = Vec::with_capacity(MIRROR_COLUMNS.len());
    for column in MIRROR_COLUMNS {
        let value = match *column {
            "remote_last_pulled_at" | "updated_at" => Value::String(now.to_owned()),
            "remote_last_error" => record.columns.get("remote_last_error").cloned().unwrap_or(Value::Null),
            "created_at" => event_at
                .as_deref()
                .map(|value| Value::String(value.to_owned()))
                .unwrap_or_else(|| Value::String(now.to_owned())),
            "remote_payload_json" => Value::String(payload.clone()),
            "medical_result_html" => record
                .columns
                .get(*column)
                .cloned()
                .filter(|value| value.as_str().is_some_and(|text| !text.is_empty()))
                .unwrap_or_else(|| Value::String("<p>-</p>".to_owned())),
            _ => record.columns.get(*column).cloned().unwrap_or(Value::Null),
        };
        values.push(value);
    }
    if let Some(mirror) = mirror {
        let update_columns = MIRROR_COLUMNS
            .iter()
            .copied()
            .filter(|column| {
                !matches!(
                    *column,
                    "source_provider" | "source_hospital" | "remote_record_id" | "created_at"
                )
            })
            .collect::<Vec<_>>();
        let sql = format!(
            "UPDATE medical_records SET {} WHERE id = ?",
            update_columns
                .iter()
                .map(|column| format!("`{column}` = ?"))
                .collect::<Vec<_>>()
                .join(", ")
        );
        let update_values = update_columns
            .iter()
            .map(|column| {
                values[MIRROR_COLUMNS
                    .iter()
                    .position(|candidate| candidate == column)
                    .unwrap_or_default()]
                .clone()
            })
            .chain(std::iter::once(serde_json::json!(mirror.id)))
            .collect::<Vec<_>>();
        execute_dynamic(tx, sql, &update_values, true).await?;
    } else {
        let sql = format!(
            "INSERT INTO medical_records ({}) VALUES ({})",
            MIRROR_COLUMNS
                .iter()
                .map(|column| format!("`{column}`"))
                .collect::<Vec<_>>()
                .join(", "),
            vec!["?"; MIRROR_COLUMNS.len()].join(", ")
        );
        execute_dynamic(tx, sql, &values, false).await?;
    }

    let mirror = db::query!(
        tx,
        "SELECT id FROM medical_records WHERE source_provider = {PROVIDER} AND source_hospital = {HOSPITAL} AND remote_record_id = {id} LIMIT 1"
    )
    .select_one_as::<ExistingMirror>()
    .await?
    .ok_or_else(|| laravel::Error::new(500, std::io::Error::other("Medical Center mirror id was not found.")))?;
    sync_assistants(tx, mirror.id, record).await?;

    Ok(true)
}

async fn sync_assistants(
    tx: &mut laravel::db::AnyTransaction<'_>,
    medical_record_id: i64,
    record: &NormalizedRecord,
) -> laravel::Result<()> {
    db::query!(
        tx,
        "DELETE FROM medical_record_assistants WHERE medical_record_id = {medical_record_id}"
    )
    .delete()
    .await?;
    let mut assistant_ids = record
        .columns
        .get("remote_local_assistant_ids")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_i64)
        .filter(|id| *id > 0)
        .collect::<Vec<_>>();
    assistant_ids.dedup();
    for (index, assistant_user_id) in assistant_ids.iter().enumerate() {
        let sort_order = i64::try_from(index + 1).unwrap_or(i64::MAX);
        db::query!(
            tx,
            "INSERT INTO medical_record_assistants (medical_record_id, assistant_user_id, sort_order) VALUES ({medical_record_id}, {assistant_user_id}, {sort_order})"
        )
        .insert()
        .await?;
    }
    let primary_assistant = assistant_ids.first().copied();
    db::query!(
        tx,
        "UPDATE medical_records SET assistant_id = {primary_assistant} WHERE id = {medical_record_id}"
    )
    .update()
    .await?;
    Ok(())
}

async fn delete_missing(
    tx: &mut laravel::db::AnyTransaction<'_>,
    remote_ids: &HashSet<String>,
) -> laravel::Result<u32> {
    let rows = db::query!(
        tx,
        "SELECT id, COALESCE(remote_record_id, '') AS remote_record_id FROM medical_records WHERE source_provider = {PROVIDER} AND source_hospital = {HOSPITAL}"
    )
    .select_as::<MissingMirror>()
    .await?;
    let mut deleted = 0u32;
    for row in rows {
        let remote_id = row.remote_record_id.trim().to_owned();
        if remote_id.is_empty() || remote_ids.contains(&remote_id) {
            continue;
        }
        let row_id = row.id;
        db::query!(
            tx,
            "DELETE FROM medical_record_assistants WHERE medical_record_id = {row_id}"
        )
        .delete()
        .await?;
        db::query!(
            tx,
            "DELETE FROM medical_record_integrations WHERE provider = {PROVIDER} AND hospital_code = {HOSPITAL} AND remote_record_id = {remote_id}"
        ).delete().await?;
        db::query!(
            tx,
            "DELETE FROM medical_records WHERE id = {row_id} AND source_provider = {PROVIDER} AND source_hospital = {HOSPITAL} AND remote_record_id = {remote_id}"
        ).delete().await?;
        deleted = deleted.saturating_add(1);
    }
    Ok(deleted)
}

async fn write_sync_run(
    report: &ImportReport,
    error_message: Option<&str>,
    started_at: &str,
    finished_at: &str,
) -> laravel::Result<()> {
    db::query!(
        "INSERT INTO medical_record_api_sync_runs (provider, hospital_code, status, pages_fetched, records_received, records_stored, records_skipped, error_message, started_at, finished_at) VALUES ({PROVIDER}, {HOSPITAL}, {report.status}, {report.pages_fetched}, {report.records_received}, {report.records_stored}, {report.records_skipped}, {error_message}, {started_at}, {finished_at})"
    ).insert().await?;
    Ok(())
}

async fn write_sync_run_in_transaction(
    tx: &mut laravel::db::AnyTransaction<'_>,
    report: &ImportReport,
    started_at: &str,
    finished_at: &str,
) -> laravel::Result<()> {
    let error_message: Option<&str> = None;
    db::query!(
        tx,
        "INSERT INTO medical_record_api_sync_runs (provider, hospital_code, status, pages_fetched, records_received, records_stored, records_skipped, error_message, started_at, finished_at) VALUES ({PROVIDER}, {HOSPITAL}, {report.status}, {report.pages_fetched}, {report.records_received}, {report.records_stored}, {report.records_skipped}, {error_message}, {started_at}, {finished_at})"
    )
    .insert()
    .await?;
    Ok(())
}

async fn mark_stale() {
    let _ = db::query!(
        "UPDATE medical_record_integrations SET sync_state = 'stale', last_error = {SAFE_FAILURE} WHERE provider = {PROVIDER} AND hospital_code = {HOSPITAL} AND sync_state IN ('synced', 'needs_review')"
    ).update().await;
    let _ = db::query!(
        "UPDATE medical_records SET remote_sync_state = 'stale', remote_last_error = {SAFE_FAILURE} WHERE source_provider = {PROVIDER} AND source_hospital = {HOSPITAL}"
    ).update().await;
}

async fn execute_dynamic(
    tx: &mut laravel::db::AnyTransaction<'_>,
    sql: String,
    values: &[Value],
    update: bool,
) -> laravel::Result<()> {
    let mut query = tx.query(AssertSqlSafe(sql));
    for value in values {
        query = match value {
            Value::Null => query.bind(Option::<String>::None),
            Value::String(value) => query.bind(value.clone()),
            Value::Number(value) => {
                if let Some(value) = value.as_i64() {
                    query.bind(value)
                } else {
                    query.bind(value.to_string())
                }
            }
            Value::Bool(value) => query.bind(*value),
            Value::Array(_) | Value::Object(_) => query.bind(value.to_string()),
        };
    }
    if update {
        query.update().await?;
    } else {
        query.insert().await?;
    }
    Ok(())
}

fn column_text(columns: &Map<String, Value>, key: &str) -> Option<String> {
    match columns.get(key)? {
        Value::Null => None,
        Value::String(value) => Some(value.clone()),
        value => Some(value.to_string()),
    }
}

fn jakarta_now() -> String {
    let offset = time::UtcOffset::from_hms(7, 0, 0).unwrap_or(time::UtcOffset::UTC);
    let now = time::OffsetDateTime::now_utc().to_offset(offset);
    let formatted = now
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default();
    formatted.get(..19).unwrap_or_default().replace('T', " ")
}

fn hex_sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

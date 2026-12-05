use laravel::db;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueJob {
    pub id: i64,
    pub job_type: String,
    pub requester_id: i64,
    pub feature_label: String,
    pub references_json: String,
}

#[derive(laravel::db::FromRow)]
struct QueueSettings {
    is_enabled: bool,
    ai_max_concurrent_requests: Option<i64>,
    timeout_seconds: Option<i64>,
}

#[derive(laravel::db::FromRow)]
struct QueueId {
    id: i64,
}

#[derive(laravel::db::FromRow)]
struct ClaimedJob {
    id: i64,
    job_type: String,
    requester_id: i64,
    feature_label: String,
    references_json: String,
}

/// Claim the oldest queued job while serializing capacity checks on the settings row.
pub async fn claim_next() -> laravel::Result<Option<QueueJob>> {
    claim_next_inner(QueueFilter::Any).await
}

/// Claim the oldest queued job for a handler that the current Rust worker supports.
/// Other job types stay queued until their Rust handlers are migrated.
pub async fn claim_next_matching(job_type: &str) -> laravel::Result<Option<QueueJob>> {
    claim_next_inner(QueueFilter::Matching(job_type.to_owned())).await
}

/// Claim the oldest job among the types dispatched by the Rust worker.
pub async fn claim_next_supported() -> laravel::Result<Option<QueueJob>> {
    claim_next_inner(QueueFilter::Supported).await
}

enum QueueFilter {
    Any,
    Matching(String),
    Supported,
}

async fn claim_next_inner(filter: QueueFilter) -> laravel::Result<Option<QueueJob>> {
    let connection = db::default_connection()?;
    connection
        .transaction(async |tx| {
            let settings = db::query!(
                tx,
                "SELECT is_enabled, ai_max_concurrent_requests, timeout_seconds FROM system_ai_settings ORDER BY id LIMIT 1 FOR UPDATE"
            )
            .select_one_as::<QueueSettings>()
            .await?;
            let Some(settings) = settings else {
                fail_queued_jobs(tx).await?;
                return Ok(None);
            };
            if !settings.is_enabled {
                if matches!(&filter, QueueFilter::Supported) {
                    fail_queued_except_birthday_jobs(tx).await?;
                } else {
                    fail_queued_jobs(tx).await?;
                    return Ok(None);
                }
            }

            let running = db::query!(
                tx,
                "SELECT id FROM system_ai_request_queue WHERE status = 'running' FOR UPDATE"
            )
            .select_as::<QueueId>()
            .await?
            .len() as i64;
            let concurrency = settings.ai_max_concurrent_requests.unwrap_or(1).clamp(1, 3);
            if running >= concurrency {
                return Ok(None);
            }

            let candidate = match filter {
                QueueFilter::Any => {
                    db::query!(
                        tx,
                        "SELECT id FROM system_ai_request_queue WHERE status = 'queued' ORDER BY queued_at, id LIMIT 1 FOR UPDATE"
                    )
                    .select_one_as::<QueueId>()
                    .await?
                }
                QueueFilter::Matching(job_type) => {
                    db::query!(
                        tx,
                        "SELECT id FROM system_ai_request_queue WHERE status = 'queued' AND job_type = {job_type} ORDER BY queued_at, id LIMIT 1 FOR UPDATE"
                    )
                    .select_one_as::<QueueId>()
                    .await?
                }
                QueueFilter::Supported => {
                    db::query!(
                        tx,
                        "SELECT id FROM system_ai_request_queue WHERE status = 'queued' AND job_type IN ('provider_connection_test', 'birthday_message') ORDER BY queued_at, id LIMIT 1 FOR UPDATE"
                    )
                    .select_one_as::<QueueId>()
                    .await?
                }
            };
            let Some(candidate) = candidate else {
                return Ok(None);
            };

            let job_id = candidate.id;
            let lease_seconds = settings.timeout_seconds.unwrap_or(30).max(0) + 30;
            let lease_seconds = lease_seconds.max(90);
            let updated = db::query!(
                tx,
                "UPDATE system_ai_request_queue SET status = 'running', started_at = CURRENT_TIMESTAMP, lease_expires_at = DATE_ADD(CURRENT_TIMESTAMP, INTERVAL {lease_seconds} SECOND) WHERE id = {job_id} AND status = 'queued'"
            )
            .update()
            .await?;
            if updated != 1 {
                return Ok(None);
            }

            let job = db::query!(
                tx,
                "SELECT id, job_type, requester_id, feature_label, references_json FROM system_ai_request_queue WHERE id = {job_id} AND status = 'running' LIMIT 1"
            )
            .select_one_as::<ClaimedJob>()
            .await?;
            Ok(job.map(|job| QueueJob {
                id: job.id,
                job_type: job.job_type,
                requester_id: job.requester_id,
                feature_label: job.feature_label,
                references_json: job.references_json,
            }))
        })
        .await
}

/// Fail jobs whose worker lease elapsed and release their active dedupe keys.
pub async fn recover_expired() -> laravel::Result<u64> {
    db::query!(
        "UPDATE system_ai_request_queue SET status = 'failed', active_dedupe_key = NULL, error_message = 'Worker melewati batas waktu. Kirim ulang permintaan jika masih diperlukan.', completed_at = CURRENT_TIMESTAMP, worker_slot = NULL WHERE status = 'running' AND lease_expires_at < CURRENT_TIMESTAMP"
    )
    .update()
    .await
}

/// Delete only terminal queue records older than the legacy seven-day retention.
pub async fn cleanup_retention() -> laravel::Result<u64> {
    db::query!(
        "DELETE FROM system_ai_request_queue WHERE status IN ('completed', 'failed') AND completed_at < DATE_SUB(CURRENT_TIMESTAMP, INTERVAL 7 DAY)"
    )
    .delete()
    .await
}

pub async fn finish(job_id: i64, result: &serde_json::Value) -> laravel::Result<u64> {
    let result_json =
        serde_json::to_string(result).map_err(|error| laravel::Error::new(500, std::io::Error::other(error)))?;
    db::query!(
        "UPDATE system_ai_request_queue SET status = 'completed', result_json = {result_json}, active_dedupe_key = NULL, completed_at = CURRENT_TIMESTAMP, lease_expires_at = NULL WHERE id = {job_id} AND status = 'running'"
    )
    .update()
    .await
}

/// Persist only the generic user-facing failure, never provider diagnostics or PHI.
pub async fn fail(job_id: i64) -> laravel::Result<u64> {
    let user_message = "Terjadi kendala saat memproses permintaan AI. Silakan coba kembali.";
    db::query!(
        "UPDATE system_ai_request_queue SET status = 'failed', error_message = {user_message}, active_dedupe_key = NULL, completed_at = CURRENT_TIMESTAMP, lease_expires_at = NULL WHERE id = {job_id} AND status = 'running'"
    )
    .update()
    .await
}

async fn fail_queued_jobs(tx: &mut laravel::db::AnyTransaction<'_>) -> laravel::Result<()> {
    db::query!(
        tx,
        "UPDATE system_ai_request_queue SET status = 'failed', active_dedupe_key = NULL, error_message = 'AI dinonaktifkan administrator.', completed_at = CURRENT_TIMESTAMP WHERE status = 'queued'"
    )
    .update()
    .await?;
    Ok(())
}

async fn fail_queued_except_birthday_jobs(tx: &mut laravel::db::AnyTransaction<'_>) -> laravel::Result<()> {
    db::query!(
        tx,
        "UPDATE system_ai_request_queue SET status = 'failed', active_dedupe_key = NULL, error_message = 'AI dinonaktifkan administrator.', completed_at = CURRENT_TIMESTAMP WHERE status = 'queued' AND job_type <> 'birthday_message'"
    )
    .update()
    .await?;
    Ok(())
}

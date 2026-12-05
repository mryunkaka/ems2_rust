use laravel::auth::Auth;
use laravel::db;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::models::User;

#[derive(laravel::db::FromRow)]
struct MonitorJob {
    feature_label: String,
    requester_name: Option<String>,
    references_json: Option<String>,
    started_at: Option<String>,
    queued_at: Option<String>,
}

#[derive(laravel::db::FromRow)]
struct MonitorCount {
    status: String,
    total: i64,
}

pub async fn monitor(auth: Auth<User>) -> Response {
    let Some(user) = (match auth.user().await {
        Ok(user) => user,
        Err(_) => {
            tracing::error!("AI queue monitor authentication lookup failed");
            return monitor_error(500);
        }
    }) else {
        return monitor_error(401);
    };
    if !crate::authorization::is_programmer_roxwood(Some(&user.full_name)) {
        return monitor_error(403);
    }

    let table_count: i64 = match db::query!("SELECT COUNT(*) FROM information_schema.TABLES WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'system_ai_request_queue'")
        .scalar()
        .await
    {
        Ok(count) => count.unwrap_or_default(),
        Err(_) => {
            tracing::error!("AI queue monitor schema lookup failed");
            return monitor_error(500);
        }
    };
    if table_count == 0 {
        return Json(json!({"ok": true, "available": false}))
            .with_header("cache-control", "no-store, no-cache, must-revalidate, max-age=0")
            .into_response();
    }

    let counts: Vec<MonitorCount> =
        match db::query!("SELECT status, COUNT(*) AS total FROM system_ai_request_queue GROUP BY status")
            .select_as()
            .await
        {
            Ok(rows) => rows,
            Err(_) => {
                tracing::error!("AI queue monitor count query failed");
                return monitor_error(500);
            }
        };
    let count_for = |status: &str| {
        counts
            .iter()
            .find(|item| item.status == status)
            .map(|item| item.total)
            .unwrap_or_default()
    };
    let active = match monitor_jobs("running", false).await {
        Ok(jobs) => jobs,
        Err(_) => {
            tracing::error!("AI queue monitor running jobs query failed");
            return monitor_error(500);
        }
    };
    let queued = match monitor_jobs("queued", true).await {
        Ok(jobs) => jobs,
        Err(_) => {
            tracing::error!("AI queue monitor queued jobs query failed");
            return monitor_error(500);
        }
    };
    let concurrency: i64 =
        match db::query!("SELECT ai_max_concurrent_requests FROM system_ai_settings ORDER BY id LIMIT 1")
            .scalar()
            .await
        {
            Ok(value) => value.unwrap_or(1).max(1),
            Err(_) => 1,
        };
    Json(json!({
        "ok": true,
        "available": true,
        "counts": {"queued": count_for("queued"), "running": count_for("running"), "completed": count_for("completed"), "failed": count_for("failed")},
        "active": active,
        "queued": queued,
        "max_concurrent": concurrency,
    }))
    .with_header("cache-control", "no-store, no-cache, must-revalidate, max-age=0")
    .into_response()
}

async fn monitor_jobs(status: &str, limit: bool) -> laravel::Result<Vec<Value>> {
    let jobs: Vec<MonitorJob> = if limit {
        db::query!("SELECT q.feature_label, u.full_name AS requester_name, q.references_json, DATE_FORMAT(q.started_at, '%Y-%m-%d %H:%i:%s') AS started_at, DATE_FORMAT(q.queued_at, '%Y-%m-%d %H:%i:%s') AS queued_at FROM system_ai_request_queue q LEFT JOIN user_rh u ON u.id = q.requester_id WHERE q.status = {status} ORDER BY q.queued_at, q.id LIMIT 20")
            .select_as().await?
    } else {
        db::query!("SELECT q.feature_label, u.full_name AS requester_name, q.references_json, DATE_FORMAT(q.started_at, '%Y-%m-%d %H:%i:%s') AS started_at, DATE_FORMAT(q.queued_at, '%Y-%m-%d %H:%i:%s') AS queued_at FROM system_ai_request_queue q LEFT JOIN user_rh u ON u.id = q.requester_id WHERE q.status = {status} ORDER BY q.started_at, q.id")
            .select_as().await?
    };
    Ok(jobs.into_iter().map(|job| {
        let requester = job.requester_name.filter(|name| !name.trim().is_empty()).unwrap_or_else(|| "Pengguna".to_owned());
        let detail = if job.feature_label.to_lowercase().contains("rekam medis") {
            job.references_json.as_deref().and_then(|raw| serde_json::from_str::<Value>(raw).ok())
                .and_then(|refs| refs.get("record_id").and_then(Value::as_i64))
                .filter(|id| *id > 0).map(|id| format!("Rekam medis #{id}"))
                .unwrap_or_else(|| job.feature_label.clone())
        } else { job.feature_label.clone() };
        json!({"requester_name": requester, "feature_label": job.feature_label, "task_detail": detail, "started_at": job.started_at, "queued_at": job.queued_at})
    }).collect())
}

fn monitor_error(status: u16) -> Response {
    Json(json!({"ok": false, "error": "Status antrean AI tidak dapat dimuat."}))
        .with_status(status)
        .with_header("cache-control", "no-store, no-cache, must-revalidate, max-age=0")
        .into_response()
}

#[laravel::query]
pub struct AiQueueStatusQuery {
    job_id: Option<String>,
}

#[derive(laravel::db::FromRow)]
struct QueueJob {
    id: i64,
    status: String,
    feature_label: String,
    waited_seconds: i64,
    position: Option<i64>,
    job_running_seconds: i64,
    result_json: Option<String>,
    error_message: Option<String>,
}

#[derive(laravel::db::FromRow)]
struct QueueAhead {
    feature_label: String,
    requester_name: String,
    waited_seconds: i64,
}

#[derive(laravel::db::FromRow)]
struct ActiveJob {
    feature_label: String,
    requester_name: String,
    running_seconds: i64,
}

pub async fn show(auth: Auth<User>, Query(query): Query<AiQueueStatusQuery>) -> Response {
    let Some(user) = (match auth.user().await {
        Ok(user) => user,
        Err(_) => return error_response(500, "Status pekerjaan tidak dapat dibaca."),
    }) else {
        return error_response(401, "Sesi login telah berakhir.");
    };

    let Some(job_id) = query
        .job_id
        .and_then(|id| id.trim().parse::<i64>().ok())
        .filter(|id| *id > 0)
    else {
        return error_response(400, "ID pekerjaan tidak valid.");
    };
    let user_id = user.id;

    let job: Option<QueueJob> = match db::query!(
        "SELECT q.id, q.status, q.feature_label, IF(q.status = 'queued', GREATEST(TIMESTAMPDIFF(SECOND, q.queued_at, NOW()), 0), 0) AS waited_seconds, CASE WHEN q.status = 'queued' THEN (SELECT COUNT(*) FROM system_ai_request_queue queued WHERE queued.status = 'queued' AND (queued.queued_at < q.queued_at OR (queued.queued_at = q.queued_at AND queued.id <= q.id))) ELSE NULL END AS position, IF(q.status = 'running', GREATEST(TIMESTAMPDIFF(SECOND, q.started_at, NOW()), 0), 0) AS job_running_seconds, q.result_json, q.error_message FROM system_ai_request_queue q WHERE q.id = {job_id} AND q.requester_id = {user_id} LIMIT 1"
    )
    .select_one_as()
    .await
    {
        Ok(job) => job,
        Err(_) => return error_response(500, "Status pekerjaan tidak dapat dibaca."),
    };
    let Some(job) = job else {
        return error_response(404, "Pekerjaan tidak ditemukan.");
    };

    let ahead: Vec<QueueAhead> = if job.status == "queued" {
        match db::query!(
            "SELECT q.feature_label, COALESCE(NULLIF(u.full_name, ''), 'Pengguna') AS requester_name, GREATEST(TIMESTAMPDIFF(SECOND, q.queued_at, NOW()), 0) AS waited_seconds FROM system_ai_request_queue q LEFT JOIN user_rh u ON u.id = q.requester_id WHERE q.status = 'queued' AND (q.queued_at < (SELECT own.queued_at FROM system_ai_request_queue own WHERE own.id = {job.id}) OR (q.queued_at = (SELECT own.queued_at FROM system_ai_request_queue own WHERE own.id = {job.id}) AND q.id < {job.id})) ORDER BY q.queued_at, q.id"
        )
        .select_as()
        .await
        {
            Ok(rows) => rows,
            Err(_) => return error_response(500, "Status pekerjaan tidak dapat dibaca."),
        }
    } else {
        Vec::new()
    };

    let active: Vec<ActiveJob> =
        match db::query!(
            "SELECT q.feature_label, COALESCE(NULLIF(u.full_name, ''), 'Pengguna') AS requester_name, GREATEST(TIMESTAMPDIFF(SECOND, q.started_at, NOW()), 0) AS running_seconds FROM system_ai_request_queue q LEFT JOIN user_rh u ON u.id = q.requester_id WHERE q.status = 'running' ORDER BY q.started_at, q.id"
        )
        .select_as()
        .await
        {
            Ok(rows) => rows,
            Err(_) => return error_response(500, "Status pekerjaan tidak dapat dibaca."),
        };
    let mut average_job_seconds = 60_i64;
    let mut concurrency = 1_i64;

    if let Ok(Some(avg)) = db::query!(
        "SELECT CAST(ROUND(AVG(TIMESTAMPDIFF(SECOND, started_at, completed_at))) AS SIGNED) AS average_seconds FROM (SELECT started_at, completed_at FROM system_ai_request_queue WHERE status = 'completed' AND started_at IS NOT NULL AND completed_at IS NOT NULL ORDER BY completed_at DESC LIMIT 20) recent_jobs"
    )
    .scalar::<i64>()
    .await
    {
        average_job_seconds = avg.clamp(15, 600);
    }
    if let Ok(Some(max_concurrent)) =
        db::query!("SELECT ai_max_concurrent_requests FROM system_ai_settings ORDER BY id LIMIT 1")
            .scalar::<i64>()
            .await
    {
        concurrency = max_concurrent.max(1);
    }

    let queued_position = job.position.unwrap_or_default();
    let estimated_wait_seconds = if job.status == "queued" {
        let work_ahead = ahead.len() as i64 + active.len() as i64;
        ((work_ahead + concurrency - 1) / concurrency) * average_job_seconds
    } else {
        0
    };
    let mut payload = json!({
        "ok": true,
        "job_id": job.id,
        "status": job.status,
        "feature_label": job.feature_label,
        "position": if job.status == "queued" { Some(queued_position) } else { None },
        "waited_seconds": job.waited_seconds,
        "estimated_wait_seconds": estimated_wait_seconds,
        "job_running_seconds": job.job_running_seconds,
        "worker_delayed": job.status == "queued" && job.waited_seconds >= 75 && active.is_empty(),
        "queue_ahead": ahead.into_iter().map(|item| json!({
            "feature_label": item.feature_label,
            "requester_name": item.requester_name,
            "waited_seconds": item.waited_seconds,
        })).collect::<Vec<_>>(),
        "active": active.into_iter().map(|item| json!({
            "feature_label": item.feature_label,
            "requester_name": item.requester_name,
            "running_seconds": item.running_seconds,
        })).collect::<Vec<_>>(),
    });
    if job.status == "completed" {
        payload["result"] = job
            .result_json
            .and_then(|value| serde_json::from_str::<Value>(&value).ok())
            .unwrap_or(Value::Null);
    }
    if job.status == "failed" {
        payload["error"] = job
            .error_message
            .filter(|message| !message.is_empty())
            .unwrap_or_else(|| "Pekerjaan AI gagal.".to_owned())
            .into();
    }
    Json(payload)
        .with_header("cache-control", "no-store, no-cache, must-revalidate, max-age=0")
        .into_response()
}

fn error_response(status: u16, message: &'static str) -> Response {
    Json(json!({ "ok": false, "error": message }))
        .with_status(status)
        .with_header("cache-control", "no-store, no-cache, must-revalidate, max-age=0")
        .into_response()
}

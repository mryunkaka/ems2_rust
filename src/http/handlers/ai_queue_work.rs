use laravel::auth::Auth;
use laravel::prelude::*;
use serde_json::json;

use crate::actions::ai_queue_worker::{self, WorkerStatus};
use crate::models::User;

pub async fn store(auth: Auth<User>) -> Response {
    if auth.user().await.ok().flatten().is_none() {
        return Json(json!({ "ok": false, "error": "Sesi login telah berakhir." }))
            .with_status(401)
            .with_header("cache-control", "no-store, no-cache, must-revalidate, max-age=0")
            .into_response();
    }

    let status = match ai_queue_worker::run_one().await {
        Ok(WorkerStatus::Processed) => "processed",
        Ok(WorkerStatus::Idle) => "idle",
        Err(_) => {
            tracing::warn!("AI browser queue worker failed; details redacted.");
            return Json(json!({ "ok": false, "error": "Worker belum dapat memproses antrean." }))
                .with_status(500)
                .with_header("cache-control", "no-store, no-cache, must-revalidate, max-age=0")
                .into_response();
        }
    };

    Json(json!({ "ok": true, "status": status }))
        .with_header("cache-control", "no-store, no-cache, must-revalidate, max-age=0")
        .into_response()
}

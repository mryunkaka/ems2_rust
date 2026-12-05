use laravel::auth::Auth;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use serde::Serialize;
use std::time::Duration;

use crate::models::User;

#[laravel::query]
pub struct UserRhSearchQuery {
    q: Option<String>,
    scope: Option<String>,
}

#[derive(laravel::db::FromRow, Serialize)]
struct UserRhRow {
    id: i64,
    full_name: Option<String>,
    batch: Option<i64>,
    position: Option<String>,
    jenis_kelamin: Option<String>,
    division: Option<String>,
}

pub async fn search(auth: Auth<User>, Query(query): Query<UserRhSearchQuery>, request: Request) -> Response {
    let Ok(Some(user)) = auth.user().await else {
        return Json(serde_json::json!({
            "success": false,
            "message": "Unauthorized",
        }))
        .into_response()
        .with_status(StatusCode::UNAUTHORIZED);
    };

    let key = format!("ems2:request:search_user_rh:user:{}:ip:{}", user.id, request.ip());
    let limit = Limit::per(20, Duration::from_secs(60));
    match rate_limit::attempt(&key, limit).await {
        Ok(Ok(_)) => {}
        Ok(Err(blocked)) => {
            let retry_after: Duration = blocked.retry_after().into();
            let retry_after = retry_after.as_secs().max(1);
            return Json(serde_json::json!({
                "success": false,
                "message": "Pencarian terlalu sering. Coba lagi nanti.",
                "retry_after": retry_after,
            }))
            .into_response()
            .with_status(StatusCode::TOO_MANY_REQUESTS)
            .with_header("retry-after", retry_after.to_string());
        }
        Err(_) => {
            tracing::error!("User directory search rate-limit check failed; details redacted.");
            return Json(serde_json::json!({
                "success": false,
                "message": "Pencarian sementara tidak tersedia.",
            }))
            .into_response()
            .with_status(StatusCode::SERVICE_UNAVAILABLE);
        }
    }

    let search = query.q.unwrap_or_default().trim().to_owned();
    if search.len() < 2 {
        return Json(Vec::<UserRhRow>::new()).into_response();
    }
    let pattern = format!("%{search}%");
    let scope = query.scope.unwrap_or_default().trim().to_ascii_lowercase();
    let rows = match scope.as_str() {
        "doctor" => {
            laravel::db::query!("SELECT id, full_name, batch, position, jenis_kelamin, division FROM user_rh WHERE LOWER(full_name) LIKE LOWER({pattern}) AND is_active = 1 AND position IN ('co_asst', 'general_practitioner', 'specialist', '(Co.Ast)', 'Dokter Umum', 'Dokter Spesialis') ORDER BY full_name ASC LIMIT 10")
                .select_as::<UserRhRow>().await
        }
        "assistant" => {
            laravel::db::query!("SELECT id, full_name, batch, position, jenis_kelamin, division FROM user_rh WHERE LOWER(full_name) LIKE LOWER({pattern}) AND is_active = 1 AND position IN ('paramedic', 'co_asst', 'general_practitioner', 'specialist') ORDER BY full_name ASC LIMIT 10")
                .select_as::<UserRhRow>().await
        }
        _ => {
            laravel::db::query!("SELECT id, full_name, batch, position, jenis_kelamin, division FROM user_rh WHERE LOWER(full_name) LIKE LOWER({pattern}) AND is_active = 1 ORDER BY full_name ASC LIMIT 10")
                .select_as::<UserRhRow>().await
        }
    };

    match rows {
        Ok(rows) => Json(
            rows.into_iter()
                .map(|mut row| {
                    row.position = Some(position_label(row.position.as_deref().unwrap_or_default()));
                    row.division = Some(crate::http::handlers::auth::resolve_division(
                        row.division.as_deref(),
                        &crate::http::handlers::auth::normalize_position(row.position.as_deref()),
                    ));
                    row
                })
                .collect::<Vec<_>>(),
        )
        .into_response(),
        Err(error) => {
            tracing::error!(error = %error, "User directory search failed");
            Json(serde_json::json!({ "success": false, "message": "Pencarian gagal." }))
                .into_response()
                .with_status(StatusCode::SERVICE_UNAVAILABLE)
        }
    }
}

fn position_label(position: &str) -> String {
    match crate::http::handlers::auth::normalize_position(Some(position)).as_str() {
        "trainee" => "Trainee".to_owned(),
        "paramedic" => "Paramedic".to_owned(),
        "co_asst" => "Co. Asst".to_owned(),
        "general_practitioner" => "Dokter Umum".to_owned(),
        "specialist" => "Dokter Spesialis".to_owned(),
        "" => "-".to_owned(),
        _ => position.to_owned(),
    }
}

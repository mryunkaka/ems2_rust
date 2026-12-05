use laravel::auth::Auth;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use std::time::Duration;

use crate::models::User;

pub async fn show(auth: Auth<User>, request: Request) -> laravel::Result<Response> {
    let Some(user) = auth.user().await? else {
        return Ok(Json(serde_json::json!({ "active": false })).into_response());
    };

    let user_id = user.id;
    let key = format!("ems2:request:heartbeat:user:{user_id}:ip:{}", request.ip());
    let limit = Limit::per(120, Duration::from_secs(60));
    match rate_limit::attempt(&key, limit).await {
        Ok(Ok(_)) => {}
        Ok(Err(blocked)) => {
            let retry_after: Duration = blocked.retry_after().into();
            let retry_after = retry_after.as_secs().max(1);
            return Ok(Json(serde_json::json!({
                "success": false,
                "message": "Heartbeat terlalu sering.",
                "retry_after": retry_after,
            }))
            .into_response()
            .with_status(StatusCode::TOO_MANY_REQUESTS)
            .with_header("retry-after", retry_after.to_string()));
        }
        Err(_) => {
            tracing::error!("Heartbeat rate-limit check failed; details redacted.");
            return Ok(Json(serde_json::json!({
                "success": false,
                "message": "Heartbeat sementara tidak tersedia.",
            }))
            .into_response()
            .with_status(StatusCode::SERVICE_UNAVAILABLE));
        }
    }

    let is_online = laravel::db::query!(
        "SELECT EXISTS(SELECT 1 FROM user_farmasi_status WHERE user_id = {user_id} AND status = 'online')"
    )
    .scalar::<i64>()
    .await?
    .is_some_and(|value| value != 0);

    if !is_online {
        return Ok(Json(serde_json::json!({ "active": false })).into_response());
    }

    let time =
        laravel::db::query!("SELECT DATE_FORMAT(DATE_ADD(UTC_TIMESTAMP(), INTERVAL 7 HOUR), '%Y-%m-%d %H:%i:%s')")
            .scalar::<String>()
            .await?
            .unwrap_or_default();

    laravel::db::query!(
        "UPDATE user_farmasi_status SET last_activity_at = STR_TO_DATE({time}, '%Y-%m-%d %H:%i:%s') WHERE user_id = {user_id} AND status = 'online'"
    )
    .update()
    .await?;

    Ok(Json(serde_json::json!({ "active": true, "time": time })).into_response())
}

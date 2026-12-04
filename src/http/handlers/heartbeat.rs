use laravel::auth::Auth;
use laravel::prelude::*;

use crate::models::User;

pub async fn show(auth: Auth<User>) -> laravel::Result<Json<serde_json::Value>> {
    let Some(user) = auth.user().await? else {
        return Ok(Json(serde_json::json!({ "active": false })));
    };

    let user_id = user.id;
    let is_online = laravel::db::query!(
        "SELECT EXISTS(SELECT 1 FROM user_farmasi_status WHERE user_id = {user_id} AND status = 'online')"
    )
    .scalar::<i64>()
    .await?
    .is_some_and(|value| value != 0);

    if !is_online {
        return Ok(Json(serde_json::json!({ "active": false })));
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

    Ok(Json(serde_json::json!({ "active": true, "time": time })))
}

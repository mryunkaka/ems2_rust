use laravel::prelude::*;
use serde::Serialize;

use crate::models::User;

#[derive(laravel::db::FromRow, Serialize)]
struct OnlineUser {
    id: i64,
    full_name: String,
    role: String,
    position: Option<String>,
    batch: Option<i64>,
    division: Option<String>,
    online_seconds: i64,
}

#[derive(laravel::db::FromRow, Serialize)]
struct ActiveAssignment {
    group_id: i64,
    batch: i64,
    group_code: String,
    group_name: String,
    member_role: String,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    session: Session,
) -> laravel::Result<Json<serde_json::Value>> {
    if !tables_ready().await? {
        return Ok(Json(serde_json::json!({
            "success": true,
            "available": false,
            "message": "Modul availability belum dikonfigurasi pada database ini.",
            "status": "offline",
            "online_users": [],
            "assignments": [],
        })));
    }

    let user_id = user.id;
    let unit = effective_unit(&user, &session);
    let status = laravel::db::query!("SELECT status FROM training_user_availability WHERE user_id = {user_id} LIMIT 1")
        .scalar::<String>()
        .await?
        .unwrap_or_else(|| "offline".to_owned());
    let online_users: Vec<OnlineUser> = laravel::db::query!(
        "SELECT ur.id, ur.full_name, ur.role, ur.position, ur.batch, ur.division, COALESCE((SELECT TIMESTAMPDIFF(SECOND, session_start, CURRENT_TIMESTAMP) FROM training_user_availability_sessions WHERE user_id = ur.id AND session_end IS NULL ORDER BY session_start DESC LIMIT 1), 0) AS online_seconds FROM user_rh ur INNER JOIN training_user_availability tua ON tua.user_id = ur.id WHERE tua.status = 'online' AND ur.is_active = 1 AND COALESCE(ur.unit_code, 'roxwood') = {unit} ORDER BY ur.role DESC, ur.full_name ASC"
    )
    .select_as()
    .await?;
    let assignments = if table_exists("training_groups").await? && table_exists("training_group_members").await? {
        laravel::db::query!(
            "SELECT tg.id AS group_id, tg.batch, tg.group_code, tg.group_name, tgm.member_role FROM training_group_members tgm INNER JOIN training_groups tg ON tg.id = tgm.group_id WHERE tgm.user_id = {user_id} AND tgm.is_active = 1 AND tg.status = 'active' ORDER BY tg.batch ASC, tg.id ASC"
        )
        .select_as::<ActiveAssignment>()
        .await?
    } else {
        Vec::new()
    };

    Ok(Json(serde_json::json!({
        "success": true,
        "available": true,
        "status": status,
        "online_users": online_users,
        "assignments": assignments,
    })))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    request: Request,
) -> laravel::Result<Json<serde_json::Value>> {
    let body: serde_json::Value = request.parse()?;
    let Some(status) = body
        .get("status")
        .and_then(serde_json::Value::as_str)
        .filter(|status| is_valid_status(status))
    else {
        return Ok(Json(
            serde_json::json!({ "success": false, "message": "Status tidak valid." }),
        ));
    };
    if !tables_ready().await? {
        return Ok(Json(
            serde_json::json!({ "success": false, "message": "Tabel availability belum tersedia." }),
        ));
    }

    let user_id = user.id;
    let status = status.to_owned();
    laravel::db::transaction(async |tx| {
        laravel::db::query!(
            tx,
            "INSERT INTO training_user_availability (user_id, status, last_activity_at, last_confirm_at, current_session_number) VALUES ({user_id}, {status}, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, 0) ON DUPLICATE KEY UPDATE status = VALUES(status), last_activity_at = CURRENT_TIMESTAMP, last_confirm_at = CURRENT_TIMESTAMP, current_session_number = CASE WHEN VALUES(status) = 'offline' THEN 0 ELSE current_session_number END, updated_at = CURRENT_TIMESTAMP"
        )
        .insert()
        .await?;
        let locked: Option<i64> = laravel::db::query!(
            tx,
            "SELECT user_id FROM training_user_availability WHERE user_id = {user_id} FOR UPDATE"
        )
        .scalar()
        .await?;
        if locked != Some(user_id) {
            return Ok(());
        }
        if status == "online" {
            let open_session: Option<i64> = laravel::db::query!(
                tx,
                "SELECT id FROM training_user_availability_sessions WHERE user_id = {user_id} AND session_end IS NULL ORDER BY id DESC LIMIT 1 FOR UPDATE"
            )
            .scalar()
            .await?;
            if open_session.is_none() {
                let next_number: i64 = laravel::db::query!(
                    tx,
                    "SELECT COALESCE(MAX(session_number), 0) + 1 FROM training_user_availability_sessions WHERE user_id = {user_id}"
                )
                .scalar()
                .await?
                .unwrap_or(1);
                laravel::db::query!(
                    tx,
                    "INSERT INTO training_user_availability_sessions (user_id, session_start, session_number) VALUES ({user_id}, CURRENT_TIMESTAMP, {next_number})"
                )
                .insert()
                .await?;
                laravel::db::query!(
                    tx,
                    "UPDATE training_user_availability SET current_session_number = {next_number} WHERE user_id = {user_id}"
                )
                .update()
                .await?;
            }
        } else {
            laravel::db::query!(
                tx,
                "UPDATE training_user_availability_sessions SET session_end = CURRENT_TIMESTAMP, duration_seconds = GREATEST(0, TIMESTAMPDIFF(SECOND, session_start, CURRENT_TIMESTAMP)), end_reason = 'manual_offline' WHERE user_id = {user_id} AND session_end IS NULL"
            )
            .update()
            .await?;
        }
        Ok(())
    })
    .await?;

    Ok(Json(serde_json::json!({ "success": true, "status": status })))
}

async fn tables_ready() -> laravel::Result<bool> {
    Ok(
        table_exists("training_user_availability").await?
            && table_exists("training_user_availability_sessions").await?,
    )
}

async fn table_exists(table: &str) -> laravel::Result<bool> {
    let count: i64 = laravel::db::query!(
        "SELECT COUNT(*) FROM information_schema.TABLES WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = {table}"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    Ok(count > 0)
}

fn effective_unit(user: &User, session: &Session) -> &'static str {
    if user.can_view_all_units.unwrap_or(false) {
        session
            .get::<String>("ems_active_unit")
            .map(|unit| crate::http::handlers::auth::normalize_unit(&unit))
            .unwrap_or_else(|| {
                crate::http::handlers::auth::normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood"))
            })
    } else {
        crate::http::handlers::auth::normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood"))
    }
}

fn is_valid_status(status: &str) -> bool {
    matches!(status, "online" | "offline")
}

#[cfg(test)]
mod tests {
    use super::is_valid_status;

    #[test]
    fn accepts_only_the_two_legacy_availability_states() {
        assert!(is_valid_status("online"));
        assert!(is_valid_status("offline"));
        assert!(!is_valid_status("away"));
        assert!(!is_valid_status("ONLINE"));
        assert!(!is_valid_status(""));
    }
}

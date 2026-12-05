use laravel::prelude::*;
use laravel::validation::ValidRequest;

use crate::http::handlers::auth;
use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct CorrectConsumerName {
    old_name: Option<String>,
    new_name: Option<String>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    session: Session,
    input: ValidRequest<CorrectConsumerName>,
) -> laravel::Result<Response> {
    let (input, _) = input.into_parts();
    let old_name = input.old_name.as_deref().unwrap_or_default().trim();
    let new_name = input.new_name.as_deref().unwrap_or_default().trim();
    if old_name.is_empty() || new_name.is_empty() || old_name.chars().count() > 100 || new_name.chars().count() > 100 {
        return Ok(text("Nama tidak valid", 400));
    }
    if old_name.eq_ignore_ascii_case(new_name) {
        return Ok(text("Nama sama, tidak perlu dikoreksi", 200));
    }
    if user.role.trim().eq_ignore_ascii_case("staff") {
        return Ok(text("Tidak punya izin koreksi", 403));
    }

    let unit = effective_unit(&user, &session);
    let sales_have_unit = match has_column("sales", "unit_code").await {
        Ok(value) => value,
        Err(_) => {
            tracing::error!("Consumer name correction schema check failed");
            return Ok(text("ERROR", 500));
        }
    };
    let actor_user_id = user.id;
    let old_name = old_name.to_owned();
    let new_name = new_name.to_owned();
    let result = laravel::db::transaction(async |tx| {
        let affected = if sales_have_unit {
            laravel::db::query!(tx, "UPDATE sales SET consumer_name = {new_name} WHERE consumer_name = {old_name} AND COALESCE(unit_code, 'roxwood') = {unit}")
                .update()
                .await?
        } else {
            laravel::db::query!(tx, "UPDATE sales SET consumer_name = {new_name} WHERE consumer_name = {old_name}")
                .update()
                .await?
        };
        let affected = u32::try_from(affected).unwrap_or(u32::MAX);
        laravel::db::query!(tx, "INSERT INTO consumer_name_correction_logs (actor_user_id, unit_code, old_name, new_name, affected_rows, created_at) VALUES ({actor_user_id}, {unit}, {old_name}, {new_name}, {affected}, NOW())")
            .insert()
            .await?;
        Ok(affected)
    })
    .await;

    match result {
        Ok(affected) => Ok(text(&format!("OK|{affected}"), 200)),
        Err(_) => {
            tracing::error!("Consumer name correction transaction failed");
            Ok(text("ERROR", 500))
        }
    }
}

fn effective_unit(user: &User, session: &Session) -> &'static str {
    if user.can_view_all_units.unwrap_or(false) {
        session
            .get::<String>("ems_active_unit")
            .map(|unit| auth::normalize_unit(&unit))
            .unwrap_or_else(|| auth::normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood")))
    } else {
        auth::normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood"))
    }
}

async fn has_column(table: &str, column: &str) -> laravel::Result<bool> {
    let count: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = {table} AND COLUMN_NAME = {column}")
        .scalar()
        .await?
        .unwrap_or_default();
    Ok(count > 0)
}

fn text(body: &str, status: u16) -> Response {
    Response::new(body.to_owned())
        .with_header("content-type", "text/plain; charset=UTF-8")
        .with_status(status)
}

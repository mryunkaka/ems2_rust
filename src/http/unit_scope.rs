use laravel::db;
use laravel::prelude::{OrAbort, Session};

use crate::models::UserRh;

pub fn hospital() -> &'static str {
    if std::env::var("EMS_HOSPITAL").as_deref() == Ok("alta") {
        "alta"
    } else {
        "roxwood"
    }
}

pub fn hospital_name() -> &'static str {
    if hospital() == "alta" { "Alta" } else { "Roxwood" }
}

pub fn isolated() -> bool {
    std::env::var_os("EMS_HOSPITAL").is_some()
}

pub fn normalize_unit(value: &str) -> &'static str {
    let value = value.split_whitespace().collect::<Vec<_>>().join("_").to_lowercase();
    match value.as_str() {
        "alta" | "rs_alta" | "rumah_sakit_alta" | "hospital_alta" => "alta",
        _ => "roxwood",
    }
}

pub async fn selected(user: &UserRh, requested: Option<&str>) -> laravel::Result<(String, bool)> {
    let id = user.id as i64;
    let row = db::query!("SELECT unit_code,coalesce(can_view_all_units,0) AS all_units FROM user_rh WHERE id={id}")
        .select_one()
        .await?
        .or_abort(403)?;
    let own: Option<String> = row.try_get("unit_code")?;
    let all = !isolated() && user.is_programmer_roxwood() && row.try_get::<i16>("all_units")? == 1;
    if isolated() && requested.is_some_and(|v| !v.is_empty() && v != hospital()) {
        laravel::abort!(403);
    }
    let unit = if all {
        requested.or(own.as_deref()).unwrap_or_default()
    } else {
        own.as_deref().unwrap_or_default()
    };
    Ok((normalize_unit(unit).to_owned(), all))
}

// Query validation discards invalid optional filters. Keep the submitted unit
// so that write_unit can reject it instead of falling back to another unit.
#[laravel::query]
pub struct WriteUnitQuery {
    pub unit: Option<String>,
}

pub async fn write_unit(user: &UserRh, requested: Option<&str>) -> laravel::Result<String> {
    let (unit, _) = selected(user, requested).await?;
    // A stale tab must never redirect a write to the account's home unit.
    if requested.is_some_and(|value| value != unit) {
        laravel::abort!(403);
    }
    Ok(unit)
}

pub async fn selected_account_unit(user: &UserRh, requested: Option<&str>) -> laravel::Result<(String, bool)> {
    let (selected, allowed) = selected(user, requested).await?;
    if allowed && requested.is_some_and(|unit| matches!(unit, "roxwood" | "alta")) {
        return Ok((selected, allowed));
    }
    Ok((user.unit_code.clone().unwrap_or_else(|| "roxwood".into()), allowed))
}

pub async fn selected_in_session(
    user: &UserRh,
    requested: Option<&str>,
    session: &Session,
    remember: bool,
) -> laravel::Result<(String, bool)> {
    let key = format!("ems_active_unit_{}", user.id);
    let stored = session
        .get::<String>(&key)
        .or_else(|| session.get::<String>(&format!("dashboard_unit_{}", user.id)));
    let valid = |unit: &str| matches!(unit, "roxwood" | "alta");
    let requested = requested.filter(|unit| valid(unit));
    let choice = requested.or(stored.as_deref().filter(|unit| valid(unit)));
    let (unit, allowed) = selected_account_unit(user, choice).await?;
    if allowed {
        if (remember && requested.is_some())
            || (requested.is_none() && session.get::<String>(&key).is_none() && stored.is_some())
        {
            session.put(&key, &unit);
            session.forget(&format!("dashboard_unit_{}", user.id));
        }
    } else {
        session.forget(&key);
        session.forget(&format!("dashboard_unit_{}", user.id));
    }
    Ok((unit, allowed))
}

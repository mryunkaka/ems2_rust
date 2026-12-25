use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{OrAbort, Params, Query, Redirect, Valid};
use laravel::validation::invalid;
use serde::Serialize;

use crate::http::middleware::{can_access, normalize_division, normalize_role};
use crate::models::UserRh;

#[laravel::input]
#[validate(authenticated)]
pub struct BlacklistInput {
    #[validate(required, max_length(255))]
    citizen_id: String,
    #[validate(max_length(1000))]
    note: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct BlacklistState {
    active: bool,
}

#[derive(Serialize)]
struct Entry {
    id: i64,
    citizen_id: String,
    unit: String,
    note: Option<String>,
    active: bool,
    created_at: String,
    updated_at: String,
}

#[laravel::query]
pub struct BlacklistFilters {
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<BlacklistFilters>,
    session: laravel::session::Session,
) -> laravel::Result<Page> {
    require_access(&user).await?;
    let (_, _) = crate::http::unit_scope::selected_in_session(&user, filters.unit.as_deref(), &session, true).await?;
    let rows = db::query!(
        r#"SELECT id, consumer_name_key, unit_code, note, is_active,
            TO_CHAR(created_at, 'DD Mon YYYY HH24:MI') AS created_at,
            TO_CHAR(updated_at, 'DD Mon YYYY HH24:MI') AS updated_at
           FROM consumer_blacklist ORDER BY is_active DESC, consumer_name_key ASC"#
    )
    .select()
    .await?;
    let entries = rows
        .into_iter()
        .map(|row| -> laravel::Result<Entry> {
            let active: i16 = row.try_get("is_active")?;
            Ok(Entry {
                id: row.try_get("id")?,
                citizen_id: row.try_get("consumer_name_key")?,
                unit: row.try_get("unit_code")?,
                note: row.try_get("note")?,
                active: active == 1,
                created_at: row.try_get("created_at")?,
                updated_at: row.try_get("updated_at")?,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;
    Ok(inertia::render(
        "ConsumerBlacklist",
        props! { entries, can_manage => true },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    session: laravel::session::Session,
    Valid(form): Valid<BlacklistInput>,
) -> laravel::Result<Redirect> {
    let (unit, _) = crate::http::unit_scope::selected_in_session(&user, None, &session, false).await?;
    save(&user, &unit, None, form).await
}

pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i64>,
    session: laravel::session::Session,
    Valid(form): Valid<BlacklistInput>,
) -> laravel::Result<Redirect> {
    let (unit, _) = crate::http::unit_scope::selected_in_session(&user, None, &session, false).await?;
    save(&user, &unit, Some(id), form).await
}

pub async fn state(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i64>,
    Valid(form): Valid<BlacklistState>,
) -> laravel::Result<Redirect> {
    set_state(&user, id, form.active).await?;
    Ok(Redirect::to("/dashboard/consumer-blacklist").with("status", "Status blacklist berhasil diperbarui."))
}

async fn set_state(user: &UserRh, id: i64, active: bool) -> laravel::Result<()> {
    require_access(user).await?;
    let user_id = user.id as i64;
    let active: i16 = if active { 1 } else { 0 };
    db::query!("UPDATE consumer_blacklist SET is_active={active},updated_by={user_id},updated_at=CURRENT_TIMESTAMP WHERE id={id} RETURNING id")
        .select_one()
        .await?
        .or_abort(404)?;
    Ok(())
}

async fn save(user: &UserRh, unit: &str, id: Option<i64>, form: BlacklistInput) -> laravel::Result<Redirect> {
    require_access(user).await?;
    let citizen_id: String = form
        .citizen_id
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if !(6..=20).contains(&citizen_id.len()) || citizen_id.bytes().all(|c| c.is_ascii_digit()) {
        invalid!(citizen_id => "Citizen ID harus 6–20 huruf atau angka dan mengandung huruf.");
    }
    let note = form.note.map(|n| n.trim().to_owned()).filter(|n| !n.is_empty());
    if note.as_ref().is_some_and(|n| n.chars().count() > 1000) {
        invalid!(note => "Catatan maksimal 1000 karakter.");
    }
    let user_id = user.id as i64;
    if let Some(id) = id {
        db::query!("SELECT id FROM consumer_blacklist WHERE id={id}")
            .select_one()
            .await?
            .or_abort(404)?;
    }
    let duplicate = db::query!(
        r#"SELECT id FROM consumer_blacklist WHERE UPPER(BTRIM(consumer_name_key)) = {citizen_id}
           AND ({id}::bigint IS NULL OR id <> {id}::bigint) LIMIT 1"#
    )
    .select_one()
    .await?;
    if id.is_some() && duplicate.is_some() {
        invalid!(citizen_id => "Citizen ID sudah terdaftar pada blacklist.");
    }
    if let Some(id) = id {
        db::query!(
            r#"UPDATE consumer_blacklist SET unit_code = {unit}, consumer_name = {citizen_id},
           consumer_name_key = {citizen_id}, note = {note}, updated_by = {user_id}, updated_at=CURRENT_TIMESTAMP
           WHERE id = {id}"#
        )
        .statement()
        .await?;
    } else {
        db::query!(
            r#"INSERT INTO consumer_blacklist
           (unit_code, consumer_name, consumer_name_key, note, is_active, created_by, updated_by)
           VALUES ({unit}, {citizen_id}, {citizen_id}, {note}, 1, {user_id}, {user_id})
           ON CONFLICT (consumer_name_key) DO UPDATE SET
             unit_code=EXCLUDED.unit_code, consumer_name=EXCLUDED.consumer_name,
             note=EXCLUDED.note, is_active=1, updated_by=EXCLUDED.updated_by, updated_at=CURRENT_TIMESTAMP"#
        )
        .statement()
        .await?;
    }
    Ok(Redirect::to("/dashboard/consumer-blacklist").with("status", "Blacklist konsumen berhasil disimpan."))
}

async fn require_access(user: &UserRh) -> laravel::Result<()> {
    if normalize_role(&user.role) == "staff" {
        laravel::abort!(403);
    }
    if user.is_programmer_roxwood() {
        return Ok(());
    }
    let row = db::query!("SELECT division FROM user_rh WHERE id={user.id}::bigint")
        .select_one()
        .await?
        .or_abort(403)?;
    let division = normalize_division(&row.try_get::<Option<String>>("division")?.unwrap_or_default());
    if !can_access(&division, "general affair") {
        laravel::abort!(403);
    }
    Ok(())
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyBlacklist {
    action: String,
    id: Option<i64>,
    consumer_name: Option<String>,
    note: Option<String>,
    target_state: Option<String>,
}

pub async fn legacy_action(
    Authenticated(user): Authenticated<UserRh>,
    session: laravel::session::Session,
    Valid(form): Valid<LegacyBlacklist>,
) -> laravel::Result<Redirect> {
    require_access(&user).await?;
    match form.action.as_str() {
        "toggle" => {
            let Some(id) = form.id.filter(|id| *id > 0) else {
                invalid!(id => "Blacklist tidak valid.");
            };
            let active = match form.target_state.as_deref() {
                Some("1") => true,
                Some("0") => false,
                _ => {
                    invalid!(target_state => "Status tidak valid.");
                }
            };
            set_state(&user, id, active).await?;
            Ok(Redirect::to("/dashboard/consumer-blacklist").with("status", "Status blacklist diperbarui."))
        }
        "create" | "update" => {
            let citizen_id = form.consumer_name.unwrap_or_default();
            let id = if form.action == "update" {
                let Some(id) = form.id.filter(|id| *id > 0) else {
                    invalid!(id => "Blacklist tidak valid.");
                };
                Some(id)
            } else {
                None
            };
            let (unit, _) = crate::http::unit_scope::selected_in_session(&user, None, &session, false).await?;
            save(
                &user,
                &unit,
                id,
                BlacklistInput {
                    citizen_id,
                    note: form.note,
                },
            )
            .await
        }
        _ => {
            invalid!(action => "Aksi blacklist tidak valid.");
        }
    }
}

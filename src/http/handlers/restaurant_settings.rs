use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{IntoResponse, Json, OrAbort, Params, Query, Redirect, Response, Valid};
use laravel::validation::invalid;
use serde::Serialize;

use crate::models::UserRh;

#[laravel::input]
#[validate(authenticated)]
pub struct RestaurantInput {
    #[validate(required, max_length(255))]
    restaurant_name: String,
    #[validate(required, max_length(12))]
    price_per_packet: String,
    #[validate(required, max_length(6))]
    tax_percentage: String,
    is_active: bool,
}

#[laravel::query]
pub struct LegacyActionQuery {
    action: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyActionInput {
    id: Option<i32>,
    restaurant_name: Option<String>,
    price_per_packet: Option<String>,
    tax_percentage: Option<String>,
    is_active: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ActiveInput {
    active: bool,
}

#[derive(Serialize)]
struct Restaurant {
    id: i32,
    restaurant_name: String,
    price_per_packet: String,
    tax_percentage: String,
    is_active: bool,
    created_at: String,
}

pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    if !can_manage(&user) {
        laravel::abort!(403);
    }
    let rows = db::query!(
        r#"SELECT id, restaurant_name, price_per_packet::text AS price_per_packet,
             tax_percentage::text AS tax_percentage, is_active,
             TO_CHAR(created_at AT TIME ZONE 'Asia/Jakarta', 'DD Mon YYYY HH24:MI') AS created_at
           FROM restaurant_settings ORDER BY id"#
    )
    .select()
    .await?;
    let restaurants = rows
        .into_iter()
        .map(|row| -> laravel::Result<Restaurant> {
            let active: i16 = row.try_get("is_active")?;
            Ok(Restaurant {
                id: row.try_get("id")?,
                restaurant_name: row.try_get("restaurant_name")?,
                price_per_packet: row.try_get("price_per_packet")?,
                tax_percentage: row.try_get("tax_percentage")?,
                is_active: active == 1,
                created_at: row.try_get("created_at")?,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;
    Ok(inertia::render(
        "RestaurantSettings",
        props! { restaurants, can_manage => can_manage(&user) },
    ))
}

pub async fn legacy_action(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<LegacyActionQuery>,
    Valid(form): Valid<LegacyActionInput>,
) -> laravel::Result<Response> {
    if !can_manage(&user) {
        laravel::abort!(403);
    }
    let action = query.action.as_deref().unwrap_or_default();
    match action {
        "create" | "update" => {
            let name = form.restaurant_name.unwrap_or_default();
            let id = if action == "update" {
                let Some(id) = form.id.filter(|id| *id > 0) else {
                    laravel::abort!(400);
                };
                Some(id)
            } else {
                db::query!("SELECT id FROM restaurant_settings WHERE restaurant_name={name}")
                    .select_one()
                    .await?
                    .map(|row| row.try_get::<i32>("id"))
                    .transpose()?
            };
            save(
                &user,
                id,
                RestaurantInput {
                    restaurant_name: name,
                    price_per_packet: form.price_per_packet.unwrap_or_else(|| "0".into()),
                    tax_percentage: form
                        .tax_percentage
                        .unwrap_or_else(|| if action == "create" { "5".into() } else { "0".into() }),
                    is_active: form.is_active.is_some(),
                },
            )
            .await
            .map(IntoResponse::into_response)
        }
        "toggle" => {
            let active = form.is_active.as_deref() == Some("1");
            let result = set_active(&user, form.id.unwrap_or_default(), active).await?;
            Ok(Json(serde_json::json!({"success":result})).into_response())
        }
        "delete" => {
            let result = remove(&user, form.id.unwrap_or_default()).await?;
            Ok(Json(match result {
                Ok(()) => serde_json::json!({"success":true}),
                Err(message) => serde_json::json!({"success":false,"message":message}),
            })
            .into_response())
        }
        _ => {
            laravel::abort!(400);
        }
    }
}

pub async fn toggle(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    Valid(form): Valid<ActiveInput>,
) -> laravel::Result<Redirect> {
    if !set_active(&user, id, form.active).await? {
        laravel::abort!(404);
    }
    Ok(Redirect::to("/dashboard/restaurant-settings").with("status", "Status restoran diperbarui."))
}

async fn set_active(user: &UserRh, id: i32, active: bool) -> laravel::Result<bool> {
    if !can_manage(user) {
        laravel::abort!(403);
    }
    let active = i16::from(active);
    Ok(
        db::query!("UPDATE restaurant_settings SET is_active={active} WHERE id={id} RETURNING id")
            .select_one()
            .await?
            .is_some(),
    )
}

pub async fn destroy(Authenticated(user): Authenticated<UserRh>, Params(id): Params<i32>) -> laravel::Result<Redirect> {
    match remove(&user, id).await? {
        Ok(()) => Ok(Redirect::to("/dashboard/restaurant-settings").with("status", "Restoran berhasil dihapus.")),
        Err(message) => {
            invalid!(id => message);
        }
    }
}

async fn remove(user: &UserRh, id: i32) -> laravel::Result<Result<(), String>> {
    if !can_manage(user) {
        laravel::abort!(403);
    }
    if id <= 0 {
        return Ok(Err("ID tidak valid.".into()));
    }
    let count: i64 =
        db::query!("SELECT count(*)::bigint AS count FROM restaurant_consumptions WHERE restaurant_id={id}")
            .select_one()
            .await?
            .or_abort(500)?
            .try_get("count")?;
    if count > 0 {
        return Ok(Err(format!(
            "Tidak bisa menghapus! Masih ada {count} data konsumsi yang terkait."
        )));
    }
    let removed = db::query!("DELETE FROM restaurant_settings WHERE id={id} AND NOT EXISTS (SELECT 1 FROM restaurant_consumptions WHERE restaurant_id={id}) RETURNING id")
        .select_one().await?;
    if removed.is_none() {
        return Ok(Err("Restoran tidak ditemukan atau masih digunakan.".into()));
    }
    Ok(Ok(()))
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<RestaurantInput>,
) -> laravel::Result<Redirect> {
    save(&user, None, form).await
}

pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    Valid(form): Valid<RestaurantInput>,
) -> laravel::Result<Redirect> {
    save(&user, Some(id), form).await
}

async fn save(user: &UserRh, id: Option<i32>, form: RestaurantInput) -> laravel::Result<Redirect> {
    if !can_manage(user) {
        laravel::abort!(403);
    }
    let name = form.restaurant_name.trim().to_owned();
    if name.is_empty() || name.chars().count() > 255 {
        invalid!(restaurant_name => "Nama restoran wajib diisi.");
    }
    let Some(price) = hundredths(&form.price_per_packet, 9_999_999_999) else {
        invalid!(price_per_packet => "Harga harus berupa angka positif dengan maksimal dua desimal.");
    };
    let Some(tax) = hundredths(&form.tax_percentage, 10_000) else {
        invalid!(tax_percentage => "Pajak harus antara 0 dan 100 dengan maksimal dua desimal.");
    };
    let active: i16 = if form.is_active { 1 } else { 0 };
    let duplicate = db::query!(
        r#"SELECT id FROM restaurant_settings WHERE LOWER(restaurant_name) = LOWER({name})
           AND ({id}::integer IS NULL OR id <> {id}::integer) LIMIT 1"#
    )
    .select_one()
    .await?;
    if duplicate.is_some() {
        invalid!(restaurant_name => "Nama restoran sudah digunakan.");
    }
    if let Some(id) = id {
        db::query!(r#"SELECT id FROM restaurant_settings WHERE id = {id}"#)
            .select_one()
            .await?
            .or_abort(404)?;
        db::query!(
            r#"UPDATE restaurant_settings SET restaurant_name = {name},
               price_per_packet = {price}::numeric / 100, tax_percentage = {tax}::numeric / 100,
               is_active = {active} WHERE id = {id}"#
        )
        .statement()
        .await?;
    } else {
        db::query!(
            r#"INSERT INTO restaurant_settings (restaurant_name, price_per_packet, tax_percentage, is_active)
               VALUES ({name}, {price}::numeric / 100, {tax}::numeric / 100, {active})"#
        )
        .statement()
        .await?;
    }
    Ok(Redirect::to("/dashboard/restaurant-settings").with("status", "Pengaturan restoran berhasil disimpan."))
}

fn hundredths(value: &str, maximum: i64) -> Option<i64> {
    let value = value.trim();
    let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
    if whole.is_empty()
        || !whole.bytes().all(|c| c.is_ascii_digit())
        || fraction.len() > 2
        || !fraction.bytes().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let whole: i64 = whole.parse().ok()?;
    let fraction: i64 = format!("{fraction:0<2}").parse().ok()?;
    let amount = whole.checked_mul(100)?.checked_add(fraction)?;
    (amount <= maximum).then_some(amount)
}

fn can_manage(user: &UserRh) -> bool {
    let role = user.role.trim().to_ascii_lowercase();
    !role.is_empty() && !matches!(role.as_str(), "staff" | "manager")
}

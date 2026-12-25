use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Params, Query, Redirect, Valid};
use serde::Serialize;

use super::regulation_access;
use crate::models::UserRh;

#[laravel::query]
pub struct PackageFilters {
    #[validate(one_of("roxwood", "alta"))]
    pub unit: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct PackageInput {
    #[validate(one_of("ems-regulations"))]
    pub(crate) return_to: Option<String>,
    #[validate(required, max_length(100))]
    pub(crate) name: String,
    #[validate(required, min_value(0), max_value(2147483647))]
    pub(crate) bandage_qty: i32,
    #[validate(required, min_value(0), max_value(2147483647))]
    pub(crate) ifaks_qty: i32,
    #[validate(required, min_value(0), max_value(2147483647))]
    pub(crate) painkiller_qty: i32,
    #[validate(required, min_value(0), max_value(2147483647))]
    pub(crate) price: i32,
    #[validate(required, one_of("roxwood", "alta"))]
    pub(crate) unit: String,
}

#[derive(Serialize)]
pub struct PharmacyPackage {
    pub(crate) id: i32,
    name: String,
    bandage_qty: i32,
    ifaks_qty: i32,
    painkiller_qty: i32,
    price: i32,
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<PackageFilters>,
    session: laravel::session::Session,
) -> laravel::Result<Page> {
    let all_units = regulation_access::authorize(&user, true).await?;
    let (unit, _) =
        crate::http::unit_scope::selected_in_session(&user, filters.unit.as_deref(), &session, true).await?;
    let packages = packages(&unit).await?;
    Ok(inertia::render(
        "PharmacyPackages",
        props! { packages, unit, can_manage => true, can_choose_unit => all_units },
    ))
}

pub async fn packages(unit: &str) -> laravel::Result<Vec<PharmacyPackage>> {
    let rows = db::query!(
        r#"SELECT id, name, bandage_qty, ifaks_qty, painkiller_qty, price
           FROM packages WHERE COALESCE(unit_code, 'roxwood') = {unit} ORDER BY name, id"#
    )
    .select()
    .await?;
    rows.into_iter()
        .map(|row| {
            Ok(PharmacyPackage {
                id: row.try_get("id")?,
                name: row.try_get("name")?,
                bandage_qty: row.try_get("bandage_qty")?,
                ifaks_qty: row.try_get("ifaks_qty")?,
                painkiller_qty: row.try_get("painkiller_qty")?,
                price: row.try_get("price")?,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<PackageInput>,
) -> laravel::Result<Redirect> {
    insert_package(&user, &form).await?;
    Ok(Redirect::to(&package_destination(&form)).with("status", "Regulasi paket farmasi berhasil ditambahkan."))
}

pub(crate) async fn insert_package(user: &UserRh, form: &PackageInput) -> laravel::Result<i32> {
    let all_units = regulation_access::authorize(user, true).await?;
    if selected_unit(user, Some(&form.unit), all_units) != form.unit {
        laravel::abort!(403);
    }
    let row = db::query!(
        r#"INSERT INTO packages (name, bandage_qty, ifaks_qty, painkiller_qty, price, unit_code)
           VALUES ({form.name}, {form.bandage_qty}, {form.ifaks_qty}, {form.painkiller_qty}, {form.price}, {form.unit}) RETURNING id"#
    )
    .select_one()
    .await?
    .expect("inserted package");
    Ok(row.try_get("id")?)
}

pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    Valid(form): Valid<PackageInput>,
) -> laravel::Result<Redirect> {
    update_package(&user, id, &form).await?;
    Ok(Redirect::to(&package_destination(&form)).with("status", "Regulasi paket farmasi berhasil diperbarui."))
}

pub(crate) async fn update_package(user: &UserRh, id: i32, form: &PackageInput) -> laravel::Result<()> {
    update_package_with_access(user, id, form, true).await
}

pub(crate) async fn update_package_with_access(
    user: &UserRh,
    id: i32,
    form: &PackageInput,
    exclude_trainee: bool,
) -> laravel::Result<()> {
    let all_units = regulation_access::authorize(user, exclude_trainee).await?;
    if selected_unit(user, Some(&form.unit), all_units) != form.unit {
        laravel::abort!(403);
    }
    let exists =
        db::query!(r#"SELECT id FROM packages WHERE id = {id} AND COALESCE(unit_code, 'roxwood') = {form.unit}"#)
            .select_one()
            .await?;
    if exists.is_none() {
        laravel::abort!(404);
    }
    db::query!(
        r#"UPDATE packages SET name = {form.name}, bandage_qty = {form.bandage_qty},
               ifaks_qty = {form.ifaks_qty}, painkiller_qty = {form.painkiller_qty}, price = {form.price}
           WHERE id = {id} AND COALESCE(unit_code, 'roxwood') = {form.unit}"#
    )
    .statement()
    .await?;

    Ok(())
}

fn package_destination(form: &PackageInput) -> String {
    let page = if form.return_to.as_deref() == Some("ems-regulations") {
        "ems-regulations"
    } else {
        "pharmacy-packages"
    };
    format!("/dashboard/{page}?unit={}", form.unit)
}

pub fn selected_unit(user: &UserRh, requested: Option<&str>, all_units: bool) -> String {
    let own_unit = user.unit_code.as_deref().unwrap_or("roxwood");
    if all_units {
        requested
            .filter(|unit| matches!(*unit, "roxwood" | "alta"))
            .unwrap_or(own_unit)
            .to_owned()
    } else {
        own_unit.to_owned()
    }
}

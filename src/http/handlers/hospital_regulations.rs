use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::Query;
use laravel::session::Session;
use serde::Serialize;

use crate::models::UserRh;

#[laravel::query]
pub struct RegulationsQuery {
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
}

#[derive(Serialize)]
struct MedicalRate {
    id: i32,
    category: String,
    name: String,
    location: Option<String>,
    cash: i32,
    cash_max: i32,
    billing: i32,
    billing_max: i32,
    duration: Option<i32>,
    notes: Option<String>,
}

#[derive(Serialize)]
struct Package {
    id: i32,
    name: String,
    price: i32,
    bandage: i32,
    ifaks: i32,
    painkiller: i32,
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<RegulationsQuery>,
    session: Session,
) -> laravel::Result<Page> {
    let (unit, can_choose_unit) =
        crate::http::unit_scope::selected_in_session(&user, filters.unit.as_deref(), &session, true).await?;
    let rates = db::query!(
        r#"SELECT id, category, name, location, cash_amount, cash_max_amount, billing_amount,
           billing_max_amount, duration_minutes, notes FROM medical_regulations
           WHERE COALESCE(is_active, 1) <> 0 ORDER BY id"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| -> laravel::Result<MedicalRate> {
        Ok(MedicalRate {
            id: row.try_get("id")?,
            category: row.try_get("category")?,
            name: row.try_get("name")?,
            location: row.try_get("location")?,
            cash: row.try_get("cash_amount")?,
            cash_max: row.try_get("cash_max_amount")?,
            billing: row.try_get("billing_amount")?,
            billing_max: row.try_get("billing_max_amount")?,
            duration: row.try_get("duration_minutes")?,
            notes: row.try_get("notes")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let packages = db::query!(
        r#"SELECT id, name, price, bandage_qty, ifaks_qty, painkiller_qty FROM packages
           WHERE LOWER(COALESCE(unit_code, 'roxwood')) = LOWER({unit}) ORDER BY id"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| -> laravel::Result<Package> {
        Ok(Package {
            id: row.try_get("id")?,
            name: row.try_get("name")?,
            price: row.try_get("price")?,
            bandage: row.try_get("bandage_qty")?,
            ifaks: row.try_get("ifaks_qty")?,
            painkiller: row.try_get("painkiller_qty")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    Ok(inertia::render(
        "HospitalRegulations",
        props! { rates, packages, unit, can_choose_unit },
    ))
}

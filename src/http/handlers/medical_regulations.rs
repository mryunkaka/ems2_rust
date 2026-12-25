use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Params, Redirect, Valid};
use laravel::validation::invalid;
use serde::Serialize;

use super::regulation_access;
use crate::models::UserRh;

#[laravel::input]
#[validate(authenticated)]
pub struct RegulationInput {
    #[validate(one_of("ems-regulations"))]
    pub(crate) return_to: Option<String>,
    #[validate(one_of("roxwood", "alta"))]
    pub(crate) return_unit: Option<String>,
    #[validate(required, max_length(50))]
    pub(crate) category: String,
    #[validate(max_length(50))]
    pub(crate) code: Option<String>,
    #[validate(required, max_length(100))]
    pub(crate) name: String,
    #[validate(max_length(50))]
    pub(crate) location: Option<String>,
    #[validate(min_value(0))]
    pub(crate) cash_amount: i32,
    #[validate(min_value(0))]
    pub(crate) cash_max_amount: i32,
    #[validate(min_value(0))]
    pub(crate) billing_amount: i32,
    #[validate(min_value(0))]
    pub(crate) billing_max_amount: i32,
    #[validate(min_value(0))]
    pub(crate) duration_minutes: Option<i32>,
    pub(crate) notes: Option<String>,
    pub(crate) is_active: bool,
}

#[derive(Serialize)]
pub struct MedicalRegulation {
    pub(crate) id: i32,
    category: String,
    code: String,
    name: String,
    location: Option<String>,
    price_type: String,
    price_min: i32,
    price_max: i32,
    cash_amount: i32,
    cash_max_amount: i32,
    billing_amount: i32,
    billing_max_amount: i32,
    payment_type: String,
    duration_minutes: Option<i32>,
    notes: Option<String>,
    is_active: bool,
}

pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    regulation_access::authorize(&user, false).await?;
    let regulations = regulations().await?;
    Ok(inertia::render(
        "MedicalRegulations",
        props! { regulations, can_manage => true },
    ))
}

pub async fn regulations() -> laravel::Result<Vec<MedicalRegulation>> {
    let rows = db::query!(
        r#"SELECT id, category, code, name, location, price_type, price_min, price_max,
                  cash_amount, cash_max_amount, billing_amount, billing_max_amount, payment_type,
                  duration_minutes, notes, COALESCE(is_active, 1) <> 0 AS is_active
           FROM medical_regulations ORDER BY category, name, id"#
    )
    .select()
    .await?;
    rows.into_iter()
        .map(|row| {
            Ok(MedicalRegulation {
                id: row.try_get("id")?,
                category: row.try_get("category")?,
                code: row.try_get("code")?,
                name: row.try_get("name")?,
                location: row.try_get("location")?,
                price_type: row.try_get("price_type")?,
                price_min: row.try_get("price_min")?,
                price_max: row.try_get("price_max")?,
                cash_amount: row.try_get("cash_amount")?,
                cash_max_amount: row.try_get("cash_max_amount")?,
                billing_amount: row.try_get("billing_amount")?,
                billing_max_amount: row.try_get("billing_max_amount")?,
                payment_type: row.try_get("payment_type")?,
                duration_minutes: row.try_get("duration_minutes")?,
                notes: row.try_get("notes")?,
                is_active: row.try_get("is_active")?,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<RegulationInput>,
) -> laravel::Result<Redirect> {
    let destination = regulation_destination(&form);
    insert_regulation(&user, form).await?;
    Ok(Redirect::to(&destination).with("status", "Regulasi medis berhasil ditambahkan."))
}

pub(crate) async fn insert_regulation(user: &UserRh, mut form: RegulationInput) -> laravel::Result<i32> {
    regulation_access::authorize(user, false).await?;
    normalize_ranges(&mut form);
    validate_prices(&form)?;
    let code = form
        .code
        .as_deref()
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .map(str::to_ascii_uppercase)
        .unwrap_or_else(|| suggested_code(&form));
    if !code
        .bytes()
        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
    {
        invalid!(code => "Kode hanya boleh berisi huruf kapital, angka, dan underscore.");
    }
    if code.is_empty() {
        invalid!(name => "Nama dan kategori harus menghasilkan kode yang valid.");
    }
    let price_type = price_type(&form);
    let payment_type = payment_type(&form);
    let price_min = form.cash_amount + form.billing_amount;
    let price_max = if price_type == "RANGE" {
        form.cash_max_amount + form.billing_max_amount
    } else {
        0
    };
    let inserted = db::query!(
        r#"INSERT INTO medical_regulations
           (category, code, name, location, price_type, price_min, price_max, cash_amount, cash_max_amount,
            billing_amount, billing_max_amount, payment_type, duration_minutes, notes, is_active)
           VALUES ({form.category}, {code}, {form.name}, {form.location}, {price_type}, {price_min}, {price_max},
                   {form.cash_amount}, {form.cash_max_amount}, {form.billing_amount}, {form.billing_max_amount},
                   {payment_type}, {form.duration_minutes}, {form.notes}, CASE WHEN {form.is_active} THEN 1 ELSE 0 END)
           ON CONFLICT (code) DO NOTHING RETURNING id"#
    )
    .select_one()
    .await?;
    if inserted.is_none() {
        invalid!(name => "Kode regulasi dari kategori, nama, dan lokasi sudah digunakan.");
    }
    Ok(inserted.unwrap().try_get("id")?)
}

pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    Valid(form): Valid<RegulationInput>,
) -> laravel::Result<Redirect> {
    let destination = regulation_destination(&form);
    update_regulation(&user, id, form).await?;
    Ok(Redirect::to(&destination).with("status", "Regulasi medis berhasil diperbarui."))
}

pub(crate) async fn update_regulation(user: &UserRh, id: i32, mut form: RegulationInput) -> laravel::Result<()> {
    regulation_access::authorize(user, false).await?;
    normalize_ranges(&mut form);
    validate_prices(&form)?;
    let price_type = price_type(&form);
    let payment_type = payment_type(&form);
    let price_min = form.cash_amount + form.billing_amount;
    let price_max = if price_type == "RANGE" {
        form.cash_max_amount + form.billing_max_amount
    } else {
        0
    };
    let updated = db::query!(
        r#"UPDATE medical_regulations SET category = {form.category}, name = {form.name}, location = {form.location},
               price_type = {price_type}, price_min = {price_min}, price_max = {price_max},
               cash_amount = {form.cash_amount}, cash_max_amount = {form.cash_max_amount},
               billing_amount = {form.billing_amount}, billing_max_amount = {form.billing_max_amount},
               payment_type = {payment_type}, duration_minutes = {form.duration_minutes}, notes = {form.notes},
               is_active = CASE WHEN {form.is_active} THEN 1 ELSE 0 END
           WHERE id = {id} RETURNING id"#
    )
    .select_one()
    .await?;
    if updated.is_none() {
        laravel::abort!(404);
    }
    Ok(())
}

fn regulation_destination(form: &RegulationInput) -> String {
    if form.return_to.as_deref() == Some("ems-regulations") {
        format!(
            "/dashboard/ems-regulations?unit={}",
            form.return_unit.as_deref().unwrap_or("roxwood")
        )
    } else {
        "/dashboard/medical-regulations".to_owned()
    }
}

fn normalize_ranges(form: &mut RegulationInput) {
    if form.cash_max_amount > 0 || form.billing_max_amount > 0 {
        if form.cash_max_amount == 0 {
            form.cash_max_amount = form.cash_amount;
        }
        if form.billing_max_amount == 0 {
            form.billing_max_amount = form.billing_amount;
        }
    }
}

fn validate_prices(form: &RegulationInput) -> laravel::Result<()> {
    if i64::from(form.cash_amount) + i64::from(form.billing_amount) > i64::from(i32::MAX)
        || i64::from(form.cash_max_amount) + i64::from(form.billing_max_amount) > i64::from(i32::MAX)
    {
        invalid!(cash_amount => "Jumlah harga melebihi batas yang didukung.");
    }
    if (form.cash_max_amount > 0 && form.cash_max_amount < form.cash_amount)
        || (form.billing_max_amount > 0 && form.billing_max_amount < form.billing_amount)
    {
        invalid!(cash_max_amount => "Harga maksimum harus sama atau lebih besar dari harga minimum.");
    }
    Ok(())
}

fn price_type(form: &RegulationInput) -> &'static str {
    if form.cash_max_amount > 0 || form.billing_max_amount > 0 {
        "RANGE"
    } else {
        "FIXED"
    }
}

fn payment_type(form: &RegulationInput) -> &'static str {
    if form.billing_amount > 0 || form.billing_max_amount > 0 {
        "BILLING"
    } else {
        "CASH"
    }
}

fn suggested_code(form: &RegulationInput) -> String {
    [
        Some(form.category.as_str()),
        Some(form.name.as_str()),
        form.location.as_deref(),
    ]
    .into_iter()
    .flatten()
    .map(|part| {
        part.split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|word| !word.is_empty())
            .map(str::to_ascii_uppercase)
            .collect::<Vec<_>>()
            .join("_")
    })
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join("_")
    .chars()
    .take(50)
    .collect()
}

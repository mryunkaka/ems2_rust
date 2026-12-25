use laravel::auth::Authenticated;
use laravel::inertia::{self, Page, props};
use laravel::prelude::Query;

use super::{medical_regulations, pharmacy_packages, regulation_access};
use crate::models::UserRh;

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<pharmacy_packages::PackageFilters>,
    session: laravel::session::Session,
) -> laravel::Result<Page> {
    let all_units = regulation_access::authorize(&user, true).await?;
    let (unit, _) =
        crate::http::unit_scope::selected_in_session(&user, filters.unit.as_deref(), &session, true).await?;
    let packages = pharmacy_packages::packages(&unit).await?;
    let regulations = medical_regulations::regulations().await?;

    Ok(inertia::render(
        "EmsRegulations",
        props! { packages, regulations, unit, can_choose_unit => all_units },
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyRegulation {
    #[validate(required)]
    action: String,
    id: Option<i32>,
    name: Option<String>,
    category: Option<String>,
    code: Option<String>,
    location: Option<String>,
    bandage_qty: Option<i32>,
    ifaks_qty: Option<i32>,
    painkiller_qty: Option<i32>,
    price: Option<i32>,
    cash_amount: Option<i32>,
    cash_max_amount: Option<i32>,
    billing_amount: Option<i32>,
    billing_max_amount: Option<i32>,
    price_type: Option<String>,
    price_min: Option<i32>,
    price_max: Option<i32>,
    payment_type: Option<String>,
    duration_minutes: Option<String>,
    notes: Option<String>,
    is_active: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum LegacyPage {
    Combined,
    Pharmacy,
    Medical,
}

pub async fn legacy_combined(
    Authenticated(user): Authenticated<UserRh>,
    session: laravel::session::Session,
    laravel::prelude::Valid(form): laravel::prelude::Valid<LegacyRegulation>,
) -> laravel::Result<laravel::prelude::Json<serde_json::Value>> {
    legacy_action(&user, form, &session, LegacyPage::Combined).await
}

pub async fn legacy_pharmacy(
    Authenticated(user): Authenticated<UserRh>,
    session: laravel::session::Session,
    laravel::prelude::Valid(form): laravel::prelude::Valid<LegacyRegulation>,
) -> laravel::Result<laravel::prelude::Json<serde_json::Value>> {
    legacy_action(&user, form, &session, LegacyPage::Pharmacy).await
}

pub async fn legacy_medical(
    Authenticated(user): Authenticated<UserRh>,
    session: laravel::session::Session,
    laravel::prelude::Valid(form): laravel::prelude::Valid<LegacyRegulation>,
) -> laravel::Result<laravel::prelude::Json<serde_json::Value>> {
    legacy_action(&user, form, &session, LegacyPage::Medical).await
}

async fn legacy_action(
    user: &UserRh,
    form: LegacyRegulation,
    session: &laravel::session::Session,
    page: LegacyPage,
) -> laravel::Result<laravel::prelude::Json<serde_json::Value>> {
    use laravel::prelude::Json;
    use laravel::validation::invalid;
    use serde_json::json;

    regulation_access::authorize(user, page == LegacyPage::Pharmacy).await?;
    let (unit, _) = crate::http::unit_scope::selected_in_session(user, None, session, false).await?;
    let action = form.action.as_str();
    if (page != LegacyPage::Medical && action == "update_package")
        || (page == LegacyPage::Pharmacy && action == "create_package")
    {
        let name = form.name.unwrap_or_default().trim().to_owned();
        let quantities = [
            form.bandage_qty.unwrap_or(0),
            form.ifaks_qty.unwrap_or(0),
            form.painkiller_qty.unwrap_or(0),
            form.price.unwrap_or(0),
        ];
        if name.is_empty() || name.chars().count() > 100 || quantities.iter().any(|n| *n < 0) {
            invalid!(name => "Nama atau jumlah paket tidak valid.");
        }
        let package = pharmacy_packages::PackageInput {
            return_to: None,
            name,
            bandage_qty: quantities[0],
            ifaks_qty: quantities[1],
            painkiller_qty: quantities[2],
            price: quantities[3],
            unit: unit.clone(),
        };
        if action == "create_package" {
            let id = pharmacy_packages::insert_package(user, &package).await?;
            let item = pharmacy_packages::packages(&unit)
                .await?
                .into_iter()
                .find(|p| p.id == id);
            return Ok(Json(json!({"success": true, "item": item})));
        }
        let Some(id) = form.id.filter(|id| *id > 0) else {
            invalid!(id => "Paket tidak valid.");
        };
        pharmacy_packages::update_package_with_access(user, id, &package, page != LegacyPage::Combined).await?;
        return Ok(Json(json!({"success": true})));
    }

    if page == LegacyPage::Combined && action == "update_regulation" {
        let Some(id) = form.id.filter(|id| *id > 0) else {
            invalid!(id => "Regulasi tidak valid.");
        };
        let category = form.category.unwrap_or_default().trim().to_owned();
        let name = form.name.unwrap_or_default().trim().to_owned();
        let location = optional_text(form.location);
        let notes = optional_text(form.notes);
        let price_type = form.price_type.unwrap_or_default();
        let payment_type = form.payment_type.unwrap_or_default();
        let min = form.price_min.unwrap_or(0);
        let max = form.price_max.unwrap_or(0);
        if category.is_empty()
            || category.chars().count() > 50
            || name.is_empty()
            || name.chars().count() > 100
            || location.as_ref().is_some_and(|v| v.chars().count() > 50)
            || !matches!(price_type.as_str(), "FIXED" | "RANGE")
            || !matches!(payment_type.as_str(), "CASH" | "INVOICE" | "BILLING")
            || min < 0
            || max < 0
            || (price_type == "RANGE" && max < min)
        {
            invalid!(name => "Data regulasi tidak valid.");
        }
        let duration = optional_number(form.duration_minutes)?;
        let active: i16 = if form.is_active.is_some() { 1 } else { 0 };
        let updated = laravel::db::query!(
            r#"UPDATE medical_regulations SET category={category}, name={name}, location={location},
               price_type={price_type}, price_min={min}, price_max={max}, payment_type={payment_type},
               duration_minutes={duration}, notes={notes}, is_active={active} WHERE id={id} RETURNING id"#
        )
        .select_one()
        .await?;
        if updated.is_none() {
            laravel::abort!(404);
        }
        return Ok(Json(json!({"success": true})));
    }

    if page != LegacyPage::Pharmacy
        && page != LegacyPage::Combined
        && matches!(action, "create_regulation" | "update_regulation")
    {
        let category = form.category.unwrap_or_default().trim().to_owned();
        let name = form.name.unwrap_or_default().trim().to_owned();
        if category.is_empty() || category.chars().count() > 50 || name.is_empty() || name.chars().count() > 100 {
            invalid!(name => "Kategori atau nama regulasi tidak valid.");
        }
        let values = [
            form.cash_amount.unwrap_or(0),
            form.cash_max_amount.unwrap_or(0),
            form.billing_amount.unwrap_or(0),
            form.billing_max_amount.unwrap_or(0),
        ];
        if values.iter().any(|v| *v < 0) {
            invalid!(cash_amount => "Harga tidak boleh negatif.");
        }
        let code = optional_text(form.code);
        let location = optional_text(form.location);
        if code.as_ref().is_some_and(|v| v.chars().count() > 50)
            || location.as_ref().is_some_and(|v| v.chars().count() > 50)
        {
            invalid!(name => "Kode atau lokasi terlalu panjang.");
        }
        let regulation = medical_regulations::RegulationInput {
            return_to: None,
            return_unit: None,
            category,
            code,
            name,
            location,
            cash_amount: values[0],
            cash_max_amount: values[1],
            billing_amount: values[2],
            billing_max_amount: values[3],
            duration_minutes: optional_number(form.duration_minutes)?,
            notes: optional_text(form.notes),
            is_active: form.is_active.is_some(),
        };
        if action == "create_regulation" {
            let id = medical_regulations::insert_regulation(user, regulation).await?;
            let item = medical_regulations::regulations()
                .await?
                .into_iter()
                .find(|r| r.id == id);
            return Ok(Json(json!({"success": true, "item": item})));
        }
        let Some(id) = form.id.filter(|id| *id > 0) else {
            invalid!(id => "Regulasi tidak valid.");
        };
        medical_regulations::update_regulation(user, id, regulation).await?;
        return Ok(Json(json!({"success": true})));
    }
    invalid!(action => "Aksi tidak valid.");
}

fn optional_text(value: Option<String>) -> Option<String> {
    value.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty())
}

fn optional_number(value: Option<String>) -> laravel::Result<Option<i32>> {
    use laravel::validation::invalid;
    let Some(value) = optional_text(value) else {
        return Ok(None);
    };
    match value.parse::<i32>() {
        Ok(n) if n >= 0 => Ok(Some(n)),
        _ => {
            invalid!(duration_minutes => "Durasi tidak valid.");
        }
    }
}

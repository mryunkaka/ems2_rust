use laravel::prelude::*;
use sha2::{Digest, Sha256};

use crate::authorization::{can_access_pharmacy_recap, can_enter_manual_pharmacy};
use crate::http::handlers::auth;
use crate::models::User;

#[laravel::input]
pub struct StoreManualPharmacySale {
    tx_token: String,
    transaction_date: String,
    consumer_name: String,
    medic_user_id: i64,
    medic_name: String,
    package_ids: Vec<i64>,
    custom_package: bool,
}

#[derive(laravel::db::FromRow)]
struct Medic {
    id: i64,
    full_name: Option<String>,
    position: Option<String>,
}

#[derive(laravel::db::FromRow)]
struct Package {
    id: i64,
    name: String,
    price: i64,
    bandage_qty: i32,
    ifaks_qty: i32,
    painkiller_qty: i32,
}

struct SaleRow<'a> {
    consumer: &'a str,
    medic_name: &'a str,
    medic_id: i64,
    medic_position: &'a str,
    unit: &'a str,
    package_id: i64,
    package_name: &'a str,
    price: i64,
    bandage: i32,
    ifaks: i32,
    painkiller: i32,
    note: &'a str,
    created_at: &'a str,
    tx_hash: &'a str,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    session: Session,
    request: Request,
) -> laravel::Result<Json<serde_json::Value>> {
    if !can_access_pharmacy_recap(user.position.as_deref())
        || !can_enter_manual_pharmacy(user.division.as_deref())
        || auth::user_is_on_cuti(user.id).await?
    {
        laravel::abort!(403, "Akses input manual rekap farmasi ditolak.");
    }

    let input: StoreManualPharmacySale = request.parse()?;
    let expected_token = session.get::<String>("manual_farmasi_token");
    if expected_token.as_deref() != Some(input.tx_token.trim()) || input.tx_token.len() != 64 {
        laravel::abort!(419, "Permintaan input manual tidak valid atau sudah diproses.");
    }
    session.forget("manual_farmasi_token");

    let date_format = time::format_description::parse_borrowed::<1>("[year]-[month]-[day]")
        .map_err(|_| laravel::Error::msg("Format tanggal tidak tersedia"))?;
    let transaction_date = time::Date::parse(&input.transaction_date, &date_format)
        .ok()
        .filter(|date| date.format(&date_format).ok().as_deref() == Some(input.transaction_date.as_str()))
        .ok_or_else(|| laravel::Error::msg("Format tanggal transaksi tidak valid"))?;

    let consumer_name = normalize_citizen_id(&input.consumer_name);
    if !looks_like_citizen_id(&consumer_name) {
        laravel::abort!(422, "Citizen ID konsumen tidak valid.");
    }
    let medic_name = input.medic_name.trim();
    if input.medic_user_id <= 0 || medic_name.is_empty() {
        laravel::abort!(422, "Nama medis wajib dipilih dari autocomplete.");
    }
    let package_ids = input.package_ids;
    if package_ids.is_empty()
        || package_ids.len() > if input.custom_package { 3 } else { 1 }
        || package_ids.iter().any(|id| *id <= 0)
        || package_ids
            .iter()
            .copied()
            .collect::<std::collections::HashSet<_>>()
            .len()
            != package_ids.len()
    {
        laravel::abort!(422, "Pilihan paket manual tidak valid.");
    }

    let unit = effective_unit(&user, &session);
    let user_has_unit = has_column("user_rh", "unit_code").await?;
    let medic = if user_has_unit {
        laravel::db::query!("SELECT id, full_name, position FROM user_rh WHERE id = {input.medic_user_id} AND is_active = 1 AND COALESCE(unit_code, 'roxwood') = {unit} LIMIT 1")
            .select_one_as::<Medic>()
            .await?
    } else {
        laravel::db::query!(
            "SELECT id, full_name, position FROM user_rh WHERE id = {input.medic_user_id} AND is_active = 1 LIMIT 1"
        )
        .select_one_as::<Medic>()
        .await?
    };
    let Some(medic) = medic else {
        laravel::abort!(422, "Data medis tidak ditemukan atau tidak aktif pada unit ini.");
    };
    let stored_medic_name = medic.full_name.as_deref().unwrap_or_default().trim();
    if !stored_medic_name.eq_ignore_ascii_case(medic_name) {
        laravel::abort!(422, "Nama medis tidak sesuai dengan data yang dipilih.");
    }
    let medic_position = position_label(medic.position.as_deref().unwrap_or_default());

    let packages_have_unit = has_column("packages", "unit_code").await?;
    let mut packages = Vec::with_capacity(package_ids.len());
    for package_id in &package_ids {
        let package = if packages_have_unit {
            laravel::db::query!("SELECT id, name, price, bandage_qty, ifaks_qty, painkiller_qty FROM packages WHERE id = {package_id} AND COALESCE(unit_code, 'roxwood') = {unit} LIMIT 1")
                .select_one_as::<Package>()
                .await?
        } else {
            laravel::db::query!("SELECT id, name, price, bandage_qty, ifaks_qty, painkiller_qty FROM packages WHERE id = {package_id} LIMIT 1")
                .select_one_as::<Package>()
                .await?
        };
        if let Some(package) = package {
            packages.push(package);
        }
    }
    if packages.len() != package_ids.len() {
        laravel::abort!(422, "Ada paket yang tidak ditemukan pada unit aktif.");
    }

    let sales_have_unit = has_column("sales", "unit_code").await?;
    let sales_have_note = has_column("sales", "keterangan").await?;
    let local_now = time::OffsetDateTime::now_utc() + time::Duration::hours(7);
    let created_at = format!(
        "{} {:02}:{:02}:{:02}",
        transaction_date,
        local_now.hour(),
        local_now.minute(),
        local_now.second()
    );
    let created_at_date = transaction_date.to_string();
    let note = format!(
        "Input manual rekap farmasi dari halaman konsumen oleh {}",
        user.full_name.trim()
    );
    let medic_id = medic.id;
    let stored_medic_name = stored_medic_name.to_owned();
    let unit_column = sales_have_unit;
    let note_column = sales_have_note;
    let custom_package = input.custom_package;
    let token = input.tx_token;

    let inserted = laravel::db::transaction(async |tx| {
        let duplicate: i64 = if unit_column {
            laravel::db::query!(tx, "SELECT COUNT(*) AS total FROM sales WHERE DATE(created_at) = {created_at_date} AND unit_code = {unit} AND UPPER(REPLACE(REPLACE(REPLACE(REPLACE(TRIM(consumer_name), ' ', ''), '-', ''), '.', ''), '/', '')) = {consumer_name}")
                .scalar().await?.unwrap_or_default()
        } else {
            laravel::db::query!(tx, "SELECT COUNT(*) AS total FROM sales WHERE DATE(created_at) = {created_at_date} AND UPPER(REPLACE(REPLACE(REPLACE(REPLACE(TRIM(consumer_name), ' ', ''), '-', ''), '.', ''), '/', '')) = {consumer_name}")
                .scalar().await?.unwrap_or_default()
        };
        if duplicate > 0 {
            return Ok(false);
        }

        if custom_package {
            let first = packages.first().expect("validated non-empty package set");
            let package_id = first.id;
            let package_name = "Paket Custom";
            let price = packages.iter().map(|package| package.price).sum::<i64>();
            let bandage = packages.iter().map(|package| package.bandage_qty).sum::<i32>();
            let ifaks = packages.iter().map(|package| package.ifaks_qty).sum::<i32>();
            let painkiller = packages.iter().map(|package| package.painkiller_qty).sum::<i32>();
            let tx_hash = hash_sha256(&format!("{token}|manual-custom|{medic_id}"));
            insert_sale(tx, unit_column, note_column, &SaleRow {
                consumer: &consumer_name,
                medic_name: &stored_medic_name,
                medic_id,
                medic_position: &medic_position,
                unit,
                package_id,
                package_name,
                price,
                bandage,
                ifaks,
                painkiller,
                note: &note,
                created_at: &created_at,
                tx_hash: &tx_hash,
            }).await?;
        } else {
            let package = packages.first().expect("validated package");
            let tx_hash = hash_sha256(&format!("{token}|manual|{}|{medic_id}", package.id));
            insert_sale(tx, unit_column, note_column, &SaleRow {
                consumer: &consumer_name,
                medic_name: &stored_medic_name,
                medic_id,
                medic_position: &medic_position,
                unit,
                package_id: package.id,
                package_name: &package.name,
                price: package.price,
                bandage: package.bandage_qty,
                ifaks: package.ifaks_qty,
                painkiller: package.painkiller_qty,
                note: &note,
                created_at: &created_at,
                tx_hash: &tx_hash,
            }).await?;
        }
        Ok(true)
    }).await?;

    if !inserted {
        laravel::abort!(
            409,
            "Citizen ID konsumen sudah memiliki transaksi pada tanggal tersebut."
        );
    }
    let mut next_token = [0_u8; 32];
    getrandom::fill(&mut next_token)
        .map_err(|_| laravel::Error::msg("Token transaksi manual berikutnya tidak tersedia"))?;
    let next_token = next_token.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
    session.put("manual_farmasi_token", next_token.clone());
    Ok(Json(serde_json::json!({
        "success": true,
        "message": "Input manual rekap farmasi berhasil disimpan.",
        "manualTxToken": next_token,
    })))
}

async fn insert_sale(
    tx: &mut laravel::db::AnyTransaction<'_>,
    unit_column: bool,
    note_column: bool,
    sale: &SaleRow<'_>,
) -> laravel::Result<()> {
    match (unit_column, note_column) {
        (true, true) => {
            laravel::db::query!(tx, "INSERT INTO sales (consumer_name, medic_name, medic_user_id, medic_jabatan, unit_code, package_id, package_name, price, qty_bandage, qty_ifaks, qty_painkiller, keterangan, created_at, tx_hash) VALUES ({sale.consumer}, {sale.medic_name}, {sale.medic_id}, {sale.medic_position}, {sale.unit}, {sale.package_id}, {sale.package_name}, {sale.price}, {sale.bandage}, {sale.ifaks}, {sale.painkiller}, {sale.note}, {sale.created_at}, {sale.tx_hash})").insert().await?;
        }
        (true, false) => {
            laravel::db::query!(tx, "INSERT INTO sales (consumer_name, medic_name, medic_user_id, medic_jabatan, unit_code, package_id, package_name, price, qty_bandage, qty_ifaks, qty_painkiller, created_at, tx_hash) VALUES ({sale.consumer}, {sale.medic_name}, {sale.medic_id}, {sale.medic_position}, {sale.unit}, {sale.package_id}, {sale.package_name}, {sale.price}, {sale.bandage}, {sale.ifaks}, {sale.painkiller}, {sale.created_at}, {sale.tx_hash})").insert().await?;
        }
        (false, true) => {
            laravel::db::query!(tx, "INSERT INTO sales (consumer_name, medic_name, medic_user_id, medic_jabatan, package_id, package_name, price, qty_bandage, qty_ifaks, qty_painkiller, keterangan, created_at, tx_hash) VALUES ({sale.consumer}, {sale.medic_name}, {sale.medic_id}, {sale.medic_position}, {sale.package_id}, {sale.package_name}, {sale.price}, {sale.bandage}, {sale.ifaks}, {sale.painkiller}, {sale.note}, {sale.created_at}, {sale.tx_hash})").insert().await?;
        }
        (false, false) => {
            laravel::db::query!(tx, "INSERT INTO sales (consumer_name, medic_name, medic_user_id, medic_jabatan, package_id, package_name, price, qty_bandage, qty_ifaks, qty_painkiller, created_at, tx_hash) VALUES ({sale.consumer}, {sale.medic_name}, {sale.medic_id}, {sale.medic_position}, {sale.package_id}, {sale.package_name}, {sale.price}, {sale.bandage}, {sale.ifaks}, {sale.painkiller}, {sale.created_at}, {sale.tx_hash})").insert().await?;
        }
    }
    Ok(())
}

async fn has_column(table: &str, column: &str) -> laravel::Result<bool> {
    let count: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = {table} AND COLUMN_NAME = {column}")
        .scalar().await?.unwrap_or_default();
    Ok(count > 0)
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

fn normalize_citizen_id(value: &str) -> String {
    value
        .trim()
        .to_ascii_uppercase()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect()
}

fn looks_like_citizen_id(value: &str) -> bool {
    (6..=20).contains(&value.len())
        && !value.chars().all(|ch| ch.is_ascii_digit())
        && value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() && !ch.is_ascii_lowercase())
}

fn position_label(value: &str) -> String {
    match auth::normalize_position(Some(value)).as_str() {
        "co_asst" => "Co. Asst".to_owned(),
        "general_practitioner" => "Dokter Umum".to_owned(),
        "specialist" => "Dokter Spesialis".to_owned(),
        "" => "-".to_owned(),
        _ => value.to_owned(),
    }
}

fn hash_sha256(value: &str) -> String {
    Sha256::digest(value.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

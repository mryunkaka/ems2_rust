pub mod daily_advice;
use futures_util::{SinkExt, StreamExt};
use laravel::auth::Authenticated;
use laravel::db;
use laravel::http::Download;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::Value;
use tokio::time::{Duration, timeout};
use tokio_tungstenite::{connect_async, tungstenite::Message};

use crate::models::UserRh;

#[laravel::query]
pub struct PharmacyUnitQuery {
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
}

#[laravel::query]
pub struct PharmacySummaryFilters {
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
    #[validate(one_of("0", "1"))]
    show_all: Option<String>,
    #[validate(max_length(100))]
    search: Option<String>,
    #[validate(date)]
    from: Option<String>,
    #[validate(date)]
    to: Option<String>,
    #[validate(one_of(
        "today",
        "yesterday",
        "last7",
        "week1",
        "week2",
        "week3",
        "week4",
        "month1",
        "custom"
    ))]
    range: Option<String>,
}

#[laravel::query]
pub struct PharmacyEligibilityQuery {
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
    #[validate(required, min_length(6), max_length(20))]
    citizen_id: String,
}

#[laravel::query]
pub struct PharmacyBuyerSuggestionsQuery {
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
    #[validate(required, min_length(3), max_length(32))]
    query: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StorePharmacyTransaction {
    #[validate(required, min_length(6), max_length(20))]
    consumer_name: String,
    #[validate(required, one_of("bundle", "custom"))]
    package_mode: String,
    package_main: Option<i32>,
    package_bandage: Option<i32>,
    package_ifaks: Option<i32>,
    package_painkiller: Option<i32>,
    #[validate(max_length(500))]
    keterangan: Option<String>,
    #[serde(default)]
    confirm_over_limit: bool,
    #[serde(default)]
    confirm_mdt_review: bool,
    #[validate(max_length(150))]
    mdt_reported_name: Option<String>,
    #[validate(max_length(20))]
    mdt_reported_id: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdatePharmacyTransaction {
    #[validate(required, min_length(6), max_length(20))]
    consumer_name: String,
    #[validate(required, one_of("bundle", "custom"))]
    package_mode: String,
    package_main: Option<i32>,
    package_bandage: Option<i32>,
    package_ifaks: Option<i32>,
    package_painkiller: Option<i32>,
    #[validate(max_length(500))]
    keterangan: Option<String>,
    #[validate(required, min_length(5), max_length(160))]
    reason: String,
    #[serde(default)]
    confirm_over_limit: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct DeletePharmacyTransaction {
    #[validate(required, min_length(5), max_length(160))]
    reason: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct BulkDeletePharmacyTransactions {
    #[validate(required)]
    ids: Vec<i32>,
    #[validate(required, min_length(5), max_length(160))]
    reason: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyPharmacyAction {
    action: String,
    tx_token: Option<String>,
    consumer_name: Option<String>,
    package_main: Option<String>,
    package_bandage: Option<i32>,
    package_ifaks: Option<i32>,
    package_painkiller: Option<i32>,
    keterangan: Option<String>,
    force_overlimit: Option<String>,
    #[serde(default)]
    sale_ids: Vec<i32>,
    reason: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdatePharmacyPresence {
    #[validate(required, one_of("online", "offline"))]
    status: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdatePharmacySettings {
    #[validate(min_value(0), max_value(500))]
    max_online_medics: i32,
    #[validate(min_value(0), max_value(1440))]
    max_duty_minutes: i32,
    #[validate(min_value(1), max_value(1440))]
    auto_offline_minutes: i32,
    #[validate(min_value(0), max_value(1440))]
    cooldown_minutes: i32,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ForceOfflineMedic {
    #[validate(required, min_length(5), max_length(160))]
    reason: String,
}

#[derive(Serialize)]
struct PackageOption {
    id: i32,
    name: String,
    price: i32,
    bandage_qty: i32,
    ifaks_qty: i32,
    painkiller_qty: i32,
    category: String,
}

#[derive(Serialize)]
struct PharmacySummaryData {
    transaction_count: i64,
    total_revenue: i64,
    estimated_bonus: i64,
    item_count: i64,
}

#[derive(Serialize)]
struct MedicRanking {
    photo_url: Option<String>,
    medic_name: String,
    position: String,
    transaction_count: i64,
    total_revenue: i64,
    estimated_bonus: i64,
}

#[derive(Serialize)]
struct PackageSummary {
    package_name: String,
    transaction_count: i64,
    total_revenue: i64,
    bandage_count: i64,
    ifaks_count: i64,
    painkiller_count: i64,
}

#[derive(Serialize)]
struct TopConsumer {
    period: String,
    consumer_name: String,
    transaction_count: i64,
    total_spent: i64,
    bandage_count: i64,
    ifaks_count: i64,
    painkiller_count: i64,
    last_transaction_at: String,
}

#[derive(Serialize)]
struct PharmacyCelebration {
    name: String,
    position: Option<String>,
    years: Option<i32>,
    date: String,
}

#[derive(Serialize)]
struct PharmacyTransaction {
    photo_url: Option<String>,
    id: i32,
    sale_ids: Vec<i32>,
    identity_id: Option<i64>,
    package_id: i32,
    created_at: String,
    available_at_ms: i64,
    consumer_name: String,
    package_name: String,
    medic_name: String,
    medic_position: String,
    price: i64,
    cooperation_claimed_free: bool,
    original_price: i32,
    bandage_count: i32,
    ifaks_count: i32,
    painkiller_count: i32,
    note: Option<String>,
    can_edit: bool,
}

#[derive(Serialize)]
struct BuyerHistory {
    last_purchase: Option<String>,
    transaction_count: i64,
    total_spent: i64,
}

#[derive(Serialize)]
pub struct PharmacyEligibility {
    eligible: bool,
    message: String,
    mdt_status: String,
    transaction_time: Option<String>,
    transaction_weekday: Option<i32>,
    package_name: Option<String>,
    medic_name: Option<String>,
    available_at_ms: Option<i64>,
    profile_name: Option<String>,
    profile_gender: Option<String>,
    profile_birth_date: Option<String>,
    profile_job: Option<String>,
    history: Option<BuyerHistory>,
    blacklist_note: Option<String>,
    cooperation: Option<super::pharmacy_cooperation::CooperationStatus>,
    server_now_ms: i64,
}

#[derive(Serialize)]
pub struct PharmacyBuyerSuggestion {
    citizen_id: String,
    patient_name: Option<String>,
    last_transaction_at: String,
}

#[derive(Serialize)]
struct OnlineMedic {
    has_photo: bool,
    user_id: i32,
    full_name: String,
    position: String,
    role: String,
    division: String,
    batch: Option<i32>,
    joined_days: i64,
    joined_date: Option<String>,
    join_duration_text: String,
    current_online_seconds: i64,
    weekly_transactions: i64,
    today_transactions: i64,
    all_transactions: i64,
    today_revenue: i64,
    today_bonus: i64,
}

#[derive(Serialize)]
pub struct OnlineMedicsData {
    max_online_medics: i32,
    max_duty_minutes: i32,
    auto_offline_minutes: i32,
    cooldown_minutes: i32,
    online_cooldown_until_ms: Option<i64>,
    duty_deadline_ms: Option<i64>,
    current_status: String,
    can_manage_settings: bool,
    medics: Vec<OnlineMedic>,
}

#[derive(Serialize)]
pub struct PharmacyHeartbeat {
    status: String,
    message: Option<String>,
}

async fn require_pharmacy_access(user: &UserRh) -> laravel::Result<()> {
    let id = user.id as i32;
    let row = db::query!(
        "SELECT LOWER(BTRIM(COALESCE(position, ''))) IN ('trainee', 'training') AS trainee FROM user_rh WHERE id = {id}"
    )
    .select_one()
    .await?
    .or_abort(403)?;
    if row.try_get::<bool>("trainee")? {
        laravel::abort!(403);
    }
    Ok(())
}

async fn pharmacy_date_range(
    range: Option<String>,
    from_input: Option<String>,
    to_input: Option<String>,
) -> laravel::Result<(String, String, String)> {
    let range = range.unwrap_or_else(|| {
        if from_input.is_some() || to_input.is_some() {
            "custom".to_owned()
        } else {
            "today".to_owned()
        }
    });
    let (default_from, default_to) = if range != "custom" {
        let dates = db::query!(
            r#"WITH local_day AS (
                   SELECT (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date AS today
               ), selected AS (
                   SELECT CASE
                       WHEN {range} = 'yesterday' THEN today - 1
                       WHEN {range} = 'last7' THEN today - 6
                       WHEN {range} = 'month1' THEN date_trunc('month', today)::date
                       WHEN {range} LIKE 'week%' THEN date_trunc('week', today)::date + ((SUBSTRING({range} FROM 5)::integer - 4) * 7)
                       ELSE today
                   END AS start_date,
                   CASE
                       WHEN {range} = 'yesterday' THEN today - 1
                       WHEN {range} = 'month1' THEN (date_trunc('month', today) + interval '1 month')::date - 1
                       WHEN {range} LIKE 'week%' THEN date_trunc('week', today)::date + ((SUBSTRING({range} FROM 5)::integer - 4) * 7) + 6
                       ELSE today
                   END AS end_date
                   FROM local_day
               )
               SELECT TO_CHAR(start_date, 'YYYY-MM-DD') AS start_date,
                      TO_CHAR(end_date, 'YYYY-MM-DD') AS end_date
               FROM selected"#
        )
        .select_one()
        .await?
        .or_abort(500)?;
        (dates.try_get("start_date")?, dates.try_get("end_date")?)
    } else {
        (String::new(), String::new())
    };
    let from = if range == "custom" {
        from_input.unwrap_or_default()
    } else {
        default_from
    };
    let to = if range == "custom" {
        to_input.unwrap_or_default()
    } else {
        default_to
    };
    Ok((range, from, to))
}

pub async fn export(
    Authenticated(user): Authenticated<UserRh>,
    Query(mut filters): Query<PharmacySummaryFilters>,
    session: Session,
) -> laravel::Result<Download> {
    let (unit, _) =
        crate::http::unit_scope::selected_in_session(&user, filters.unit.as_deref(), &session, false).await?;
    filters.unit = Some(unit);
    let show_all = filters.show_all.as_deref() == Some("1");
    let rows = export_rows(&user, filters, show_all).await?;
    let Ok(bytes) = pharmacy_export_workbook(&rows) else {
        laravel::abort!(500);
    };
    Ok(Download::new("rekap-farmasi.xlsx", bytes))
}

#[laravel::query]
pub struct LegacyExportQuery {
    #[validate(one_of("medic", "all"))]
    export: String,
    #[validate(one_of("0", "1"))]
    show_all: Option<String>,
    #[validate(date)]
    from: Option<String>,
    #[validate(date)]
    to: Option<String>,
    #[validate(one_of(
        "today",
        "yesterday",
        "last7",
        "week1",
        "week2",
        "week3",
        "week4",
        "month1",
        "custom"
    ))]
    range: Option<String>,
}

pub async fn legacy_export(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<LegacyExportQuery>,
    session: Session,
) -> laravel::Result<Download> {
    let show_all = query.export == "all" || query.show_all.as_deref() == Some("1");
    let range = if query.range.as_deref() == Some("custom") && (query.from.is_none() || query.to.is_none()) {
        "week4".to_owned()
    } else {
        query.range.unwrap_or_else(|| "week4".to_owned())
    };
    let (unit, _) = crate::http::unit_scope::selected_in_session(&user, None, &session, false).await?;
    let filters = PharmacySummaryFilters {
        unit: Some(unit),
        show_all: None,
        search: None,
        from: query.from,
        to: query.to,
        range: Some(range),
    };
    let rows = export_rows(&user, filters, show_all).await?;
    let mut html = String::from("<html><head><meta charset=\"utf-8\"></head><body><table border=\"1\"><tr>");
    for label in [
        "Waktu",
        "Citizen ID Konsumen / Data Lama",
        "Nama Medis",
        "Jabatan",
        "Paket",
        "Harga",
    ] {
        html.push_str(&format!("<th>{label}</th>"));
    }
    html.push_str("</tr>");
    for row in rows {
        html.push_str("<tr>");
        let normalized: String = row
            .consumer
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_uppercase())
            .collect();
        let consumer = if (6..=20).contains(&normalized.len()) && normalized.chars().any(|c| c.is_ascii_alphabetic()) {
            normalized.as_str()
        } else {
            row.consumer.trim()
        };
        for value in [
            row.time.as_str(),
            consumer,
            row.medic.as_str(),
            row.position.as_str(),
            row.package.as_str(),
        ] {
            html.push_str("<td style=\"mso-number-format:'\\@'\">");
            html.push_str(&html_escape::encode_text(value));
            html.push_str("</td>");
        }
        html.push_str(&format!("<td>{}</td></tr>", row.price));
    }
    html.push_str("</table></body></html>");
    let now = chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now()) + chrono::TimeDelta::hours(7);
    Ok(Download::new(
        format!("rekap_farmasi_{}.xls", now.format("%Y%m%d_%H%M%S")),
        html,
    ))
}

async fn export_rows(
    user: &UserRh,
    filters: PharmacySummaryFilters,
    show_all: bool,
) -> laravel::Result<Vec<PharmacyExportRow>> {
    require_pharmacy_access(user).await?;
    let unit = pharmacy_unit(user, filters.unit.as_deref());
    let medic_id = user.id as i32;
    let medic_name = &user.full_name;
    let search = filters.search.unwrap_or_default().trim().to_owned();
    let pattern = format!("%{search}%");
    let (_, from, to) = pharmacy_date_range(filters.range, filters.from, filters.to).await?;
    let rows = db::query!(
        r#"SELECT TO_CHAR(created_at, 'DD-MM-YYYY HH24:MI') AS time,
                  consumer_name, medic_name, medic_jabatan, package_name, price
           FROM pharmacy_summary_sales AS sales
           WHERE LOWER(COALESCE(unit_code, 'roxwood')) = LOWER({unit})
             AND ({show_all} OR medic_user_id = {medic_id}
                  OR (medic_user_id IS NULL AND UPPER(BTRIM(medic_name)) = UPPER(BTRIM({medic_name}))))
             AND ({pattern} = '%%' OR CONCAT_WS(' ', consumer_name, medic_name, medic_jabatan, package_name, keterangan) ILIKE {pattern})
             AND ({from} = '' OR created_at >= {from}::date)
             AND ({to} = '' OR created_at < {to}::date + INTERVAL '1 day')
           ORDER BY created_at, id"#
    ).select().await?.into_iter().map(|row| -> laravel::Result<_> {
        Ok(PharmacyExportRow {
            time: row.try_get("time")?,
            consumer: row.try_get("consumer_name")?,
            medic: row.try_get("medic_name")?,
            position: row.try_get("medic_jabatan")?,
            package: row.try_get("package_name")?,
            price: row.try_get("price")?,
        })
    }).collect::<laravel::Result<Vec<_>>>()?;
    Ok(rows)
}

struct PharmacyExportRow {
    time: String,
    consumer: String,
    medic: String,
    position: String,
    package: String,
    price: i32,
}

fn pharmacy_export_workbook(rows: &[PharmacyExportRow]) -> Result<Vec<u8>, rust_xlsxwriter::XlsxError> {
    let mut workbook = rust_xlsxwriter::Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.set_name("Rekap Farmasi")?;
    let header = rust_xlsxwriter::Format::new().set_bold();
    for (column, label) in [
        "Waktu",
        "Citizen ID Konsumen / Data Lama",
        "Nama Medis",
        "Jabatan",
        "Paket",
        "Harga",
    ]
    .iter()
    .enumerate()
    {
        sheet.write_string_with_format(0, column as u16, *label, &header)?;
    }
    for (index, row) in rows.iter().enumerate() {
        let n = (index + 1) as u32;
        for (column, value) in [&row.time, &row.consumer, &row.medic, &row.position, &row.package]
            .iter()
            .enumerate()
        {
            sheet.write_string(n, column as u16, *value)?;
        }
        sheet.write_number(n, 5, row.price as f64)?;
    }
    for (column, width) in [22.0, 34.0, 30.0, 24.0, 24.0, 16.0].into_iter().enumerate() {
        sheet.set_column_width(column as u16, width)?;
    }
    sheet.set_freeze_panes(1, 0)?;
    workbook.save_to_buffer()
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Query(filters): Query<PharmacySummaryFilters>,
) -> laravel::Result<Page> {
    require_pharmacy_access(&user).await?;
    db::query!("UPDATE user_rh SET last_farmasi_web_login_at = CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' WHERE id={user.id}::bigint")
        .statement()
        .await?;
    let legacy_tx_token = match session.get::<String>("pharmacy_legacy_tx_token") {
        Some(token) => token,
        None => {
            let mut bytes = [0u8; 32];
            getrandom::fill(&mut bytes).map_err(|_| laravel::Error::msg("Token transaksi tidak dapat dibuat."))?;
            let token: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
            session.put("pharmacy_legacy_tx_token", &token);
            token
        }
    };
    let (unit, _) =
        crate::http::unit_scope::selected_in_session(&user, filters.unit.as_deref(), &session, true).await?;
    let can_choose_unit = user.can_view_all_units == Some(1);
    let can_operate_unit =
        crate::http::unit_scope::normalize_unit(user.unit_code.as_deref().unwrap_or_default()) == unit;
    let user_id = user.id as i32;
    let show_all = filters.show_all.as_deref() == Some("1");
    let medic_name = user.full_name.clone();
    expire_stale_pharmacy_sessions(&unit).await?;
    let clock_row = db::query!(r#"SELECT (EXTRACT(EPOCH FROM CURRENT_TIMESTAMP) * 1000)::bigint AS server_now_ms"#)
        .select_one()
        .await?
        .or_abort(500)?;
    let server_now_ms: i64 = clock_row.try_get("server_now_ms")?;
    let cooldown = db::query!(
        r#"WITH latest AS (
             SELECT medic_user_id,created_at FROM pharmacy_summary_sales AS sales
             WHERE LOWER(COALESCE(unit_code,'roxwood')) = LOWER({unit})
               AND created_at >= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date
               AND created_at < (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date + INTERVAL '1 day'
             ORDER BY created_at DESC,id DESC LIMIT 1
           )
           SELECT (EXTRACT(EPOCH FROM (created_at AT TIME ZONE 'Asia/Jakarta')) * 1000)::bigint + 60000 AS until_ms
           FROM latest WHERE medic_user_id={user_id}
             AND NOT (EXTRACT(HOUR FROM CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') BETWEEN 15 AND 17
               OR EXTRACT(HOUR FROM CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') >= 21
               OR EXTRACT(HOUR FROM CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') < 3)"#
    )
    .select_one()
    .await?;
    let transaction_cooldown_until_ms: Option<i64> = match cooldown {
        Some(row) => Some(row.try_get("until_ms")?),
        None => None,
    };
    let search = filters.search.unwrap_or_default().trim().to_owned();
    let pattern = format!("%{search}%");
    let (range, from, to) = pharmacy_date_range(filters.range, filters.from, filters.to).await?;

    let summary_row = db::query!(
        r#"SELECT COUNT(*)::bigint AS transaction_count,
                  COALESCE(SUM(sales.price), 0)::bigint AS total_revenue,
                  FLOOR(COALESCE(SUM(sales.price), 0) * 0.4)::bigint AS estimated_bonus,
                  COALESCE(SUM(sales.qty_bandage + sales.qty_ifaks + sales.qty_painkiller), 0)::bigint AS item_count
           FROM pharmacy_summary_sales AS sales
           WHERE LOWER(COALESCE(sales.unit_code, 'roxwood')) = LOWER({unit})
             AND sales.medic_user_id = {user_id}
             AND ({from} = '' OR sales.created_at >= {from}::date)
             AND ({to} = '' OR sales.created_at < ({to}::date + INTERVAL '1 day'))"#
    )
    .select_one()
    .await?
    .or_abort(500)?;
    let summary = PharmacySummaryData {
        transaction_count: summary_row.try_get("transaction_count")?,
        total_revenue: summary_row.try_get("total_revenue")?,
        estimated_bonus: summary_row.try_get("estimated_bonus")?,
        item_count: summary_row.try_get("item_count")?,
    };

    let photos = super::dashboard::medic_photos(&unit).await?;
    let portrait = |id: Option<i32>| id.and_then(|id| photos.get(&format!("local:{id}")).cloned());
    let medics = db::query!(
        r#"SELECT COALESCE(NULLIF(BTRIM(medic.full_name), ''), sales.medic_name) AS medic_name,
                  CASE WHEN count(medic.id)=count(*) AND min(medic.id)=max(medic.id) THEN min(medic.id) END AS photo_id,
                  sales.medic_jabatan AS position,
                  COUNT(*)::bigint AS transaction_count,
                  COALESCE(SUM(sales.price), 0)::bigint AS total_revenue,
                  FLOOR(COALESCE(SUM(sales.price), 0) * 0.4)::bigint AS estimated_bonus
           FROM pharmacy_summary_sales AS sales
           LEFT JOIN user_rh AS medic ON medic.id = sales.medic_user_id
           WHERE LOWER(COALESCE(sales.unit_code, 'roxwood')) = LOWER({unit})
             AND ({pattern} = '%%' OR CONCAT_WS(' ', sales.consumer_name, sales.medic_name, sales.medic_jabatan, sales.package_name, sales.keterangan) ILIKE {pattern})
             AND ({from} = '' OR sales.created_at >= {from}::date)
             AND ({to} = '' OR sales.created_at < ({to}::date + INTERVAL '1 day'))
           GROUP BY COALESCE(NULLIF(BTRIM(medic.full_name), ''), sales.medic_name), sales.medic_jabatan
           ORDER BY transaction_count DESC, total_revenue DESC, medic_name ASC
           LIMIT 10"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| {
        Ok(MedicRanking {
            photo_url: portrait(row.try_get("photo_id")?),
            medic_name: row.try_get("medic_name")?,
            position: row.try_get("position")?,
            transaction_count: row.try_get("transaction_count")?,
            total_revenue: row.try_get("total_revenue")?,
            estimated_bonus: row.try_get("estimated_bonus")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;

    let packages = db::query!(
        r#"SELECT sales.package_name,
                  COUNT(*)::bigint AS transaction_count,
                  COALESCE(SUM(sales.price), 0)::bigint AS total_revenue,
                  COALESCE(SUM(sales.qty_bandage), 0)::bigint AS bandage_count,
                  COALESCE(SUM(sales.qty_ifaks), 0)::bigint AS ifaks_count,
                  COALESCE(SUM(sales.qty_painkiller), 0)::bigint AS painkiller_count
           FROM pharmacy_summary_sales AS sales
           WHERE LOWER(COALESCE(sales.unit_code, 'roxwood')) = LOWER({unit})
             AND ({pattern} = '%%' OR CONCAT_WS(' ', sales.consumer_name, sales.medic_name, sales.medic_jabatan, sales.package_name, sales.keterangan) ILIKE {pattern})
             AND ({from} = '' OR sales.created_at >= {from}::date)
             AND ({to} = '' OR sales.created_at < ({to}::date + INTERVAL '1 day'))
           GROUP BY sales.package_name
           ORDER BY transaction_count DESC, total_revenue DESC, sales.package_name ASC
           LIMIT 10"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| {
        Ok(PackageSummary {
            package_name: row.try_get("package_name")?,
            transaction_count: row.try_get("transaction_count")?,
            total_revenue: row.try_get("total_revenue")?,
            bandage_count: row.try_get("bandage_count")?,
            ifaks_count: row.try_get("ifaks_count")?,
            painkiller_count: row.try_get("painkiller_count")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;

    let today_row = db::query!(
        r#"SELECT COUNT(*)::bigint AS transaction_count,
                  COALESCE(SUM(price),0)::bigint AS total_revenue,
                  FLOOR(COALESCE(SUM(price),0) * 0.4)::bigint AS estimated_bonus,
                  COALESCE(SUM(qty_bandage + qty_ifaks + qty_painkiller),0)::bigint AS item_count
           FROM pharmacy_summary_sales AS sales
           WHERE LOWER(COALESCE(unit_code,'roxwood')) = LOWER({unit})
             AND medic_user_id = {user_id}
             AND created_at >= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date
             AND created_at < (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date + INTERVAL '1 day'"#
    )
    .select_one()
    .await?
    .or_abort(500)?;
    let today_summary = PharmacySummaryData {
        transaction_count: today_row.try_get("transaction_count")?,
        total_revenue: today_row.try_get("total_revenue")?,
        estimated_bonus: today_row.try_get("estimated_bonus")?,
        item_count: today_row.try_get("item_count")?,
    };

    let top_consumers = db::query!(
        r#"WITH clock AS (
               SELECT (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date AS today
           ), periods AS (
               SELECT 'Mingguan' AS period,date_trunc('week',today)::date AS first FROM clock
               UNION ALL SELECT 'Bulanan',date_trunc('month',today)::date FROM clock
               UNION ALL SELECT '3 Bulan',(today - INTERVAL '3 months')::date FROM clock
           )
           SELECT p.period, top.* FROM periods p
           CROSS JOIN LATERAL (
               SELECT consumer_name,COUNT(*)::bigint AS transaction_count,
                      COALESCE(SUM(price),0)::bigint AS total_spent,
                      COALESCE(SUM(qty_bandage),0)::bigint AS bandage_count,
                      COALESCE(SUM(qty_ifaks),0)::bigint AS ifaks_count,
                      COALESCE(SUM(qty_painkiller),0)::bigint AS painkiller_count,
                      TO_CHAR(MAX(created_at),'DD Mon YYYY HH24:MI') AS last_transaction_at
               FROM pharmacy_summary_sales AS sales WHERE LOWER(COALESCE(unit_code,'roxwood'))=LOWER({unit})
                 AND BTRIM(consumer_name) <> ''
                 AND created_at >= p.first AND created_at < (SELECT today + 1 FROM clock)
               GROUP BY consumer_name
               ORDER BY COUNT(*) DESC, SUM(price) DESC, MAX(created_at) DESC, consumer_name ASC LIMIT 1
           ) top
           ORDER BY CASE p.period WHEN 'Mingguan' THEN 1 WHEN 'Bulanan' THEN 2 ELSE 3 END"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| {
        Ok(TopConsumer {
            period: row.try_get("period")?,
            consumer_name: row.try_get("consumer_name")?,
            transaction_count: row.try_get("transaction_count")?,
            total_spent: row.try_get("total_spent")?,
            bandage_count: row.try_get("bandage_count")?,
            ifaks_count: row.try_get("ifaks_count")?,
            painkiller_count: row.try_get("painkiller_count")?,
            last_transaction_at: row.try_get("last_transaction_at")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;

    let birthdays = db::query!(
        r#"SELECT full_name AS name, position,
                  EXTRACT(YEAR FROM AGE(CURRENT_DATE, tanggal_lahir_ic))::integer AS years,
                  TO_CHAR(tanggal_lahir_ic, 'DD Mon') AS date
           FROM user_rh
           WHERE LOWER(COALESCE(unit_code, 'roxwood')) = LOWER({unit}) AND is_active = 1
             AND tanggal_lahir_ic IS NOT NULL
             AND EXTRACT(MONTH FROM tanggal_lahir_ic) = EXTRACT(MONTH FROM (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'))
             AND EXTRACT(DAY FROM tanggal_lahir_ic) = EXTRACT(DAY FROM (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'))
           ORDER BY full_name"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| Ok(PharmacyCelebration {
        name: row.try_get("name")?,
        position: row.try_get("position")?,
        years: Some(row.try_get("years")?),
        date: row.try_get("date")?,
    }))
    .collect::<laravel::Result<Vec<_>>>()?;

    let work_anniversaries = db::query!(
        r#"SELECT full_name AS name, position,
                  (EXTRACT(YEAR FROM (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'))::integer - EXTRACT(YEAR FROM tanggal_masuk)::integer) AS years,
                  TO_CHAR(tanggal_masuk, 'DD Mon') AS date
           FROM user_rh
           WHERE LOWER(COALESCE(unit_code, 'roxwood')) = LOWER({unit}) AND is_active = 1
             AND tanggal_masuk IS NOT NULL
             AND (EXTRACT(MONTH FROM tanggal_masuk), EXTRACT(DAY FROM tanggal_masuk)) =
                 (EXTRACT(MONTH FROM (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')), EXTRACT(DAY FROM (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')))
             AND tanggal_masuk <= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - INTERVAL '1 year'
           ORDER BY years DESC, full_name"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| Ok(PharmacyCelebration {
        name: row.try_get("name")?,
        position: row.try_get("position")?,
        years: Some(row.try_get("years")?),
        date: row.try_get("date")?,
    }))
    .collect::<laravel::Result<Vec<_>>>()?;

    let transaction_rows = db::query!(
        r#"SELECT sales.locally_editable, sales.id, sales.created_at::text AS group_time, sales.medic_name AS group_medic,
                  local_sale.cooperation_member_id AS group_member, sales.identity_id::bigint AS identity_id, sales.package_id, sales.medic_user_id,
                  TO_CHAR(sales.created_at, 'DD Mon YYYY HH24:MI:SS') AS created_at,
                  (EXTRACT(EPOCH FROM ((sales.created_at::date + INTERVAL '1 day') AT TIME ZONE 'Asia/Jakarta')) * 1000)::bigint AS available_at_ms,
                  sales.consumer_name,
                  sales.package_name,
                  COALESCE(NULLIF(BTRIM(medic.full_name), ''), sales.medic_name) AS medic_name,
                  sales.medic_jabatan AS medic_position,
                  sales.price::bigint AS price,coalesce(sales.original_price,sales.price) AS original_price,
                  coalesce(sales.cooperation_claimed_free,0)=1 AS cooperation_claimed_free,
                  sales.qty_bandage AS bandage_count,
                  sales.qty_ifaks AS ifaks_count,
                  sales.qty_painkiller AS painkiller_count,
                  sales.keterangan AS note
           FROM pharmacy_summary_sales AS sales
           LEFT JOIN user_rh AS medic ON medic.id = sales.medic_user_id
           LEFT JOIN sales AS local_sale ON local_sale.id = sales.id AND sales.locally_editable
           WHERE LOWER(COALESCE(sales.unit_code, 'roxwood')) = LOWER({unit})
             AND ({show_all} OR sales.medic_user_id = {user_id}
                  OR (sales.medic_user_id IS NULL AND UPPER(BTRIM(sales.medic_name)) = UPPER(BTRIM({medic_name}))))
             AND ({pattern} = '%%' OR CONCAT_WS(' ', sales.consumer_name, sales.medic_name, sales.medic_jabatan, sales.package_name, sales.keterangan) ILIKE {pattern})
             AND ({from} = '' OR sales.created_at >= {from}::date)
             AND ({to} = '' OR sales.created_at < ({to}::date + INTERVAL '1 day'))
           ORDER BY sales.created_at DESC, sales.id DESC
           LIMIT 500"#
    )
    .select()
    .await?;
    let mut groups: std::collections::HashMap<_, usize> = std::collections::HashMap::new();
    let mut transactions: Vec<PharmacyTransaction> = Vec::new();
    for row in transaction_rows {
        let medic_user_id: Option<i32> = row.try_get("medic_user_id")?;
        let id: i32 = row.try_get("id")?;
        let editable: bool = row.try_get("locally_editable")?;
        let key = (
            row.try_get::<String>("group_time")?,
            row.try_get::<String>("consumer_name")?,
            row.try_get::<String>("group_medic")?,
            row.try_get::<String>("medic_position")?,
            medic_user_id,
            row.try_get::<Option<i32>>("group_member")?,
            row.try_get::<bool>("cooperation_claimed_free")?,
        );
        if editable {
            if let Some(&index) = groups.get(&key) {
                let group: &mut PharmacyTransaction = &mut transactions[index];
                group.sale_ids.push(id);
                group.package_name = if group.cooperation_claimed_free {
                    "PAKET GRATIS"
                } else {
                    "Paket Custom"
                }
                .to_owned();
                group.price += row.try_get::<i64>("price")?;
                group.original_price += row.try_get::<i32>("original_price")?;
                group.bandage_count += row.try_get::<i32>("bandage_count")?;
                group.ifaks_count += row.try_get::<i32>("ifaks_count")?;
                group.painkiller_count += row.try_get::<i32>("painkiller_count")?;
                continue;
            }
            groups.insert(key, transactions.len());
        }
        transactions.push(PharmacyTransaction {
            photo_url: portrait(medic_user_id),
            id,
            sale_ids: vec![id],
            identity_id: row.try_get("identity_id")?,
            package_id: row.try_get("package_id")?,
            created_at: row.try_get("created_at")?,
            available_at_ms: row.try_get("available_at_ms")?,
            consumer_name: row.try_get("consumer_name")?,
            package_name: row.try_get("package_name")?,
            medic_name: row.try_get("medic_name")?,
            medic_position: row.try_get("medic_position")?,
            price: row.try_get("price")?,
            original_price: row.try_get("original_price")?,
            cooperation_claimed_free: row.try_get("cooperation_claimed_free")?,
            bandage_count: row.try_get("bandage_count")?,
            ifaks_count: row.try_get("ifaks_count")?,
            painkiller_count: row.try_get("painkiller_count")?,
            note: row.try_get("note")?,
            can_edit: editable && (can_manage_unit(&user, &unit) || medic_user_id == Some(user.id as i32)),
        });
    }

    let form_packages = db::query!(
        r#"SELECT id, name, price, bandage_qty, ifaks_qty, painkiller_qty,
                  CASE WHEN UPPER(BTRIM(name)) ~ '^PAKET[[:space:]]+[A-Z]+([[:space:]]|$)' THEN 'bundle'
                       WHEN bandage_qty > 0 AND ifaks_qty = 0 AND painkiller_qty = 0 THEN 'bandage'
                       WHEN ifaks_qty > 0 AND bandage_qty = 0 AND painkiller_qty = 0 THEN 'ifaks'
                       WHEN painkiller_qty > 0 AND bandage_qty = 0 AND ifaks_qty = 0 THEN 'painkiller'
                       ELSE 'other' END AS category
           FROM packages
           WHERE LOWER(COALESCE(unit_code, 'roxwood')) = LOWER({unit})
           ORDER BY CASE WHEN UPPER(name) LIKE 'PAKET A%' THEN 0
                         WHEN UPPER(name) LIKE 'PAKET B%' THEN 1 ELSE 2 END,
                    bandage_qty, ifaks_qty, painkiller_qty, id"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| {
        Ok(PackageOption {
            id: row.try_get("id")?,
            name: row.try_get("name")?,
            price: row.try_get("price")?,
            bandage_qty: row.try_get("bandage_qty")?,
            ifaks_qty: row.try_get("ifaks_qty")?,
            painkiller_qty: row.try_get("painkiller_qty")?,
            category: row.try_get("category")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;

    let activities = super::activity_feed::load(&unit)
        .await?
        .into_iter()
        .map(|a| super::activity_feed::DisplayActivity {
            photo_url: portrait(a.medic_id),
            id: a.id,
            activity_type: a.activity_type,
            medic_name: a.medic_name,
            description: a.description,
            created_at: a.time_ago,
        })
        .collect::<Vec<_>>();

    let online_medics = load_online_medics(user_id, &unit, can_manage_unit(&user, &unit)).await?;

    Ok(inertia::render(
        "PharmacySummary",
        props! { legacy_tx_token, summary, today_summary, medics, packages, top_consumers, birthdays, work_anniversaries, transactions, form_packages, activities, online_medics, search, from, to, range, server_now_ms, transaction_cooldown_until_ms, unit, can_choose_unit, can_operate_unit, show_all },
    ))
}

async fn load_online_medics(user_id: i32, unit: &str, can_manage_settings: bool) -> laravel::Result<OnlineMedicsData> {
    let medics = db::query!(
        r#"WITH clock AS (
               SELECT CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' AS local_now
           ), settings AS (
               SELECT COALESCE((SELECT auto_offline_minutes FROM farmasi_online_settings WHERE unit_code = {unit} ORDER BY updated_at DESC NULLS LAST, id DESC LIMIT 1), 3) AS auto_offline_minutes
           )
           SELECT staff.id AS user_id, staff.full_name, staff.profile_photo IS NOT NULL AS has_photo,
                  COALESCE(staff.position, '—') AS position,
                  staff.role, COALESCE(staff.division, '—') AS division, staff.batch,
                  GREATEST((clock.local_now::date - COALESCE(staff.tanggal_masuk, clock.local_now::date)), 0)::bigint AS joined_days,
                  staff.tanggal_masuk::text AS joined_date,
                  CASE WHEN staff.tanggal_masuk IS NULL OR staff.tanggal_masuk > clock.local_now::date THEN '-'
                    WHEN extract(year FROM age(clock.local_now,staff.tanggal_masuk::timestamp))*12 + extract(month FROM age(clock.local_now,staff.tanggal_masuk::timestamp)) >= 1
                    THEN ((extract(year FROM age(clock.local_now,staff.tanggal_masuk::timestamp))*12 + extract(month FROM age(clock.local_now,staff.tanggal_masuk::timestamp)))::int)::text || ' bulan ' || extract(day FROM age(clock.local_now,staff.tanggal_masuk::timestamp))::int::text || ' hari'
                    WHEN clock.local_now::date - staff.tanggal_masuk >= 1 THEN (clock.local_now::date - staff.tanggal_masuk)::text || ' hari'
                    ELSE extract(hour FROM age(clock.local_now,staff.tanggal_masuk::timestamp))::int::text || ' jam' END AS join_duration_text,
                  COALESCE(EXTRACT(EPOCH FROM (clock.local_now - active_session.session_start))::bigint,
                           EXTRACT(EPOCH FROM (clock.local_now - status.last_activity_at))::bigint, 0) AS current_online_seconds,
                  COALESCE(tx.weekly_transactions, 0)::bigint AS weekly_transactions,
                  COALESCE(tx.today_transactions, 0)::bigint AS today_transactions,
                  COALESCE(tx.all_transactions, 0)::bigint AS all_transactions,
                  COALESCE(tx.today_revenue, 0)::bigint AS today_revenue,
                  FLOOR(COALESCE(tx.today_revenue, 0) * 0.4)::bigint AS today_bonus
           FROM user_farmasi_status AS status
           INNER JOIN user_rh AS staff ON staff.id = status.user_id
           CROSS JOIN clock
           CROSS JOIN settings
           LEFT JOIN LATERAL (
               SELECT session_start FROM user_farmasi_sessions
               WHERE user_id = staff.id AND session_end IS NULL
               ORDER BY session_start DESC LIMIT 1
           ) AS active_session ON TRUE
           LEFT JOIN LATERAL (
               SELECT COUNT(*) FILTER (WHERE sales.created_at >= clock.local_now::date::timestamp
                                           AND sales.created_at < (clock.local_now::date + INTERVAL '1 day')::timestamp) AS today_transactions,
                      COUNT(*) FILTER (WHERE sales.created_at >= date_trunc('week',clock.local_now)
                                           AND sales.created_at < date_trunc('week',clock.local_now) + INTERVAL '1 week' ) AS weekly_transactions,
                      COUNT(*) AS all_transactions,
                      COALESCE(SUM(sales.price) FILTER (WHERE sales.created_at >= clock.local_now::date::timestamp
                                           AND sales.created_at < (clock.local_now::date + INTERVAL '1 day')::timestamp), 0) AS today_revenue
               FROM pharmacy_summary_sales AS sales WHERE sales.medic_user_id = staff.id AND LOWER(COALESCE(sales.unit_code, 'roxwood')) = LOWER({unit})
           ) AS tx ON TRUE
           WHERE status.status = 'online' AND staff.is_active = 1
             AND LOWER(COALESCE(staff.unit_code,'roxwood')) = LOWER({unit})
             AND status.last_activity_at >= clock.local_now - (settings.auto_offline_minutes * INTERVAL '1 minute')
             AND (status.auto_offline_at IS NULL OR status.auto_offline_at > clock.local_now)
           ORDER BY today_transactions ASC, status.last_activity_at DESC, staff.full_name ASC"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| {
        Ok(OnlineMedic {
            has_photo: row.try_get("has_photo")?,
            user_id: row.try_get("user_id")?,
            full_name: row.try_get("full_name")?,
            position: row.try_get("position")?,
            role: row.try_get("role")?,
            division: row.try_get("division")?,
            batch: row.try_get("batch")?,
            joined_days: row.try_get("joined_days")?,
            joined_date: row.try_get("joined_date")?,
            join_duration_text: row.try_get("join_duration_text")?,
            current_online_seconds: row.try_get("current_online_seconds")?,
            weekly_transactions: row.try_get("weekly_transactions")?,
            today_transactions: row.try_get("today_transactions")?,
            all_transactions: row.try_get("all_transactions")?,
            today_revenue: row.try_get("today_revenue")?,
            today_bonus: row.try_get("today_bonus")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;

    let settings_row = db::query!(
        r#"SELECT COALESCE((SELECT max_online_medics FROM farmasi_online_settings WHERE unit_code = {unit} ORDER BY updated_at DESC NULLS LAST, id DESC LIMIT 1), 0) AS max_online_medics,
                  COALESCE((SELECT max_duty_minutes FROM farmasi_online_settings WHERE unit_code = {unit} ORDER BY updated_at DESC NULLS LAST, id DESC LIMIT 1), 0) AS max_duty_minutes,
                  COALESCE((SELECT auto_offline_minutes FROM farmasi_online_settings WHERE unit_code = {unit} ORDER BY updated_at DESC NULLS LAST, id DESC LIMIT 1), 3) AS auto_offline_minutes,
                  COALESCE((SELECT cooldown_minutes FROM farmasi_online_settings WHERE unit_code = {unit} ORDER BY updated_at DESC NULLS LAST, id DESC LIMIT 1), 0) AS cooldown_minutes,
                  COALESCE((SELECT status FROM user_farmasi_status
                            WHERE user_id = {user_id} AND status = 'online'
                              AND EXISTS (SELECT 1 FROM user_rh u WHERE u.id={user_id} AND LOWER(COALESCE(u.unit_code,'roxwood'))=LOWER({unit}))
                              AND last_activity_at >= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') -
                                  (COALESCE((SELECT auto_offline_minutes FROM farmasi_online_settings WHERE unit_code = {unit} ORDER BY updated_at DESC NULLS LAST, id DESC LIMIT 1), 3) * INTERVAL '1 minute')
                              AND (auto_offline_at IS NULL OR auto_offline_at > CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')),
                           'offline') AS current_status"#
    )
    .select_one()
    .await?
    .or_abort(500)?;

    let cooldown_minutes: i32 = settings_row.try_get("cooldown_minutes")?;
    let current_status: String = settings_row.try_get("current_status")?;
    let timing = db::query!(
        r#"SELECT
           CASE WHEN {cooldown_minutes} > 0 THEN
             (EXTRACT(EPOCH FROM ((MAX(session_end) + {cooldown_minutes} * INTERVAL '1 minute') AT TIME ZONE 'Asia/Jakarta')) * 1000)::bigint
             ELSE NULL END AS cooldown_until,
           (SELECT (EXTRACT(EPOCH FROM ((session_start + (COALESCE((SELECT max_duty_minutes
               FROM farmasi_online_settings WHERE unit_code={unit} ORDER BY updated_at DESC NULLS LAST,id DESC LIMIT 1),0)
               * INTERVAL '1 minute')) AT TIME ZONE 'Asia/Jakarta')) * 1000)::bigint
             FROM user_farmasi_sessions WHERE user_id={user_id} AND session_end IS NULL
               AND COALESCE((SELECT max_duty_minutes FROM farmasi_online_settings WHERE unit_code={unit}
                 ORDER BY updated_at DESC NULLS LAST,id DESC LIMIT 1),0)>0
             ORDER BY session_start DESC LIMIT 1) AS duty_deadline
           FROM user_farmasi_sessions WHERE user_id={user_id} AND session_end IS NOT NULL
             AND EXISTS (SELECT 1 FROM user_rh WHERE id={user_id} AND LOWER(COALESCE(unit_code,'roxwood'))=LOWER({unit}))"#
    ).select_one().await?.or_abort(500)?;
    let online_cooldown_until_ms = if current_status == "offline" {
        timing.try_get::<Option<i64>>("cooldown_until")?
    } else {
        None
    };
    let duty_deadline_ms = if current_status == "online" {
        timing.try_get::<Option<i64>>("duty_deadline")?
    } else {
        None
    };
    Ok(OnlineMedicsData {
        max_online_medics: settings_row.try_get("max_online_medics")?,
        max_duty_minutes: settings_row.try_get("max_duty_minutes")?,
        auto_offline_minutes: settings_row.try_get("auto_offline_minutes")?,
        cooldown_minutes,
        online_cooldown_until_ms,
        duty_deadline_ms,
        current_status,
        can_manage_settings,
        medics,
    })
}

pub async fn monthly_duty(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Json<serde_json::Value>> {
    require_pharmacy_access(&user).await?;
    monthly_duty_data(&user).await.map(Json)
}

pub(super) async fn monthly_duty_data(user: &UserRh) -> laravel::Result<serde_json::Value> {
    let enabled: bool = db::query!("SELECT COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='all_external_apis'),1)=1 AND COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='medical_center'),1)=1 AS enabled")
        .select_one().await?.or_abort(500)?.try_get("enabled")?;
    if !enabled {
        return Ok(serde_json::json!({"success": false}));
    }
    let dates = db::query!("SELECT to_char(date_trunc('month', CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'),'YYYY-MM-DD') AS first, to_char(date_trunc('month', CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') + interval '1 month - 1 day','YYYY-MM-DD') AS last")
        .select_one().await?.or_abort(500)?;
    let first: String = dates.try_get("first")?;
    let last: String = dates.try_get("last")?;
    let report = match crate::integrations::duty_hours::fetch("custom_range", &first, &last).await {
        Ok(report) => report,
        Err(_) => return Ok(serde_json::json!({"success": false})),
    };
    let seconds = report
        .rows
        .iter()
        .filter(|row| {
            row.registered_staff
                .as_ref()
                .is_some_and(|staff| u64::try_from(staff.id).ok() == Some(user.id))
        })
        .map(|row| row.total_seconds.max(0))
        .reduce(i64::saturating_add);
    let label = match seconds {
        Some(s) => format!("{}j {}m", s / 3600, (s % 3600) / 60),
        None => "Belum ada data duty untuk akun ini".to_owned(),
    };
    Ok(serde_json::json!({"success": true, "label": label}))
}

pub async fn presence(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Query(query): Query<PharmacyUnitQuery>,
) -> laravel::Result<Json<OnlineMedicsData>> {
    require_pharmacy_access(&user).await?;
    let (unit, _) = crate::http::unit_scope::selected_in_session(&user, query.unit.as_deref(), &session, false).await?;
    expire_stale_pharmacy_sessions(&unit).await?;
    let online_medics = load_online_medics(user.id as i32, &unit, can_manage_unit(&user, &unit)).await?;
    Ok(Json(online_medics))
}

pub async fn expire_stale_pharmacy_sessions(unit: &str) -> laravel::Result<()> {
    expire_pharmacy_sessions(unit, None).await
}

async fn expire_pharmacy_sessions(unit: &str, target: Option<i32>) -> laravel::Result<()> {
    db::transaction(async |tx| {
        let presence_lock = format!("{unit}-pharmacy-presence");
        db::query!(tx, "SELECT pg_advisory_xact_lock(hashtextextended({presence_lock}, 0))").statement().await?;
        let settings = db::query!(tx, r#"SELECT COALESCE((SELECT auto_offline_minutes FROM farmasi_online_settings WHERE unit_code = {unit} ORDER BY updated_at DESC NULLS LAST, id DESC LIMIT 1), 3) AS auto_offline_minutes,
            COALESCE((SELECT max_duty_minutes FROM farmasi_online_settings WHERE unit_code={unit} ORDER BY updated_at DESC NULLS LAST,id DESC LIMIT 1),0) AS max_duty_minutes"#)
            .select_one().await?.or_abort(500)?;
        let auto_offline_minutes: i32 = settings.try_get("auto_offline_minutes")?;
        let max_duty_minutes: i32 = settings.try_get("max_duty_minutes")?;
        let warning_seconds = (auto_offline_minutes * 60 - 120).max(1);
        db::query!(tx, r#"WITH warned AS (
            SELECT status.user_id FROM user_farmasi_status status
            JOIN user_rh staff ON staff.id=status.user_id
            WHERE LOWER(COALESCE(staff.unit_code,'roxwood'))=LOWER({unit})
              AND ({target}::integer IS NULL OR status.user_id={target})
              AND status.status='online'
              AND status.last_activity_at <= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - ({warning_seconds} * INTERVAL '1 second')
              AND status.last_activity_at > (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - ({auto_offline_minutes} * INTERVAL '1 minute')
              AND status.auto_offline_at IS NULL
              AND NOT EXISTS (SELECT 1 FROM user_farmasi_notifications n WHERE n.user_id=status.user_id AND n.type='check_online' AND n.is_read=0)
            FOR UPDATE OF status
        ), deadlines AS (
            UPDATE user_farmasi_status status
            SET auto_offline_at=LEAST(status.last_activity_at + ({auto_offline_minutes} * INTERVAL '1 minute'),
                (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') + INTERVAL '2 minutes')
            FROM warned WHERE status.user_id=warned.user_id
            RETURNING status.user_id
        ) INSERT INTO user_farmasi_notifications (user_id,type,message,is_read,created_at)
          SELECT user_id,'check_online','Apakah Anda masih online dan siap melayani farmasi?',0,CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' FROM deadlines"#)
            .statement().await?;
        let expired_users = db::query!(tx, r#"SELECT status.user_id, staff.full_name,
                ({max_duty_minutes}>0 AND EXISTS (SELECT 1 FROM user_farmasi_sessions s WHERE s.user_id=status.user_id
                   AND s.session_end IS NULL AND s.session_start <= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - ({max_duty_minutes} * INTERVAL '1 minute'))) AS duty_hit,
                (status.auto_offline_at IS NOT NULL AND status.auto_offline_at <= CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') AS warning_expired
            FROM user_farmasi_status AS status
            INNER JOIN user_rh AS staff ON staff.id = status.user_id
            WHERE LOWER(COALESCE(staff.unit_code,'roxwood')) = LOWER({unit}) AND status.status = 'online'
              AND ({target}::integer IS NULL OR status.user_id={target})
              AND (status.last_activity_at < (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - ({auto_offline_minutes} * INTERVAL '1 minute')
                   OR status.auto_offline_at <= CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
                   OR ({max_duty_minutes}>0 AND EXISTS (SELECT 1 FROM user_farmasi_sessions s WHERE s.user_id=status.user_id
                     AND s.session_end IS NULL AND s.session_start <= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - ({max_duty_minutes} * INTERVAL '1 minute'))))"#)
            .select().await?;
        for expired_user in expired_users {
            let user_id: i32 = expired_user.try_get("user_id")?;
            let medic_name: String = expired_user.try_get("full_name")?;
            let deadline_hit: bool = expired_user.try_get("duty_hit")?;
            let warning_expired: bool = expired_user.try_get("warning_expired")?;
            let automatic = deadline_hit || warning_expired;
            let updated = db::query!(tx, r#"UPDATE user_farmasi_status
                SET status='offline', last_activity_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta', auto_offline_at=NULL,current_session_number=0
                WHERE user_id={user_id} AND status='online'
                  AND (last_activity_at < (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - ({auto_offline_minutes} * INTERVAL '1 minute')
                       OR auto_offline_at <= CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
                       OR ({max_duty_minutes}>0 AND EXISTS (SELECT 1 FROM user_farmasi_sessions s WHERE s.user_id={user_id}
                         AND s.session_end IS NULL AND s.session_start <= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - ({max_duty_minutes} * INTERVAL '1 minute'))))
                RETURNING user_id"#).select_one().await?;
            if updated.is_none() { continue; }
            db::query!(tx, r#"UPDATE user_farmasi_sessions SET session_end=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
                duration_seconds=GREATEST(EXTRACT(EPOCH FROM ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - session_start))::integer, 0),
                end_reason=CASE WHEN {automatic} THEN 'auto_offline' ELSE 'system' END
                WHERE user_id={user_id} AND session_end IS NULL"#).statement().await?;
            db::query!(tx, "DELETE FROM user_farmasi_notifications WHERE user_id={user_id} AND type='check_online'").statement().await?;
            let description = if deadline_hit {
                format!("Sesi {medic_name} berakhir otomatis karena batas waktu jaga tercapai.")
            } else {
                format!("Sesi {medic_name} berakhir otomatis setelah {auto_offline_minutes} menit tanpa aktivitas.")
            };
            db::query!(tx, r#"INSERT INTO farmasi_activities (activity_type, medic_user_id, medic_name, description, unit_code)
                VALUES ('offline', {user_id}, {medic_name}, {description}, {unit})"#).statement().await?;
            notify_pharmacy_offline(tx, user_id, deadline_hit).await?;
        }
        Ok(())
    }).await?;
    Ok(())
}

async fn notify_pharmacy_offline(
    tx: &mut laravel::db::AnyTransaction<'_>,
    user_id: i32,
    deadline_hit: bool,
) -> laravel::Result<()> {
    let message = if deadline_hit {
        "Sistem mengubah status Anda menjadi OFFLINE karena batas maksimal waktu jaga tercapai. Silakan ONLINE kembali jika masih bertugas dan masa jeda selesai."
    } else {
        "Sistem mengubah status Anda menjadi OFFLINE karena tidak ada aktivitas. Silakan ONLINE kembali jika masih bertugas."
    };
    db::query!(tx, "INSERT INTO user_inbox (user_id,title,message,type,is_read,created_at)
        VALUES ({user_id},'Status Anda OFFLINE',{message},'pharmacy_auto_offline',0,CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')")
        .statement().await?;
    Ok(())
}

const PHARMACY_CAPACITY_MESSAGE: &str = "Jumlah medis yang sedang jaga farmasi sudah maksimal. Silakan hubungi medis yang sedang bertugas. Jika medis tersebut tidak tersedia, minta manager melakukan force offline.";

async fn start_pharmacy_session(
    tx: &mut laravel::db::AnyTransaction<'_>,
    user_id: i32,
    medic_name: &str,
    medic_position: &str,
    unit: &str,
) -> laravel::Result<Option<&'static str>> {
    let settings = db::query!(tx, r#"SELECT COALESCE((SELECT max_online_medics FROM farmasi_online_settings WHERE unit_code = {unit} ORDER BY updated_at DESC NULLS LAST, id DESC LIMIT 1), 0) AS max_online_medics,
                  COALESCE((SELECT max_duty_minutes FROM farmasi_online_settings WHERE unit_code = {unit} ORDER BY updated_at DESC NULLS LAST, id DESC LIMIT 1), 0) AS max_duty_minutes,
                  COALESCE((SELECT auto_offline_minutes FROM farmasi_online_settings WHERE unit_code = {unit} ORDER BY updated_at DESC NULLS LAST, id DESC LIMIT 1), 3) AS auto_offline_minutes,
                  COALESCE((SELECT cooldown_minutes FROM farmasi_online_settings WHERE unit_code = {unit} ORDER BY updated_at DESC NULLS LAST, id DESC LIMIT 1), 0) AS cooldown_minutes"#)
        .select_one().await?.or_abort(500)?;
    let max_online: i32 = settings.try_get("max_online_medics")?;
    let auto_offline_minutes: i32 = settings.try_get("auto_offline_minutes")?;
    let cooldown: i32 = settings.try_get("cooldown_minutes")?;

    let existing = db::query!(tx, r#"SELECT status,
            last_activity_at >= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - ({auto_offline_minutes} * INTERVAL '1 minute') AS fresh,
            (auto_offline_at IS NULL OR auto_offline_at > CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') AS before_deadline
        FROM user_farmasi_status WHERE user_id={user_id}"#).select_one().await?;
    if let Some(row) = existing {
        let status: String = row.try_get("status")?;
        let fresh: bool = row.try_get("fresh")?;
        let before_deadline: bool = row.try_get("before_deadline")?;
        if status == "online" && fresh && before_deadline {
            return Ok(None);
        }
    }

    db::query!(tx, r#"UPDATE user_farmasi_sessions SET session_end=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
        duration_seconds=GREATEST(EXTRACT(EPOCH FROM ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - session_start))::integer, 0),
        end_reason='system' WHERE user_id={user_id} AND session_end IS NULL"#).statement().await?;
    if cooldown > 0 {
        let check = db::query!(tx, r#"SELECT COALESCE(MAX(session_end), TIMESTAMP 'epoch') + ({cooldown} * INTERVAL '1 minute') > CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' AS cooling
            FROM user_farmasi_sessions WHERE user_id={user_id} AND session_end IS NOT NULL"#).select_one().await?.or_abort(500)?;
        let cooling: bool = check.try_get("cooling")?;
        if cooling {
            return Ok(Some("Masa jeda setelah sesi farmasi sebelumnya belum selesai."));
        }
    }
    if max_online > 0 {
        let count = db::query!(tx, r#"SELECT COUNT(*)::integer AS total
            FROM user_farmasi_status AS status
            INNER JOIN user_rh AS staff ON staff.id=status.user_id
            WHERE status.status='online' AND status.last_activity_at >= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - ({auto_offline_minutes} * INTERVAL '1 minute')
              AND (status.auto_offline_at IS NULL OR status.auto_offline_at > CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')
              AND staff.is_active=1 AND LOWER(COALESCE(staff.unit_code,'roxwood'))=LOWER({unit}) AND status.user_id <> {user_id}"#)
            .select_one().await?.or_abort(500)?;
        let total: i32 = count.try_get("total")?;
        if total >= max_online {
            return Ok(Some(PHARMACY_CAPACITY_MESSAGE));
        }
    }

    let session = db::query!(
        tx,
        r#"SELECT COALESCE(MAX(session_number), 0)::integer AS session_number
        FROM user_farmasi_sessions WHERE user_id={user_id}"#
    )
    .select_one()
    .await?
    .or_abort(500)?;
    let previous_session_number: i32 = session.try_get("session_number")?;
    let session_number = previous_session_number + 1;
    db::query!(tx, r#"INSERT INTO user_farmasi_status (user_id, status, last_activity_at, last_confirm_at, auto_offline_at, current_session_number)
        VALUES ({user_id}, 'online', CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta', CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
                NULL, {session_number})
        ON CONFLICT (user_id) DO UPDATE SET status='online', last_activity_at=EXCLUDED.last_activity_at, last_confirm_at=EXCLUDED.last_confirm_at,
        auto_offline_at=EXCLUDED.auto_offline_at, current_session_number=EXCLUDED.current_session_number"#).statement().await?;
    db::query!(tx, r#"INSERT INTO user_farmasi_sessions (user_id, medic_name, medic_jabatan, session_start, session_number, runtime_created)
        VALUES ({user_id}, {medic_name}, {medic_position}, CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta', {session_number}, TRUE)"#).statement().await?;
    let description = format!("{medic_name} mulai sesi online farmasi.");
    db::query!(
        tx,
        r#"INSERT INTO farmasi_activities (activity_type, medic_user_id, medic_name, description, unit_code)
        VALUES ('online', {user_id}, {medic_name}, {description}, {unit})"#
    )
    .statement()
    .await?;
    Ok(None)
}

pub async fn update_settings(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<crate::http::unit_scope::WriteUnitQuery>,
    Valid(form): Valid<UpdatePharmacySettings>,
) -> laravel::Result<Redirect> {
    require_pharmacy_access(&user).await?;
    let unit = crate::http::unit_scope::write_unit(&user, query.unit.as_deref()).await?;
    if !can_manage_unit(&user, &unit) {
        laravel::abort!(403);
    }
    save_pharmacy_settings(
        &user,
        &unit,
        form.max_online_medics,
        form.max_duty_minutes,
        Some(form.auto_offline_minutes),
        form.cooldown_minutes,
    )
    .await?;
    Ok(pharmacy_redirect(&unit, query.unit.is_some()).with("status", "Pengaturan medis online berhasil diperbarui."))
}

async fn save_pharmacy_settings(
    user: &UserRh,
    unit: &str,
    max_online: i32,
    max_duty: i32,
    auto_offline: Option<i32>,
    cooldown: i32,
) -> laravel::Result<()> {
    let user_id = user.id as i32;
    let description = format!(
        "Update setting Medis Online - Max Medis: {max_online}, Max Waktu: {max_duty} menit, Cooldown: {cooldown} menit"
    );
    db::transaction(async |tx| {
        let lock = format!("{unit}-pharmacy-presence");
        db::query!(tx, "SELECT pg_advisory_xact_lock(hashtextextended({lock}, 0))")
            .statement()
            .await?;
        db::query!(
            tx,
            r#"INSERT INTO farmasi_online_settings
            (max_online_medics,max_duty_minutes,auto_offline_minutes,cooldown_minutes,updated_by,unit_code)
            VALUES ({max_online},{max_duty},COALESCE({auto_offline},
              (SELECT auto_offline_minutes FROM farmasi_online_settings WHERE unit_code={unit}
               ORDER BY updated_at DESC NULLS LAST,id DESC LIMIT 1),3),{cooldown},{user_id},{unit})"#
        )
        .statement()
        .await?;
        db::query!(
            tx,
            "INSERT INTO farmasi_activities (activity_type,medic_user_id,medic_name,description,unit_code)
            VALUES ('settings_update',{user_id},{user.full_name},{description},{unit})"
        )
        .statement()
        .await?;
        Ok(())
    })
    .await
}

pub async fn status(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<crate::http::unit_scope::WriteUnitQuery>,
    Valid(form): Valid<UpdatePharmacyPresence>,
) -> laravel::Result<Redirect> {
    require_pharmacy_access(&user).await?;
    let unit = crate::http::unit_scope::write_unit(&user, query.unit.as_deref()).await?;
    require_own_pharmacy_unit(&user, &unit)?;
    if let Some(message) = change_presence(&user, &unit, &form.status).await? {
        invalid!(status => message);
    }
    Ok(pharmacy_redirect(&unit, query.unit.is_some()).with(
        "status",
        if form.status == "online" {
            "Status Anda sekarang online."
        } else {
            "Status Anda sekarang offline."
        },
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyPharmacyPresence {
    status: Option<String>,
}

pub async fn legacy_toggle_presence(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyPharmacyPresence>,
) -> laravel::Result<Json<Value>> {
    require_pharmacy_access(&user).await?;
    let status = form.status.as_deref().unwrap_or_default().trim();
    if !matches!(status, "online" | "offline") {
        return Ok(Json(
            serde_json::json!({"success":false,"message":"Status tidak valid"}),
        ));
    }
    let unit = pharmacy_unit(&user, None);
    require_own_pharmacy_unit(&user, &unit)?;
    if let Some(message) = change_presence(&user, &unit, status).await? {
        return Ok(Json(serde_json::json!({"success":false,"message":message})));
    }
    Ok(Json(serde_json::json!({"success":true,"status":status})))
}

pub async fn legacy_confirm_presence(
    Authenticated(user): Authenticated<UserRh>,
) -> laravel::Result<laravel::http::Response> {
    require_pharmacy_access(&user).await?;
    let unit = pharmacy_unit(&user, None);
    require_own_pharmacy_unit(&user, &unit)?;
    let user_id = user.id as i32;
    let confirmed = db::transaction(async |tx| {
        let presence_lock = format!("{unit}-pharmacy-presence");
        db::query!(tx, "SELECT pg_advisory_xact_lock(hashtextextended({presence_lock}, 0))")
            .statement()
            .await?;
        let updated = db::query!(
            tx,
            r#"UPDATE user_farmasi_status
            SET last_confirm_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
                last_activity_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta', auto_offline_at=NULL
            WHERE user_id={user_id} AND status='online'
              AND (auto_offline_at IS NULL OR auto_offline_at > CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')
              AND last_activity_at > (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') -
                (COALESCE((SELECT auto_offline_minutes FROM farmasi_online_settings WHERE unit_code={unit}
                  ORDER BY updated_at DESC NULLS LAST,id DESC LIMIT 1),3) * INTERVAL '1 minute')
            RETURNING user_id"#
        )
        .select_one()
        .await?;
        if updated.is_none() {
            return Ok(false);
        }
        db::query!(
            tx,
            "UPDATE user_farmasi_notifications SET is_read=1 WHERE user_id={user_id} AND type='check_online'"
        )
        .statement()
        .await?;
        Ok(true)
    })
    .await?;
    if !confirmed {
        return Ok((StatusCode::UNPROCESSABLE_ENTITY, "Sesi farmasi sudah berakhir.").into_response());
    }
    Ok("OK".into_response())
}

pub async fn legacy_offline_presence(
    Authenticated(user): Authenticated<UserRh>,
) -> laravel::Result<laravel::http::Response> {
    require_pharmacy_access(&user).await?;
    let unit = pharmacy_unit(&user, None);
    require_own_pharmacy_unit(&user, &unit)?;
    change_presence(&user, &unit, "offline").await?;
    let user_id = user.id as i32;
    db::query!("DELETE FROM user_farmasi_notifications WHERE user_id={user_id}")
        .statement()
        .await?;
    Ok("OK".into_response())
}

async fn change_presence(user: &UserRh, unit: &str, status: &str) -> laravel::Result<Option<&'static str>> {
    let user_id = user.id as i32;
    let profile = db::query!(r#"SELECT full_name, position, unit_code, is_active FROM user_rh WHERE id = {user_id}"#)
        .select_one()
        .await?
        .or_abort(404)?;
    let medic_name: String = profile.try_get("full_name")?;
    let position: Option<String> = profile.try_get("position")?;
    let unit_code: Option<String> = profile.try_get("unit_code")?;
    let is_active: i16 = profile.try_get("is_active")?;
    if is_active != 1
        || !unit_code
            .as_deref()
            .is_some_and(|own_unit| own_unit.eq_ignore_ascii_case(unit))
        || position.as_deref().unwrap_or("").trim().is_empty()
    {
        invalid!(status => "Hanya medis unit ini yang aktif dengan jabatan yang dapat mengubah status.");
    }
    let medic_position = position.unwrap_or_default();

    db::transaction(async |tx| {
        let presence_lock = format!("{unit}-pharmacy-presence");
        db::query!(tx, r#"SELECT pg_advisory_xact_lock(hashtextextended({presence_lock}, 0))"#).statement().await?;
        if status == "online" {
            return start_pharmacy_session(tx, user_id, &medic_name, &medic_position, unit).await;
        } else {
            db::query!(tx, r#"UPDATE user_farmasi_sessions SET session_end=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta', duration_seconds=GREATEST(EXTRACT(EPOCH FROM ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - session_start))::integer, 0), end_reason='manual_offline'
                WHERE user_id={user_id} AND session_end IS NULL"#).statement().await?;
            db::query!(tx, r#"INSERT INTO user_farmasi_status (user_id, status, last_activity_at, last_confirm_at, auto_offline_at)
                VALUES ({user_id}, 'offline', CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta', CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta', NULL)
                ON CONFLICT (user_id) DO UPDATE SET status='offline', last_activity_at=EXCLUDED.last_activity_at, last_confirm_at=EXCLUDED.last_confirm_at, auto_offline_at=NULL, current_session_number=0"#).statement().await?;
            db::query!(tx, "DELETE FROM user_farmasi_notifications WHERE user_id={user_id} AND type='check_online'").statement().await?;
            let description = format!("{medic_name} mengakhiri sesi online farmasi.");
            db::query!(tx, r#"INSERT INTO farmasi_activities (activity_type, medic_user_id, medic_name, description, unit_code) VALUES ('offline', {user_id}, {medic_name}, {description}, {unit})"#).statement().await?;
        }
        Ok(None)
    }).await
}

pub async fn heartbeat(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<crate::http::unit_scope::WriteUnitQuery>,
) -> laravel::Result<Json<PharmacyHeartbeat>> {
    require_pharmacy_access(&user).await?;
    let unit = crate::http::unit_scope::write_unit(&user, query.unit.as_deref()).await?;
    require_own_pharmacy_unit(&user, &unit)?;
    refresh_presence(&user, &unit).await
}

pub async fn global_heartbeat(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Json<PharmacyHeartbeat>> {
    let unit = pharmacy_unit(&user, None);
    refresh_presence(&user, &unit).await
}

pub async fn legacy_heartbeat(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Json<Value>> {
    let key = format!("pharmacy-heartbeat:{}", user.id);
    let limit = Limit::per_minute(120);
    rate_limit::check(&key, limit).await??;
    rate_limit::hit(&key, limit).await?;
    let unit = pharmacy_unit(&user, None);
    let Json(presence) = refresh_presence(&user, &unit).await?;
    if presence.status != "online" {
        return Ok(Json(serde_json::json!({"active": false})));
    }
    let time: String = db::query!("SELECT to_char(last_activity_at, 'YYYY-MM-DD HH24:MI:SS') AS time FROM user_farmasi_status WHERE user_id={user.id}::bigint")
        .select_one().await?.or_abort(500)?.try_get("time")?;
    Ok(Json(serde_json::json!({"active": true, "time": time})))
}

pub async fn legacy_activity_ping(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<StatusCode> {
    let key = format!("pharmacy-activity-ping:{}", user.id);
    let limit = Limit::per_minute(120);
    rate_limit::check(&key, limit).await??;
    rate_limit::hit(&key, limit).await?;
    let unit = pharmacy_unit(&user, None);
    let Json(_) = refresh_presence(&user, &unit).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn refresh_presence(user: &UserRh, unit: &str) -> laravel::Result<Json<PharmacyHeartbeat>> {
    let user_id = user.id as i32;
    let settings = db::query!(r#"SELECT COALESCE((SELECT auto_offline_minutes FROM farmasi_online_settings WHERE unit_code = {unit} ORDER BY updated_at DESC NULLS LAST, id DESC LIMIT 1), 3) AS auto_offline_minutes,
        COALESCE((SELECT max_duty_minutes FROM farmasi_online_settings WHERE unit_code = {unit} ORDER BY updated_at DESC NULLS LAST, id DESC LIMIT 1),0) AS max_duty_minutes"#)
        .select_one().await?.or_abort(500)?;
    let auto_offline_minutes: i32 = settings.try_get("auto_offline_minutes")?;
    let max_duty_minutes: i32 = settings.try_get("max_duty_minutes")?;
    let result = db::query!(
        r#"UPDATE user_farmasi_status AS status
        SET last_activity_at = CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
        WHERE status.user_id = {user_id} AND status.status = 'online'
          AND status.last_activity_at >= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - ({auto_offline_minutes} * INTERVAL '1 minute')
          AND (status.auto_offline_at IS NULL OR status.auto_offline_at > CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')
          AND NOT EXISTS (SELECT 1 FROM user_farmasi_notifications n WHERE n.user_id=status.user_id AND n.type='check_online' AND n.is_read=0)
          AND NOT ({max_duty_minutes}>0 AND EXISTS (SELECT 1 FROM user_farmasi_sessions s WHERE s.user_id=status.user_id
            AND s.session_end IS NULL AND s.session_start <= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - ({max_duty_minutes} * INTERVAL '1 minute')))
        RETURNING status.user_id"#
    )
    .select_one()
    .await?;
    if result.is_some() {
        return Ok(Json(PharmacyHeartbeat {
            status: "online".to_owned(),
            message: None,
        }));
    }
    expire_pharmacy_sessions(unit, Some(user_id)).await?;
    let profile = db::query!(r#"SELECT full_name FROM user_rh WHERE id = {user_id}"#)
        .select_one()
        .await?
        .or_abort(404)?;
    let medic_name: String = profile.try_get("full_name")?;
    let deadline_hit = db::transaction(async |tx| {
        let deadline = db::query!(tx, r#"SELECT (auto_offline_at IS NOT NULL AND auto_offline_at <= CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') AS deadline_hit,
                (last_activity_at < (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - ({auto_offline_minutes} * INTERVAL '1 minute')) AS stale
            FROM user_farmasi_status WHERE user_id={user_id} AND status='online' FOR UPDATE"#).select_one().await?;
        let Some(deadline) = deadline else { return Ok((false, None)); };
        let deadline_hit: bool = deadline.try_get("deadline_hit")?;
        let stale: bool = deadline.try_get("stale")?;
        if !deadline_hit && !stale {
            return Ok((true, None));
        }
        db::query!(tx, r#"UPDATE user_farmasi_sessions SET session_end=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta', duration_seconds=GREATEST(EXTRACT(EPOCH FROM ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - session_start))::integer, 0), end_reason=CASE WHEN {deadline_hit} THEN 'auto_offline' ELSE 'system' END WHERE user_id={user_id} AND session_end IS NULL"#).statement().await?;
        db::query!(tx, r#"UPDATE user_farmasi_status SET status='offline', last_activity_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta', auto_offline_at=NULL,current_session_number=0 WHERE user_id={user_id}"#).statement().await?;
        let description = if deadline_hit { format!("Sesi {medic_name} berakhir otomatis karena batas waktu jaga tercapai.") } else { format!("Sesi {medic_name} berakhir otomatis karena heartbeat terputus.") };
        db::query!(tx, r#"INSERT INTO farmasi_activities (activity_type, medic_user_id, medic_name, description, unit_code) VALUES ('offline', {user_id}, {medic_name}, {description}, {unit})"#).statement().await?;
        notify_pharmacy_offline(tx, user_id, deadline_hit).await?;
        Ok((false, Some(deadline_hit)))
    }).await?;
    let (online, deadline_hit) = deadline_hit;
    Ok(Json(PharmacyHeartbeat {
        status: if online { "online" } else { "offline" }.to_owned(),
        message: deadline_hit.map(|hit| {
            if hit {
                "Batas waktu jaga tercapai; sesi diakhiri otomatis."
            } else {
                "Sesi online telah berakhir karena heartbeat tidak aktif."
            }
            .to_owned()
        }),
    }))
}

pub async fn force_offline(
    Authenticated(manager): Authenticated<UserRh>,
    Params(target_user_id): Params<i32>,
    Query(query): Query<crate::http::unit_scope::WriteUnitQuery>,
    Valid(form): Valid<ForceOfflineMedic>,
) -> laravel::Result<Redirect> {
    require_pharmacy_access(&manager).await?;
    let unit = crate::http::unit_scope::write_unit(&manager, query.unit.as_deref()).await?;
    if !can_manage_unit(&manager, &unit) {
        laravel::abort!(403);
    }
    force_pharmacy_offline(&manager, &unit, target_user_id, form.reason.trim()).await?;
    Ok(pharmacy_redirect(&unit, query.unit.is_some()).with(
        "status",
        "Medis berhasil di-force offline; sesi dan alasannya tercatat.",
    ))
}

async fn force_pharmacy_offline(
    manager: &UserRh,
    unit: &str,
    target_user_id: i32,
    reason: &str,
) -> laravel::Result<()> {
    if !(5..=160).contains(&reason.chars().count()) {
        invalid!(reason => "Alasan harus berisi 5 sampai 160 karakter.");
    }
    let manager_id = manager.id as i32;
    let manager_name = manager.full_name.clone();
    let target = db::query!(
        r#"SELECT full_name FROM user_rh WHERE id={target_user_id} AND LOWER(COALESCE(unit_code, 'roxwood'))=LOWER({unit})"#
    )
    .select_one()
    .await?
    .or_abort(404)?;
    let target_name: String = target.try_get("full_name")?;

    db::transaction(async |tx| {
        let presence_lock = format!("{unit}-pharmacy-presence");
        db::query!(tx, r#"SELECT pg_advisory_xact_lock(hashtextextended({presence_lock}, 0))"#).statement().await?;
        let updated = db::query!(tx, r#"UPDATE user_farmasi_status SET status='offline',
            last_activity_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
            last_confirm_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta', auto_offline_at=NULL,current_session_number=0
            WHERE user_id={target_user_id} AND status='online' RETURNING user_id"#).select_one().await?;
        if updated.is_none() {
            invalid!(reason => "Medis tersebut sudah tidak berstatus online.");
        }
        db::query!(tx, r#"UPDATE user_farmasi_sessions SET session_end=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
            duration_seconds=GREATEST(EXTRACT(EPOCH FROM ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - session_start))::integer, 0),
            end_reason='force_offline', ended_by_user_id={manager_id}
            WHERE user_id={target_user_id} AND session_end IS NULL"#).statement().await?;
        db::query!(tx, "DELETE FROM user_farmasi_notifications WHERE user_id={target_user_id} AND type='check_online'").statement().await?;
        db::query!(tx, r#"INSERT INTO user_farmasi_force_logs (target_user_id, forced_by_user_id, reason, forced_at)
            VALUES ({target_user_id}, {manager_id}, {reason}, CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')"#).statement().await?;
        let description = format!("{manager_name} melakukan force offline untuk {target_name}. Alasan: {reason}");
        db::query!(tx, r#"INSERT INTO farmasi_activities (activity_type, medic_user_id, medic_name, description, unit_code)
            VALUES ('force_offline', {manager_id}, {manager_name}, {description}, {unit})"#).statement().await?;
        let notification_title = "Sesi Farmasi Diakhiri Manager";
        let notification_message = format!("Sesi farmasi Anda diakhiri oleh {manager_name}. Alasan: {reason}");
        db::query!(tx, r#"INSERT INTO user_inbox (user_id, title, message, type, is_read, created_at)
            VALUES ({target_user_id}, {notification_title}, LEFT({notification_message}, 255), 'pharmacy_force_offline', 0, CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')"#).statement().await?;
        Ok(())
    }).await
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyForceOffline {
    target_user_id: Option<i32>,
    reason: Option<String>,
}

pub async fn legacy_force_offline(
    Authenticated(manager): Authenticated<UserRh>,
    Valid(form): Valid<LegacyForceOffline>,
) -> laravel::Result<Json<Value>> {
    require_pharmacy_access(&manager).await?;
    let unit = pharmacy_unit(&manager, None);
    if !can_manage_unit(&manager, &unit) {
        laravel::abort!(403);
    }
    let target = form.target_user_id.unwrap_or_default();
    let reason = form.reason.as_deref().unwrap_or_default().trim();
    if target <= 0 || !(5..=160).contains(&reason.chars().count()) {
        return Ok(Json(serde_json::json!({"success":false,"message":"Data tidak valid"})));
    }
    force_pharmacy_offline(&manager, &unit, target, reason).await?;
    Ok(Json(serde_json::json!({"success":true})))
}

pub async fn eligibility(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Query(query): Query<PharmacyEligibilityQuery>,
) -> laravel::Result<Json<PharmacyEligibility>> {
    require_pharmacy_access(&user).await?;
    let (unit, _) = crate::http::unit_scope::selected_in_session(&user, query.unit.as_deref(), &session, false).await?;
    let citizen_id = query.citizen_id.trim().to_ascii_uppercase();
    if !citizen_id.bytes().all(|byte| byte.is_ascii_alphanumeric())
        || citizen_id.bytes().all(|byte| byte.is_ascii_digit())
    {
        invalid!(citizen_id => "Citizen ID harus berisi huruf dan/atau angka.");
    }

    let clock = db::query!(r#"SELECT (EXTRACT(EPOCH FROM CURRENT_TIMESTAMP) * 1000)::bigint AS server_now_ms"#)
        .select_one()
        .await?
        .or_abort(500)?;
    let server_now_ms: i64 = clock.try_get("server_now_ms")?;
    let blacklist = db::query!(
        r#"SELECT note FROM consumer_blacklist
           WHERE regexp_replace(UPPER(COALESCE(consumer_name_key, '')), '[^A-Z0-9]', '', 'g') = {citizen_id}
             AND is_active = 1 ORDER BY updated_at DESC, id DESC LIMIT 1"#
    )
    .select_one()
    .await?;
    if let Some(row) = blacklist {
        let note: Option<String> = row.try_get("note")?;
        return Ok(Json(PharmacyEligibility {
            eligible: false,
            message: "Citizen ID diblokir dari transaksi farmasi. Hubungi manager untuk informasi lebih lanjut."
                .to_owned(),
            mdt_status: "blocked".to_owned(),
            transaction_time: None,
            transaction_weekday: None,
            package_name: None,
            medic_name: None,
            available_at_ms: None,
            profile_name: None,
            profile_gender: None,
            profile_birth_date: None,
            profile_job: None,
            history: None,
            blacklist_note: note,
            cooperation: None,
            server_now_ms,
        }));
    }
    let sale = db::query!(
        r#"SELECT TO_CHAR(sales.created_at, 'DD Mon YYYY HH24:MI:SS') AS transaction_time,
                  EXTRACT(ISODOW FROM sales.created_at)::integer AS transaction_weekday,
                  sales.package_name,
                  COALESCE(NULLIF(BTRIM(medic.full_name), ''), sales.medic_name) AS medic_name,
                  (EXTRACT(EPOCH FROM ((sales.created_at::date + INTERVAL '1 day') AT TIME ZONE 'Asia/Jakarta')) * 1000)::bigint AS available_at_ms
           FROM pharmacy_eligibility_sales AS sales
           LEFT JOIN user_rh AS medic ON medic.id = sales.medic_user_id
           WHERE regexp_replace(UPPER(COALESCE(sales.consumer_name, '')), '[^A-Z0-9]', '', 'g') = {citizen_id}
             AND LOWER(COALESCE(sales.unit_code, 'roxwood')) = LOWER({unit})
             AND COALESCE(sales.cooperation_claimed_free,0)=0
             AND sales.created_at >= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date::timestamp
             AND sales.created_at < ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date + INTERVAL '1 day')::timestamp
           ORDER BY sales.created_at DESC, sales.id DESC
           LIMIT 1"#
    )
    .select_one()
    .await?;

    let consumer_profile = local_consumer_profile(&citizen_id).await?;
    let used_consumer_profile = consumer_profile.is_some();
    let verification = verify_buyer(&unit, &citizen_id, consumer_profile).await?;
    let profile = match &verification {
        MdtVerification::Found(profile) => Some(profile),
        _ => None,
    };
    let profile_name = profile.and_then(|profile| profile.name.clone());
    let profile_gender = profile.and_then(|profile| profile.gender.clone());
    let profile_birth_date = profile.and_then(|profile| profile.birth_date.clone());
    let profile_job = profile.and_then(|p| p.job.clone());
    let history = if profile.is_some() {
        // Match the receipt grouping used by the transaction list, including standalone archive rows.
        let row = db::query!(
            r#"SELECT to_char(max(s.created_at), 'DD Mon YYYY HH24:MI') AS last_purchase,
                      count(DISTINCT (s.created_at, s.consumer_name, s.medic_name, s.medic_jabatan,
                          s.medic_user_id, local.cooperation_member_id, coalesce(s.cooperation_claimed_free,0)=1,
                          CASE WHEN NOT s.locally_editable THEN s.id END)) AS transaction_count,
                      coalesce(sum(s.price),0)::bigint AS total_spent
               FROM pharmacy_summary_sales s
               LEFT JOIN sales local ON local.id=s.id AND s.locally_editable
               WHERE lower(coalesce(s.unit_code,'roxwood'))=lower({unit})
                 AND regexp_replace(upper(coalesce(s.consumer_name,'')), '[^A-Z0-9]', '', 'g')={citizen_id}"#
        ).select_one().await?.or_abort(500)?;
        Some(BuyerHistory {
            last_purchase: row.try_get("last_purchase")?,
            transaction_count: row.try_get("transaction_count")?,
            total_spent: row.try_get("total_spent")?,
        })
    } else {
        None
    };
    let cooperation = super::pharmacy_cooperation::lookup(&unit, &citizen_id).await?;

    match sale.filter(|_| !matches!(&verification, MdtVerification::NotFound)) {
        Some(_) if cooperation.is_some() && profile.is_some() => Ok(Json(PharmacyEligibility {
            eligible: true,
            message: "Anggota kerja sama dapat menggunakan hak paket sesuai periode.".to_owned(),
            mdt_status: "found".to_owned(),
            transaction_time: None,
            transaction_weekday: None,
            package_name: None,
            medic_name: None,
            available_at_ms: None,
            profile_name,
            profile_gender,
            profile_birth_date,
            profile_job,
            history,
            blacklist_note: None,
            cooperation,
            server_now_ms,
        })),
        Some(row) => Ok(Json(PharmacyEligibility {
            eligible: false,
            message: "Citizen ID ini sudah memiliki transaksi hari ini.".to_owned(),
            mdt_status: if profile.is_some() { "found" } else { "not_checked" }.to_owned(),
            transaction_time: Some(row.try_get("transaction_time")?),
            transaction_weekday: Some(row.try_get("transaction_weekday")?),
            package_name: Some(row.try_get("package_name")?),
            medic_name: Some(row.try_get("medic_name")?),
            available_at_ms: Some(row.try_get("available_at_ms")?),
            profile_name,
            profile_gender,
            profile_birth_date,
            profile_job,
            history,
            blacklist_note: None,
            cooperation,
            server_now_ms,
        })),
        None => {
            let (eligible, mdt_status, message) = match verification {
                MdtVerification::Found(_) if used_consumer_profile => (
                    true,
                    "found",
                    "Data konsumen ditemukan dan tersedia untuk transaksi hari ini.",
                ),
                MdtVerification::Found(_) => (
                    true,
                    "found",
                    "Citizen ID ditemukan di MDT dan tersedia untuk transaksi hari ini.",
                ),
                MdtVerification::NotFound => (
                    false,
                    "not_found",
                    MISSING_CITIZEN,
                ),
                MdtVerification::Unavailable => (
                    false,
                    "unavailable",
                    "MDT belum tersedia. Citizen ID perlu diperiksa saat penggajian.",
                ),
                MdtVerification::AuthenticationRequired => (
                    false,
                    "auth_required",
                    "Akses server ke MDT ditolak. Minta pengelola memeriksa otorisasi MDT sebelum mencoba lagi.",
                ),
            };
            Ok(Json(PharmacyEligibility {
                eligible,
                message: message.to_owned(),
                mdt_status: mdt_status.to_owned(),
                transaction_time: None,
                transaction_weekday: None,
                package_name: None,
                medic_name: None,
                available_at_ms: None,
                profile_name,
                profile_gender,
                profile_birth_date,
                profile_job,
                history,
                blacklist_note: None,
                cooperation,
                server_now_ms,
            }))
        }
    }
}

pub async fn buyer_suggestions(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Query(query): Query<PharmacyBuyerSuggestionsQuery>,
) -> laravel::Result<Json<Vec<PharmacyBuyerSuggestion>>> {
    require_pharmacy_access(&user).await?;
    let (unit, _) = crate::http::unit_scope::selected_in_session(&user, query.unit.as_deref(), &session, false).await?;
    let search = query.query.trim().to_ascii_uppercase();
    let pattern = format!("{search}%");
    let suggestions = db::query!(
        r#"WITH purchases AS (
               SELECT regexp_replace(UPPER(sales.consumer_name), '[^A-Z0-9]', '', 'g') AS cid,
                      MAX(sales.created_at) AS latest
               FROM pharmacy_summary_sales sales
               WHERE LOWER(COALESCE(sales.unit_code, 'roxwood')) = LOWER({unit})
               GROUP BY 1
           ), buyers AS (
               SELECT COALESCE(p.cid, c.citizen_id) AS citizen_id, p.latest,
                      COALESCE(NULLIF(BTRIM(c.name), ''), NULLIF(MAX(CONCAT_WS(' ', patient.first_name, patient.last_name)), '')) AS patient_name
               FROM purchases p FULL JOIN consumer_profiles c ON c.citizen_id = p.cid
               LEFT JOIN identity_master patient
                 ON regexp_replace(UPPER(patient.citizen_id), '[^A-Z0-9]', '', 'g') = COALESCE(p.cid, c.citizen_id)
               GROUP BY 1, p.latest, c.name
           )
           SELECT citizen_id, patient_name,
                  COALESCE(TO_CHAR(latest, 'DD Mon YYYY HH24:MI'), 'Belum pernah membeli') AS last_transaction_at
           FROM buyers
           WHERE citizen_id ILIKE {pattern} OR patient_name ILIKE {pattern}
           ORDER BY (citizen_id = {search}) DESC, latest DESC NULLS LAST, citizen_id
           LIMIT 10"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| {
        Ok(PharmacyBuyerSuggestion {
            citizen_id: row.try_get("citizen_id")?,
            patient_name: row.try_get("patient_name")?,
            last_transaction_at: row.try_get("last_transaction_at")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;

    Ok(Json(suggestions))
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Query(query): Query<crate::http::unit_scope::WriteUnitQuery>,
    Valid(form): Valid<StorePharmacyTransaction>,
) -> laravel::Result<Redirect> {
    let unit = crate::http::unit_scope::write_unit(&user, query.unit.as_deref()).await?;
    store_pharmacy_transaction(user, session, unit, query.unit.is_some(), form).await
}

async fn store_pharmacy_transaction(
    user: UserRh,
    session: Session,
    unit: String,
    requested_unit: bool,
    form: StorePharmacyTransaction,
) -> laravel::Result<Redirect> {
    require_pharmacy_access(&user).await?;
    require_own_pharmacy_unit(&user, &unit)?;
    let now = transaction_timestamp();
    if let Some(last) = session.get::<i64>("pharmacy_last_transaction_at") {
        let remaining = 10 - (now - last);
        if remaining > 0 && remaining <= 10 {
            invalid!(consumer_name => format!("Mohon tunggu {remaining} detik sebelum input transaksi berikutnya."));
        }
    }
    let citizen_id = form.consumer_name.trim().to_ascii_uppercase();
    validate_citizen_id(&citizen_id)?;

    let user_id = user.id as i32;
    let profile = db::query!(
        r#"SELECT full_name, position, unit_code, is_active
           FROM user_rh WHERE id = {user_id}"#
    )
    .select_one()
    .await?
    .or_abort(404)?;
    let medic_name: String = profile.try_get("full_name")?;
    let position: Option<String> = profile.try_get("position")?;
    let unit_code: Option<String> = profile.try_get("unit_code")?;
    let is_active: i16 = profile.try_get("is_active")?;
    let Some(position) = position.filter(|position| !position.trim().is_empty()) else {
        invalid!(package_mode => "Lengkapi jabatan pada profil sebelum mencatat transaksi.");
    };
    if is_active != 1
        || !unit_code
            .as_deref()
            .is_some_and(|unit| unit.eq_ignore_ascii_case(&pharmacy_unit(&user, Some(&unit))))
    {
        invalid!(package_mode => "Transaksi farmasi hanya dapat dicatat oleh akun medis unit ini yang aktif.");
    }

    let blacklist = db::query!(
        r#"SELECT note FROM consumer_blacklist
           WHERE regexp_replace(UPPER(COALESCE(consumer_name_key, '')), '[^A-Z0-9]', '', 'g') = {citizen_id}
             AND is_active = 1 ORDER BY updated_at DESC, id DESC LIMIT 1"#
    )
    .select_one()
    .await?;
    if let Some(row) = blacklist {
        let note: Option<String> = row.try_get("note")?;
        let medic_id = user.id as i64;
        let description = format!(
            "Percobaan transaksi ditolak untuk Citizen ID {citizen_id}; konsumen masuk daftar blokir. Petugas: {medic_name}."
        );
        let notification = format!(
            "{description} Catatan: {}",
            note.as_deref().unwrap_or("Tidak ada catatan.")
        );
        db::transaction(async |tx| {
            db::query!(
                tx,
                r#"INSERT INTO farmasi_activities (activity_type, medic_user_id, medic_name, description, unit_code)
                             VALUES ('blacklist_rejected', {medic_id}, {medic_name}, {description}, {unit})"#
            )
            .statement()
            .await?;
            notify_farmasi_managers(
                tx,
                &unit,
                "Percobaan Transaksi Konsumen Diblokir",
                &notification,
                "pharmacy_blacklist_rejected",
            )
            .await?;
            Ok(())
        })
        .await?;
        invalid!(consumer_name => "Citizen ID ini diblokir untuk transaksi farmasi. Percobaan telah dilaporkan ke manager.");
    }

    let consumer_profile = local_consumer_profile(&citizen_id).await?;
    let verification = verify_buyer(&unit, &citizen_id, consumer_profile).await?;
    let mdt_review = matches!(
        &verification,
        MdtVerification::Unavailable | MdtVerification::AuthenticationRequired
    );
    let reported_name = form
        .mdt_reported_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && mdt_review);
    if let Some(name) = reported_name {
        if form.mdt_reported_id.as_deref() != Some(citizen_id.as_str()) || name.chars().any(char::is_control) {
            invalid!(consumer_name => "Profil MDT pribadi tidak cocok dengan Citizen ID.");
        }
    }
    match verification {
        MdtVerification::Found(_) => {}
        MdtVerification::NotFound => {
            let medic_id = user.id as i64;
            let description = format!(
                "Percobaan transaksi ditolak: Citizen ID {citizen_id} tidak ditemukan di MDT. Petugas: {medic_name}."
            );
            let notification = format!(
                "Percobaan transaksi farmasi ditolak. Citizen ID {citizen_id} tidak ditemukan di MDT. Petugas: {medic_name}. Waktu: {} WIB.",
                jakarta_now_text().await.unwrap_or_else(|| "tidak diketahui".to_owned())
            );
            db::transaction(async |tx| {
                db::query!(
                    tx,
                    r#"INSERT INTO farmasi_activities (activity_type, medic_user_id, medic_name, description, unit_code)
                       VALUES ('mdt_rejected', {medic_id}, {medic_name}, {description}, {unit})"#
                )
                .statement()
                .await?;
                notify_farmasi_managers(
                    tx,
                    &unit,
                    "Percobaan Transaksi Farmasi Ditolak",
                    &notification,
                    "pharmacy_mdt_rejected",
                )
                .await?;
                Ok(())
            })
            .await?;
            invalid!(consumer_name => MISSING_CITIZEN);
        }
        MdtVerification::Unavailable | MdtVerification::AuthenticationRequired => {
            if !form.confirm_mdt_review {
                invalid!(consumer_name => "MDT tidak tersedia. Konfirmasikan pemeriksaan Citizen ID saat penggajian.");
            }
        }
    }

    let (package_id, package_name, price, bandage_qty, ifaks_qty, painkiller_qty) = selected_package(
        &unit,
        &form.package_mode,
        form.package_main,
        form.package_bandage,
        form.package_ifaks,
        form.package_painkiller,
    )
    .await?;
    if !form.confirm_over_limit {
        if let Some(message) = quantity_limit_message(bandage_qty, ifaks_qty, painkiller_qty) {
            invalid!(package_mode => message);
        }
    }

    let note = form.keterangan.filter(|value| !value.trim().is_empty());
    db::transaction(async |tx| {
        let presence_lock = format!("{unit}-pharmacy-presence");
        db::query!(
            tx,
            r#"SELECT pg_advisory_xact_lock(hashtextextended({presence_lock}, 0))"#
        )
        .statement()
        .await?;
        if let Some(message) = start_pharmacy_session(tx, user_id, &medic_name, &position, &unit).await? {
            invalid!(package_mode => message);
        }
        lock_citizen_day(tx, &unit, &citizen_id).await?;
        let cooperation = super::pharmacy_cooperation::status(tx, &unit, &citizen_id, true, 0).await?;
        let duplicate = db::query!(
            tx,
            r#"SELECT id FROM pharmacy_eligibility_sales
               WHERE regexp_replace(UPPER(COALESCE(consumer_name, '')), '[^A-Z0-9]', '', 'g') = {citizen_id}
                 AND LOWER(COALESCE(unit_code, 'roxwood')) = LOWER({unit})
                 AND COALESCE(cooperation_claimed_free,0)=0
                 AND created_at >= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date::timestamp
                 AND created_at < ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date + INTERVAL '1 day')::timestamp
               LIMIT 1"#
        )
        .select_one()
        .await?;
        if duplicate.is_some() && cooperation.is_none() {
            invalid!(consumer_name => "Citizen ID ini sudah memiliki transaksi hari ini.");
        }
        let identity = db::query!(
            tx,
            r#"SELECT id::integer AS id FROM identity_master WHERE regexp_replace(UPPER(COALESCE(citizen_id, '')), '[^A-Z0-9]', '', 'g') = {citizen_id} LIMIT 1"#
        )
        .select_one()
        .await?;
        let identity_id: Option<i32> = match identity {
            Some(row) => Some(row.try_get("id")?),
            None => None,
        };
        let lines = if form.package_mode == "custom" && cooperation.is_some() {
            cooperation_package_lines(tx, [form.package_bandage, form.package_ifaks, form.package_painkiller]).await?
        } else {
            vec![SaleLine {
                id: package_id,
                name: package_name.clone(),
                price,
                bandage: bandage_qty,
                ifaks: ifaks_qty,
                painkiller: painkiller_qty,
            }]
        };
        let mut total_paid = 0_i64;
        for line in lines {
            let claimed = cooperation.as_ref().is_some_and(|status| status.claims(line.id));
            let final_price = if claimed { 0 } else { line.price };
            total_paid += i64::from(final_price);
            let discount = line.price - final_price;
            let claimed_flag = i32::from(claimed);
            let cooperation_id = cooperation.as_ref().map(|status| status.cooperation_id);
            let member_id = cooperation.as_ref().map(|status| status.member_id);
            let period_type = cooperation.as_ref().map(|status| status.period_type.as_str());
            let period_key = cooperation.as_ref().map(|status| status.period_key.as_str());
            db::query!(
                tx,
                r#"INSERT INTO sales
                   (consumer_name, medic_name, medic_user_id, medic_jabatan, unit_code,
                    package_id, package_name, price, original_price, qty_bandage,
                    qty_ifaks, qty_painkiller, keterangan, tx_hash, identity_id, created_at,
                    cooperation_id,cooperation_member_id,cooperation_period_type,
                    cooperation_period_key,cooperation_discount_amount,cooperation_claimed_free,mdt_review,mdt_reported_name)
                   VALUES ({citizen_id}, {medic_name}, {user_id}, {position}, {unit},
                    {line.id}, {line.name}, {final_price}, {line.price}, {line.bandage},
                    {line.ifaks}, {line.painkiller}, {note},
                    md5(random()::text || clock_timestamp()::text) || md5(random()::text || clock_timestamp()::text),
                    {identity_id}, CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
                    {cooperation_id},{member_id},{period_type},{period_key},{discount},{claimed_flag},{mdt_review},{reported_name})"#
            )
            .statement()
            .await?;
        }
        let items = [(bandage_qty, "Bandage"), (ifaks_qty, "IFAKS"), (painkiller_qty, "Painkiller")]
            .into_iter()
            .filter(|(qty, _)| *qty > 0)
            .map(|(qty, name)| format!("{qty} {name}"))
            .collect::<Vec<_>>()
            .join(", ");
        let amount = super::pharmacy_audits::format_money(total_paid);
        let activity_description = format!("Transaksi: {citizen_id} - {items} (${amount})");
        let medic_id = user.id as i64;
        db::query!(
            tx,
            r#"INSERT INTO farmasi_activities (activity_type, medic_user_id, medic_name, description, unit_code)
               VALUES ('transaction', {medic_id}, {medic_name}, {activity_description}, {unit})"#
        )
        .statement()
        .await?;
        Ok(())
    })
    .await?;

    session.put("pharmacy_last_transaction_at", transaction_timestamp());
    Ok(pharmacy_redirect(&unit, requested_unit).with("status", "Transaksi farmasi berhasil disimpan."))
}

fn transaction_timestamp() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

enum MdtVerification {
    Found(MdtProfile),
    NotFound,
    Unavailable,
    AuthenticationRequired,
}

pub struct MdtProfile {
    pub name: Option<String>,
    pub gender: Option<String>,
    pub birth_date: Option<String>,
    pub phone_number: Option<String>,
    pub fingerprint: Option<String>,
    pub job: Option<String>,
}

#[derive(Clone, Copy)]
pub(crate) enum MdtLookupError {
    Unavailable,
    AuthenticationRequired,
}

const MISSING_CITIZEN: &str = "Citizen ID ini tidak ditemukan di mdt.imeroleplay.com. Periksa kembali setiap huruf dan angka sebelum melanjutkan.";

async fn verify_buyer(unit: &str, cid: &str, profile: Option<MdtProfile>) -> laravel::Result<MdtVerification> {
    if profile.as_ref().and_then(|p| p.name.as_ref()).is_none() && confirmed_missing(unit, cid).await? {
        return Ok(MdtVerification::NotFound);
    }
    match profile {
        Some(profile) => Ok(MdtVerification::Found(profile)),
        None => verify_mdt_citizen(cid).await,
    }
}

async fn confirmed_missing(unit: &str, cid: &str) -> laravel::Result<bool> {
    Ok(db::query!(
        "SELECT 1 FROM consumer_mdt_checks WHERE unit_code={unit} AND citizen_id={cid} AND result IN ('empty','verified')"
    ).select_one().await?.is_some())
}

async fn local_consumer_profile(citizen_id: &str) -> laravel::Result<Option<MdtProfile>> {
    let row = db::query!(
        r#"SELECT NULLIF(BTRIM(name), '') AS name,
                  NULLIF(BTRIM(gender), '') AS gender,
                  TO_CHAR(date_of_birth, 'YYYY-MM-DD') AS birth_date,
                  NULLIF(BTRIM(phone_number), '') AS phone_number,
                  NULLIF(BTRIM(fingerprint), '') AS fingerprint,
                  NULLIF(BTRIM(job), '') AS job
           FROM consumer_profiles
           WHERE regexp_replace(UPPER(COALESCE(citizen_id, '')), '[^A-Z0-9]', '', 'g') = {citizen_id}
           LIMIT 1"#
    )
    .select_one()
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let profile = MdtProfile {
        name: row.try_get("name")?,
        gender: row.try_get("gender")?,
        birth_date: row.try_get("birth_date")?,
        phone_number: row.try_get("phone_number")?,
        fingerprint: row.try_get("fingerprint")?,
        job: row.try_get("job")?,
    };
    let has_data = [
        profile.name.as_deref(),
        profile.gender.as_deref(),
        profile.birth_date.as_deref(),
        profile.phone_number.as_deref(),
        profile.fingerprint.as_deref(),
        profile.job.as_deref(),
    ]
    .into_iter()
    .flatten()
    .any(|value| !value.trim().is_empty());
    Ok(has_data.then_some(profile))
}

async fn verify_mdt_citizen(citizen_id: &str) -> laravel::Result<MdtVerification> {
    let verification = match timeout(Duration::from_secs(8), lookup_mdt_citizen(citizen_id)).await {
        Ok(Ok(Some(profile))) => {
            save_consumer_profile(citizen_id, &profile).await?;
            MdtVerification::Found(profile)
        }
        Ok(Ok(None)) => MdtVerification::NotFound,
        Ok(Err(MdtLookupError::AuthenticationRequired)) => {
            eprintln!("EMS_MDT_REAUTH_REQUIRED");
            MdtVerification::AuthenticationRequired
        }
        _ => MdtVerification::Unavailable,
    };
    Ok(verification)
}

pub async fn save_consumer_profile(citizen_id: &str, profile: &MdtProfile) -> laravel::Result<()> {
    let birth_date = profile.birth_date.as_deref().and_then(normalize_mdt_birth_date);
    db::query!(
        r#"INSERT INTO consumer_profiles
             (citizen_id,name,date_of_birth,phone_number,gender,fingerprint,job,last_synced_at,created_at,updated_at)
           VALUES ({citizen_id},{profile.name},CAST({birth_date} AS date),{profile.phone_number},
             {profile.gender},{profile.fingerprint},{profile.job},CURRENT_TIMESTAMP,CURRENT_TIMESTAMP,CURRENT_TIMESTAMP)
           ON CONFLICT (citizen_id) DO UPDATE SET
             name=COALESCE(NULLIF(BTRIM(EXCLUDED.name),''),consumer_profiles.name),
             date_of_birth=COALESCE(EXCLUDED.date_of_birth,consumer_profiles.date_of_birth),
             phone_number=COALESCE(NULLIF(BTRIM(EXCLUDED.phone_number),''),consumer_profiles.phone_number),
             gender=COALESCE(NULLIF(BTRIM(EXCLUDED.gender),''),consumer_profiles.gender),
             fingerprint=COALESCE(NULLIF(BTRIM(EXCLUDED.fingerprint),''),consumer_profiles.fingerprint),
             job=COALESCE(NULLIF(BTRIM(EXCLUDED.job),''),consumer_profiles.job),
             last_synced_at=CURRENT_TIMESTAMP,updated_at=CURRENT_TIMESTAMP"#
    )
    .statement()
    .await?;
    Ok(())
}

pub(crate) async fn lookup_mdt_citizen(citizen_id: &str) -> Result<Option<MdtProfile>, MdtLookupError> {
    let token = std::env::var("MDT_API_TOKEN").map_err(|_| MdtLookupError::Unavailable)?;
    if token.trim().is_empty() {
        return Err(MdtLookupError::Unavailable);
    }
    let url = format!("wss://api.imeroleplay.com/ws?token={token}");
    let (mut socket, _) = connect_async(url).await.map_err(classify_mdt_error)?;
    let request_id = mdt_request_id()?;
    let packet = format!("prof_search|{request_id}|2|\0{citizen_id}\u{feff}\0id");
    socket
        .send(Message::Text(packet.into()))
        .await
        .map_err(classify_mdt_error)?;

    let search_profile = loop {
        let message = socket
            .next()
            .await
            .ok_or(MdtLookupError::Unavailable)?
            .map_err(classify_mdt_error)?;
        if let Message::Close(Some(frame)) = &message {
            if frame.code == tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode::Policy
                || frame.reason.to_ascii_lowercase().contains("auth")
            {
                return Err(MdtLookupError::AuthenticationRequired);
            }
            return Err(MdtLookupError::Unavailable);
        }
        let Message::Text(text) = message else {
            continue;
        };
        if let Some(profile) = parse_mdt_search_response(&text, &request_id, citizen_id) {
            let profile = profile.map_err(|_| {
                if looks_like_mdt_auth_error(&text) {
                    MdtLookupError::AuthenticationRequired
                } else {
                    MdtLookupError::Unavailable
                }
            })?;
            let Some(profile) = profile else {
                let _ = socket.close(None).await;
                return Ok(None);
            };
            break profile;
        }
    };

    let details_request_id = mdt_request_id()?;
    let detail_packet = format!("prof_get|{details_request_id}|1|\0{citizen_id}");
    socket
        .send(Message::Text(detail_packet.into()))
        .await
        .map_err(classify_mdt_error)?;
    loop {
        let message = socket
            .next()
            .await
            .ok_or(MdtLookupError::Unavailable)?
            .map_err(classify_mdt_error)?;
        if let Message::Close(Some(frame)) = &message {
            if frame.code == tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode::Policy
                || frame.reason.to_ascii_lowercase().contains("auth")
            {
                return Err(MdtLookupError::AuthenticationRequired);
            }
            return Err(MdtLookupError::Unavailable);
        }
        let Message::Text(text) = message else {
            continue;
        };
        if let Some(details) = parse_mdt_profile_response(&text, &details_request_id) {
            let _ = socket.close(None).await;
            let details = details.map_err(|_| {
                if looks_like_mdt_auth_error(&text) {
                    MdtLookupError::AuthenticationRequired
                } else {
                    MdtLookupError::Unavailable
                }
            })?;
            return Ok(Some(merge_mdt_profiles(search_profile, details)));
        }
    }
}

fn mdt_request_id() -> Result<String, MdtLookupError> {
    Ok(std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| MdtLookupError::Unavailable)?
        .as_micros()
        .to_string())
}

fn merge_mdt_profiles(mut summary: MdtProfile, details: MdtProfile) -> MdtProfile {
    summary.name = details.name.or(summary.name);
    summary.gender = details.gender.or(summary.gender);
    summary.birth_date = details.birth_date.or(summary.birth_date);
    summary.phone_number = details.phone_number.or(summary.phone_number);
    summary.fingerprint = details.fingerprint.or(summary.fingerprint);
    summary.job = details.job.or(summary.job);
    summary
}

fn classify_mdt_error(error: tokio_tungstenite::tungstenite::Error) -> MdtLookupError {
    match error {
        tokio_tungstenite::tungstenite::Error::Http(response)
            if response.status().as_u16() == 401 || response.status().as_u16() == 403 =>
        {
            MdtLookupError::AuthenticationRequired
        }
        _ => MdtLookupError::Unavailable,
    }
}

fn looks_like_mdt_auth_error(packet: &str) -> bool {
    let normalized = packet.to_ascii_lowercase();
    normalized.contains("unauthorized")
        || normalized.contains("invalid token")
        || normalized.contains("authentication required")
}

fn parse_mdt_search_response(
    packet: &str,
    request_id: &str,
    citizen_id: &str,
) -> Option<Result<Option<MdtProfile>, ()>> {
    let mut header = packet.splitn(4, '|');
    let _command = header.next()?;
    let response_id = header.next()?;
    let _arg_count = header.next()?;
    let encoded = header.next().unwrap_or_default();
    if response_id != request_id {
        return None;
    }
    let mut values = Vec::new();
    for part in encoded.split('\u{feff}') {
        let (kind, value) = part.split_at_checked(1)?;
        let decoded = match kind {
            "\0" => Value::String(value.to_owned()),
            "\x01" => serde_json::from_str(value).unwrap_or(Value::Null),
            "\x02" => Value::Bool(value == "true"),
            "\x03" => serde_json::from_str(value).ok()?,
            _ => return Some(Err(())),
        };
        values.push(decoded);
    }
    let profiles = values.first()?.as_array()?;
    let needle = citizen_id.trim().to_ascii_uppercase();
    let profile = profiles.iter().find(|profile| {
        find_profile_string(profile, &["citizenid", "citizen_id"])
            .is_some_and(|candidate| candidate.trim().eq_ignore_ascii_case(&needle))
    });
    let Some(profile) = profile else {
        return Some(Ok(None));
    };
    let name = find_profile_string(profile, &["name", "fullname", "full_name"])
        .or_else(|| {
            let first = find_profile_string(profile, &["firstname", "first_name"])?;
            let last = find_profile_string(profile, &["lastname", "last_name"])?;
            Some(format!("{} {}", first.trim(), last.trim()).trim().to_owned())
        })
        .filter(|name| !name.is_empty());
    let gender = find_profile_string(profile, &["gender", "sex"])
        .map(|gender| gender.trim().to_owned())
        .filter(|gender| !gender.is_empty());
    let birth_date = find_profile_string(
        profile,
        &["dateofbirth", "date_of_birth", "birthdate", "birth_date", "dob"],
    )
    .map(|date| date.trim().to_owned())
    .filter(|date| !date.is_empty());
    let phone_number = find_profile_string(profile, &["phone", "phonenumber", "phone_number", "mobile"]);
    let fingerprint = find_profile_string(profile, &["fingerprint", "fingerprintid", "fingerprint_id"]);
    let job = find_profile_string(profile, &["job", "jobname", "occupation", "employment"]);
    Some(Ok(Some(MdtProfile {
        name,
        gender,
        birth_date,
        phone_number,
        fingerprint,
        job,
    })))
}

fn parse_mdt_profile_response(packet: &str, request_id: &str) -> Option<Result<MdtProfile, ()>> {
    let mut header = packet.splitn(4, '|');
    let _command = header.next()?;
    let response_id = header.next()?;
    let _arg_count = header.next()?;
    let encoded = header.next().unwrap_or_default();
    if response_id != request_id {
        return None;
    }
    let mut values = Vec::new();
    for part in encoded.split('\u{feff}') {
        let (kind, value) = part.split_at_checked(1)?;
        let decoded = match kind {
            "\0" => Value::String(value.to_owned()),
            "\x01" => serde_json::from_str(value).unwrap_or(Value::Null),
            "\x02" => Value::Bool(value == "true"),
            "\x03" => serde_json::from_str(value).ok()?,
            _ => return Some(Err(())),
        };
        values.push(decoded);
    }
    let profile = values.first()?;
    let profile = profile
        .as_array()
        .and_then(|profiles| profiles.first())
        .unwrap_or(profile);
    Some(Ok(MdtProfile {
        name: find_profile_string(profile, &["name", "fullname", "full_name"]),
        gender: find_profile_string(profile, &["gender", "sex"]),
        birth_date: find_profile_string(
            profile,
            &["dob", "dateofbirth", "date_of_birth", "birthdate", "birth_date"],
        ),
        phone_number: find_profile_string(profile, &["phone", "phonenumber", "phone_number", "mobile"]),
        fingerprint: find_profile_string(profile, &["fingerprint", "fingerprintid", "fingerprint_id"]),
        job: find_profile_string(profile, &["job", "jobname", "occupation", "employment"]),
    }))
}

fn find_profile_string(value: &Value, keys: &[&str]) -> Option<String> {
    match value {
        Value::Object(object) => {
            for (key, value) in object {
                let normalized_key: String = key
                    .chars()
                    .filter(|character| character.is_ascii_alphanumeric())
                    .flat_map(char::to_lowercase)
                    .collect();
                let matches = keys.iter().any(|candidate| {
                    let normalized_candidate: String = candidate
                        .chars()
                        .filter(|character| character.is_ascii_alphanumeric())
                        .flat_map(char::to_lowercase)
                        .collect();
                    normalized_key == normalized_candidate
                });
                if matches {
                    if let Some(text) = value.as_str().filter(|text| !text.trim().is_empty()) {
                        return Some(text.to_owned());
                    }
                }
            }
            object.values().find_map(|value| find_profile_string(value, keys))
        }
        Value::Array(values) => values.iter().find_map(|value| find_profile_string(value, keys)),
        _ => None,
    }
}

#[cfg(test)]
mod mdt_profile_tests {
    use super::{parse_mdt_profile_response, parse_mdt_search_response};

    #[test]
    fn mdt_search_requires_exact_citizen_id_match() {
        let packet = "|req-1|1|\x03[{\"citizenid\":\"RH39IQLC\"}]";
        assert!(matches!(
            parse_mdt_search_response(packet, "req-1", "rh39iqlc"),
            Some(Ok(Some(_)))
        ));
        assert!(matches!(
            parse_mdt_search_response(packet, "req-1", "RH39IQL"),
            Some(Ok(None))
        ));
        assert!(matches!(
            parse_mdt_search_response("|req-1|1|\x03[]", "req-1", "RH39IQLC"),
            Some(Ok(None))
        ));
        assert!(parse_mdt_search_response(packet, "another-request", "RH39IQLC").is_none());
    }

    #[test]
    fn mdt_profile_details_read_dob_and_gender_from_prof_get_response() {
        let packet =
            "|req-2|1|\x03{\"firstname\":\"Aang\",\"lastname\":\"Mahesa\",\"dob\":\"2004-10-21\",\"gender\":\"Male\"}";
        let profile = parse_mdt_profile_response(packet, "req-2").unwrap().unwrap();
        assert_eq!(profile.gender.as_deref(), Some("Male"));
        assert_eq!(profile.birth_date.as_deref(), Some("2004-10-21"));
    }
}

#[cfg(test)]
mod pharmacy_export_tests {
    use super::{PharmacyExportRow, pharmacy_export_workbook};
    use calamine::{DataType, Reader, open_workbook_auto_from_rs};
    use std::io::Cursor;

    #[test]
    fn workbook_preserves_source_columns_and_numeric_price() {
        let rows = [PharmacyExportRow {
            time: "18-12-2026 17:00".into(),
            consumer: "RH39IQLC".into(),
            medic: "QA Medic".into(),
            position: "Paramedic".into(),
            package: "PAKET A".into(),
            price: 2000,
        }];
        let bytes = pharmacy_export_workbook(&rows).unwrap();
        let mut workbook = open_workbook_auto_from_rs(Cursor::new(bytes)).unwrap();
        let sheet = workbook.worksheet_range("Rekap Farmasi").unwrap();
        assert_eq!(
            sheet.get_value((0, 1)).unwrap().as_string().as_deref(),
            Some("Citizen ID Konsumen / Data Lama")
        );
        assert_eq!(
            sheet.get_value((1, 1)).unwrap().as_string().as_deref(),
            Some("RH39IQLC")
        );
        assert_eq!(sheet.get_value((1, 5)).unwrap().as_f64(), Some(2000.0));
    }
}

async fn jakarta_now_text() -> Option<String> {
    let row =
        db::query!(r#"SELECT TO_CHAR(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta', 'DD Mon YYYY HH24:MI:SS') AS now"#)
            .select_one()
            .await
            .ok()??;
    row.try_get("now").ok()
}

fn is_farmasi_manager(user: &UserRh) -> bool {
    matches!(
        user.role.as_str(),
        "Staff Manager"
            | "Manager"
            | "Assisten Manager"
            | "Lead Manager"
            | "Head Manager"
            | "Vice Director"
            | "Director"
    )
}

fn pharmacy_redirect(unit: &str, selected: bool) -> Redirect {
    if selected {
        Redirect::to(&format!("/dashboard/pharmacy-summary?unit={unit}"))
    } else {
        Redirect::to("/dashboard/pharmacy-summary")
    }
}

fn pharmacy_unit(user: &UserRh, requested: Option<&str>) -> String {
    let own = crate::http::unit_scope::normalize_unit(user.unit_code.as_deref().unwrap_or_default());
    if user.can_view_all_units == Some(1) {
        requested
            .filter(|unit| matches!(*unit, "roxwood" | "alta"))
            .unwrap_or(own)
            .to_owned()
    } else {
        own.to_owned()
    }
}

pub(crate) fn can_manage_unit(user: &UserRh, unit: &str) -> bool {
    is_farmasi_manager(user)
        && (crate::http::unit_scope::normalize_unit(user.unit_code.as_deref().unwrap_or_default()) == unit
            || (user.can_view_all_units == Some(1) && matches!(user.role.as_str(), "Vice Director" | "Director")))
}

fn require_own_pharmacy_unit(user: &UserRh, unit: &str) -> laravel::Result<()> {
    if crate::http::unit_scope::normalize_unit(user.unit_code.as_deref().unwrap_or_default()) != unit {
        laravel::abort!(403);
    }
    Ok(())
}

pub(crate) async fn lock_citizen_day(
    tx: &mut laravel::db::AnyTransaction<'_>,
    unit: &str,
    citizen_id: &str,
) -> laravel::Result<()> {
    let lock_key = format!("{unit}-pharmacy:{citizen_id}");
    db::query!(tx, r#"SELECT pg_advisory_xact_lock(hashtextextended({lock_key}, 0))"#)
        .statement()
        .await?;
    Ok(())
}

async fn notify_farmasi_managers(
    tx: &mut laravel::db::AnyTransaction<'_>,
    unit: &str,
    title: &str,
    message: &str,
    notification_type: &str,
) -> laravel::Result<()> {
    db::query!(
        tx,
        r#"INSERT INTO user_inbox (user_id, title, message, type, is_read, created_at)
           SELECT id, {title}, LEFT({message}, 255), {notification_type}, 0,
                  CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
           FROM user_rh
           WHERE is_active = 1
             AND role IN ('Staff Manager', 'Manager', 'Assisten Manager', 'Lead Manager', 'Head Manager', 'Vice Director', 'Director')
             AND (LOWER(unit_code) = LOWER({unit}) OR role IN ('Vice Director', 'Director'))"#
    )
    .statement()
    .await?;
    Ok(())
}

async fn pharmacy_sale_group(transaction_id: i32, unit: &str) -> laravel::Result<Vec<i32>> {
    let rows = db::query!(
        r#"SELECT member.id FROM sales AS anchor
           JOIN sales AS member ON member.created_at=anchor.created_at
             AND member.consumer_name=anchor.consumer_name AND member.medic_name=anchor.medic_name
             AND member.medic_jabatan=anchor.medic_jabatan
             AND member.medic_user_id IS NOT DISTINCT FROM anchor.medic_user_id
             AND member.cooperation_member_id IS NOT DISTINCT FROM anchor.cooperation_member_id
             AND member.cooperation_claimed_free=anchor.cooperation_claimed_free
             AND LOWER(COALESCE(member.unit_code,'roxwood'))=LOWER(COALESCE(anchor.unit_code,'roxwood'))
           JOIN pharmacy_summary_sales AS visible ON visible.id=member.id AND visible.locally_editable
           WHERE anchor.id={transaction_id} AND LOWER(COALESCE(anchor.unit_code,'roxwood'))=LOWER({unit})
           ORDER BY member.id"#
    )
    .select()
    .await?;
    rows.into_iter().map(|row| row.try_get::<i32>("id")).collect()
}

pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Params(transaction_id): Params<i32>,
    Query(query): Query<crate::http::unit_scope::WriteUnitQuery>,
    Valid(form): Valid<UpdatePharmacyTransaction>,
) -> laravel::Result<Redirect> {
    require_pharmacy_access(&user).await?;
    let unit = crate::http::unit_scope::write_unit(&user, query.unit.as_deref()).await?;
    let user_id = user.id as i32;
    let sale = db::query!(
        r#"SELECT medic_user_id, consumer_name, package_name, created_at::date::text AS sale_date
           FROM sales WHERE id = {transaction_id}
             AND LOWER(COALESCE(unit_code, 'roxwood')) = LOWER({unit})"#
    )
    .select_one()
    .await?
    .or_abort(404)?;
    let group_ids = pharmacy_sale_group(transaction_id, &unit).await?;
    if !group_ids.contains(&transaction_id) {
        laravel::abort!(404);
    }
    let sale_date: String = sale.try_get("sale_date")?;
    let owner_id: Option<i32> = sale.try_get("medic_user_id")?;
    if !can_manage_unit(&user, &unit) && owner_id != Some(user_id) {
        laravel::abort!(403);
    }

    let citizen_id = form.consumer_name.trim().to_ascii_uppercase();
    validate_citizen_id(&citizen_id)?;
    if confirmed_missing(&unit, &citizen_id).await?
        && local_consumer_profile(&citizen_id).await?.and_then(|p| p.name).is_none()
    {
        invalid!(consumer_name => MISSING_CITIZEN);
    }
    let (package_id, package_name, price, bandage_qty, ifaks_qty, painkiller_qty) = selected_package(
        &unit,
        &form.package_mode,
        form.package_main,
        form.package_bandage,
        form.package_ifaks,
        form.package_painkiller,
    )
    .await?;
    if !form.confirm_over_limit {
        if let Some(message) = quantity_limit_message(bandage_qty, ifaks_qty, painkiller_qty) {
            invalid!(package_mode => message);
        }
    }
    let reason = form.reason.trim().to_owned();
    let old_consumer: String = sale.try_get("consumer_name")?;
    let old_package: String = sale.try_get("package_name")?;
    let medic_name = user.full_name.clone();
    let medic_id = user.id as i64;
    db::transaction(async |tx| {
        lock_citizen_day(tx, &unit, &citizen_id).await?;
        let cooperation = super::pharmacy_cooperation::status(tx, &unit, &citizen_id, true, transaction_id).await?;
        let duplicate = db::query!(
            tx,
            r#"SELECT id FROM pharmacy_eligibility_sales WHERE id NOT IN ({...group_ids})
               AND regexp_replace(UPPER(COALESCE(consumer_name, '')), '[^A-Z0-9]', '', 'g') = {citizen_id}
               AND LOWER(COALESCE(unit_code, 'roxwood')) = LOWER({unit})
               AND COALESCE(cooperation_claimed_free,0)=0
               AND created_at >= {sale_date}::date
               AND created_at < {sale_date}::date + INTERVAL '1 day'
               LIMIT 1"#
        )
        .select_one()
        .await?;
        if duplicate.is_some() && cooperation.is_none() {
            invalid!(consumer_name => "Citizen ID ini sudah memiliki transaksi pada tanggal transaksi tersebut.");
        }
        let identity = db::query!(
            tx,
            r#"SELECT id::integer AS id FROM identity_master WHERE regexp_replace(UPPER(COALESCE(citizen_id, '')), '[^A-Z0-9]', '', 'g') = {citizen_id} LIMIT 1"#
        )
        .select_one()
        .await?;
        let identity_id: Option<i32> = match identity {
            Some(row) => Some(row.try_get("id")?),
            None => None,
        };
        let note = form.keterangan.as_deref().map(str::trim).filter(|value| !value.is_empty());
        let lines = if form.package_mode == "custom" && cooperation.is_some() {
            cooperation_package_lines(tx, [form.package_bandage, form.package_ifaks, form.package_painkiller]).await?
        } else {
            vec![SaleLine { id: package_id, name: package_name.clone(), price, bandage: bandage_qty, ifaks: ifaks_qty, painkiller: painkiller_qty }]
        };
        db::query!(
            tx,
            "DELETE FROM sales WHERE id IN ({...group_ids}) AND id <> {transaction_id}"
        ).statement().await?;
        for (index, line) in lines.into_iter().enumerate() {
            let claimed = cooperation.as_ref().is_some_and(|status| status.claims(line.id));
            let final_price = if claimed { 0 } else { line.price };
            let discount = line.price - final_price;
            let claimed_flag = i32::from(claimed);
            let cooperation_id = cooperation.as_ref().map(|status| status.cooperation_id);
            let member_id = cooperation.as_ref().map(|status| status.member_id);
            let period_type = cooperation.as_ref().map(|status| status.period_type.as_str());
            let period_key = cooperation.as_ref().map(|status| status.period_key.as_str());
            if index == 0 {
                db::query!(
                    tx,
                    r#"UPDATE sales SET consumer_name={citizen_id},identity_id={identity_id},
                       package_id={line.id},package_name={line.name},price={final_price},
                       original_price={line.price},cooperation_discount_amount={discount},
                       cooperation_id={cooperation_id},cooperation_member_id={member_id},
                       cooperation_period_type={period_type},cooperation_period_key={period_key},
                       cooperation_claimed_free={claimed_flag},qty_bandage={line.bandage},
                       qty_ifaks={line.ifaks},qty_painkiller={line.painkiller},keterangan={note}
                       WHERE id={transaction_id}"#
                ).statement().await?;
            } else {
                db::query!(
                    tx,
                    r#"INSERT INTO sales (consumer_name,identity_id,medic_name,medic_user_id,medic_jabatan,
                       unit_code,package_id,package_name,price,original_price,cooperation_discount_amount,
                       cooperation_id,cooperation_member_id,cooperation_period_type,cooperation_period_key,
                       cooperation_claimed_free,qty_bandage,qty_ifaks,qty_painkiller,keterangan,created_at,tx_hash)
                       SELECT {citizen_id},{identity_id},medic_name,medic_user_id,medic_jabatan,unit_code,
                       {line.id},{line.name},{final_price},{line.price},{discount},{cooperation_id},{member_id},
                       {period_type},{period_key},{claimed_flag},{line.bandage},{line.ifaks},{line.painkiller},
                       {note},created_at,md5(random()::text || clock_timestamp()::text) ||
                       md5(random()::text || clock_timestamp()::text) FROM sales WHERE id={transaction_id}"#
                ).statement().await?;
            }
        }
        let description = format!(
            "Memperbarui transaksi #{transaction_id} ({old_consumer}, {old_package} → {citizen_id}, {package_name}). Alasan: {reason}"
        );
        db::query!(
            tx,
            r#"INSERT INTO farmasi_activities (activity_type, medic_user_id, medic_name, description, unit_code)
               VALUES ('update', {medic_id}, {medic_name}, {description}, {unit})"#
        )
        .statement()
        .await?;
        let title = format!("Transaksi farmasi #{transaction_id} diperbarui");
        let message = format!("Transaksi #{transaction_id} dikoreksi. Alasan: {reason}");
        notify_farmasi_managers(tx, &unit, &title, &message, "pharmacy_transaction_updated").await?;
        Ok(())
    })
    .await?;

    Ok(pharmacy_redirect(&unit, query.unit.is_some()).with(
        "status",
        "Transaksi farmasi diperbarui; manager sudah diberi notifikasi.",
    ))
}

pub async fn destroy(
    Authenticated(user): Authenticated<UserRh>,
    Params(transaction_id): Params<i32>,
    Query(query): Query<crate::http::unit_scope::WriteUnitQuery>,
    Valid(form): Valid<DeletePharmacyTransaction>,
) -> laravel::Result<Redirect> {
    require_pharmacy_access(&user).await?;
    let unit = crate::http::unit_scope::write_unit(&user, query.unit.as_deref()).await?;
    let user_id = user.id as i32;
    let sale = db::query!(
        r#"SELECT medic_user_id, consumer_name, package_name, price
           FROM sales WHERE id = {transaction_id}
             AND LOWER(COALESCE(unit_code, 'roxwood')) = LOWER({unit})"#
    )
    .select_one()
    .await?
    .or_abort(404)?;
    let group_ids = pharmacy_sale_group(transaction_id, &unit).await?;
    if !group_ids.contains(&transaction_id) {
        laravel::abort!(404);
    }
    if group_ids.len() > 1 {
        delete_pharmacy_transactions(&user, &unit, group_ids, form.reason).await?;
        return Ok(pharmacy_redirect(&unit, query.unit.is_some())
            .with("status", "Transaksi farmasi dihapus; manager sudah diberi notifikasi."));
    }
    let owner_id: Option<i32> = sale.try_get("medic_user_id")?;
    if !can_manage_unit(&user, &unit) && owner_id != Some(user_id) {
        laravel::abort!(403);
    }
    let consumer_name: String = sale.try_get("consumer_name")?;
    let package_name: String = sale.try_get("package_name")?;
    let price: i32 = sale.try_get("price")?;
    let reason = form.reason.trim().to_owned();
    let medic_name = user.full_name.clone();
    let medic_id = user.id as i64;
    db::transaction(async |tx| {
        let description = format!(
            "Menghapus transaksi #{transaction_id} ({consumer_name}, {package_name}, ${price}). Alasan: {reason}"
        );
        db::query!(
            tx,
            r#"INSERT INTO farmasi_activities (activity_type, medic_user_id, medic_name, description, unit_code)
               VALUES ('delete', {medic_id}, {medic_name}, {description}, {unit})"#
        )
        .statement()
        .await?;
        let title = format!("Transaksi farmasi #{transaction_id} dihapus");
        let message = format!("Transaksi #{transaction_id} dihapus. Alasan: {reason}");
        notify_farmasi_managers(tx, &unit, &title, &message, "pharmacy_transaction_deleted").await?;
        db::query!(tx, r#"DELETE FROM sales WHERE id = {transaction_id}"#)
            .statement()
            .await?;
        Ok(())
    })
    .await?;

    Ok(pharmacy_redirect(&unit, query.unit.is_some())
        .with("status", "Transaksi farmasi dihapus; manager sudah diberi notifikasi."))
}

pub async fn bulk_destroy(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<crate::http::unit_scope::WriteUnitQuery>,
    Valid(form): Valid<BulkDeletePharmacyTransactions>,
) -> laravel::Result<Redirect> {
    let unit = crate::http::unit_scope::write_unit(&user, query.unit.as_deref()).await?;
    delete_pharmacy_transactions(&user, &unit, form.ids, form.reason).await?;
    Ok(pharmacy_redirect(&unit, query.unit.is_some())
        .with("status", "Transaksi terpilih dihapus; manager sudah diberi notifikasi."))
}

pub async fn legacy_action(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Valid(form): Valid<LegacyPharmacyAction>,
) -> laravel::Result<laravel::http::Response> {
    require_pharmacy_access(&user).await?;
    let unit = pharmacy_unit(&user, None);
    match form.action.as_str() {
        "merge_consumer_names" => Ok((
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({
                "success": false,
                "message": "Fitur merge nama dinonaktifkan karena farmasi sekarang memakai Citizen ID Konsumen."
            })),
        )
            .into_response()),
        "delete_selected" => {
            delete_pharmacy_transactions(&user, &unit, form.sale_ids, form.reason.unwrap_or_default()).await?;
            Ok(pharmacy_redirect(&unit, false)
                .with("status", "Transaksi terpilih dihapus; manager sudah diberi notifikasi.")
                .into_response())
        }
        "add_sale" => {
            let expected = session.get::<String>("pharmacy_legacy_tx_token");
            if expected.as_deref().filter(|token| !token.is_empty()) != form.tx_token.as_deref() || expected.is_none() {
                invalid!(tx_token => "Permintaan tidak valid atau sudah diproses.");
            }
            session.forget("pharmacy_legacy_tx_token");
            let consumer_name = form.consumer_name.unwrap_or_default();
            if !(6..=20).contains(&consumer_name.trim().len()) {
                invalid!(consumer_name => "Citizen ID harus 6 sampai 20 karakter.");
            }
            if form.keterangan.as_ref().is_some_and(|note| note.chars().count() > 500) {
                invalid!(keterangan => "Keterangan maksimal 500 karakter.");
            }
            let main = form.package_main.as_deref().unwrap_or_default();
            let custom = main == "custom";
            let package_main = if custom || main.is_empty() {
                None
            } else {
                let Ok(id) = main.parse::<i32>() else {
                    invalid!(package_main => "Paket tidak valid.");
                };
                Some(id)
            };
            let input = StorePharmacyTransaction {
                consumer_name,
                package_mode: if custom { "custom" } else { "bundle" }.to_owned(),
                package_main,
                package_bandage: form.package_bandage,
                package_ifaks: form.package_ifaks,
                package_painkiller: form.package_painkiller,
                keterangan: form.keterangan,
                confirm_mdt_review: false,
                mdt_reported_name: None,
                mdt_reported_id: None,
                confirm_over_limit: form.force_overlimit.as_deref() == Some("1"),
            };
            Ok(store_pharmacy_transaction(user, session, unit, false, input)
                .await?
                .into_response())
        }
        _ => {
            laravel::abort!(422);
        }
    }
}

async fn delete_pharmacy_transactions(
    user: &UserRh,
    unit: &str,
    mut ids: Vec<i32>,
    reason: String,
) -> laravel::Result<()> {
    require_pharmacy_access(user).await?;
    let user_id = user.id as i32;
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() || ids.len() > 500 {
        invalid!(ids => "Pilih 1 sampai 500 transaksi untuk dihapus.");
    }
    let expanded = db::query!(
        r#"SELECT DISTINCT member.id FROM sales AS anchor
           JOIN sales AS member ON member.created_at=anchor.created_at
             AND member.consumer_name=anchor.consumer_name AND member.medic_name=anchor.medic_name
             AND member.medic_jabatan=anchor.medic_jabatan
             AND member.medic_user_id IS NOT DISTINCT FROM anchor.medic_user_id
             AND member.cooperation_member_id IS NOT DISTINCT FROM anchor.cooperation_member_id
             AND member.cooperation_claimed_free=anchor.cooperation_claimed_free
             AND LOWER(COALESCE(member.unit_code,'roxwood'))=LOWER(COALESCE(anchor.unit_code,'roxwood'))
           JOIN pharmacy_summary_sales AS visible ON visible.id=member.id AND visible.locally_editable
           WHERE anchor.id IN ({...ids}) AND LOWER(COALESCE(anchor.unit_code,'roxwood'))=LOWER({unit})"#
    )
    .select()
    .await?;
    let mut expanded_ids = expanded
        .into_iter()
        .map(|row| row.try_get::<i32>("id"))
        .collect::<laravel::Result<Vec<_>>>()?;
    if ids.iter().any(|id| !expanded_ids.contains(id)) {
        invalid!(ids => "Sebagian transaksi tidak ditemukan atau bukan transaksi unit ini.");
    }
    expanded_ids.sort_unstable();
    expanded_ids.dedup();
    if expanded_ids.len() > 500 {
        invalid!(ids => "Maksimal 500 baris transaksi dapat dihapus sekaligus.");
    }
    ids = expanded_ids;
    let rows = db::query!(
        r#"SELECT id, medic_user_id, consumer_name, package_name, price
           FROM sales WHERE id IN ({...ids}) AND LOWER(COALESCE(unit_code, 'roxwood')) = LOWER({unit})
           ORDER BY id"#
    )
    .select()
    .await?;
    if rows.len() != ids.len() {
        invalid!(ids => "Sebagian transaksi tidak ditemukan atau bukan transaksi unit ini.");
    }
    if !can_manage_unit(user, unit)
        && rows
            .iter()
            .any(|row| row.try_get::<Option<i32>>("medic_user_id").ok().flatten() != Some(user_id))
    {
        laravel::abort!(403);
    }
    let reason = reason.trim().to_owned();
    if reason.chars().count() < 5 || reason.chars().count() > 160 {
        invalid!(reason => "Berikan alasan 5 sampai 160 karakter.");
    }
    let medic_name = user.full_name.clone();
    let medic_id = user.id as i64;
    db::transaction(async |tx| {
        for row in &rows {
            let id: i32 = row.try_get("id")?;
            let consumer: String = row.try_get("consumer_name")?;
            let package: String = row.try_get("package_name")?;
            let price: i32 = row.try_get("price")?;
            let description = format!("Menghapus transaksi #{id} ({consumer}, {package}, ${price}). Alasan: {reason}");
            db::query!(
                tx,
                r#"INSERT INTO farmasi_activities (activity_type, medic_user_id, medic_name, description, unit_code)
                             VALUES ('delete', {medic_id}, {medic_name}, {description}, {unit})"#
            )
            .statement()
            .await?;
        }
        let message = format!(
            "{} transaksi farmasi dihapus oleh {}. Alasan: {}",
            ids.len(),
            medic_name,
            reason
        );
        notify_farmasi_managers(
            tx,
            unit,
            "Transaksi Farmasi Dihapus Massal",
            &message,
            "pharmacy_transaction_bulk_deleted",
        )
        .await?;
        db::query!(
            tx,
            r#"DELETE FROM sales WHERE id IN ({...ids}) AND LOWER(COALESCE(unit_code, 'roxwood')) = LOWER({unit})"#
        )
        .statement()
        .await?;
        Ok(())
    })
    .await?;
    Ok(())
}

pub async fn mark_notification_read(
    Authenticated(user): Authenticated<UserRh>,
    Params(notification_id): Params<i32>,
) -> laravel::Result<Redirect> {
    let user_id = user.id as i32;
    db::query!(r#"UPDATE user_inbox SET is_read = 1 WHERE id = {notification_id} AND user_id = {user_id}"#)
        .statement()
        .await?;
    Ok(Redirect::to("/dashboard/pharmacy-summary"))
}

pub async fn delete_notification(
    Authenticated(user): Authenticated<UserRh>,
    Params(notification_id): Params<i32>,
) -> laravel::Result<Redirect> {
    let user_id = user.id as i32;
    db::query!(r#"DELETE FROM user_inbox WHERE id = {notification_id} AND user_id = {user_id}"#)
        .statement()
        .await?;
    Ok(Redirect::to("/dashboard/pharmacy-summary"))
}

pub async fn mark_all_notifications_read(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Redirect> {
    let user_id = user.id as i32;
    db::query!(r#"UPDATE user_inbox SET is_read = 1 WHERE user_id = {user_id} AND is_read = 0"#)
        .statement()
        .await?;
    Ok(Redirect::to("/dashboard/pharmacy-summary"))
}

pub async fn delete_all_notifications(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Redirect> {
    let user_id = user.id as i32;
    db::query!(r#"DELETE FROM user_inbox WHERE user_id = {user_id}"#)
        .statement()
        .await?;
    Ok(Redirect::to("/dashboard/pharmacy-summary"))
}

fn quantity_limit_message(bandage: i32, ifaks: i32, painkiller: i32) -> Option<String> {
    let exceeded = [
        ("Bandage", bandage, 30),
        ("IFAKS", ifaks, 10),
        ("Painkiller", painkiller, 10),
    ]
    .into_iter()
    .filter(|(_, quantity, limit)| quantity > limit)
    .map(|(name, quantity, limit)| format!("{name} {quantity}/{limit}"))
    .collect::<Vec<_>>();
    (!exceeded.is_empty()).then(|| {
        format!(
            "Batas harian terlampaui ({}). Konfirmasi sebelum menyimpan.",
            exceeded.join(", ")
        )
    })
}

struct SaleLine {
    id: i32,
    name: String,
    price: i32,
    bandage: i32,
    ifaks: i32,
    painkiller: i32,
}

async fn cooperation_package_lines(
    tx: &mut laravel::db::AnyTransaction<'_>,
    selections: [Option<i32>; 3],
) -> laravel::Result<Vec<SaleLine>> {
    let mut lines = Vec::new();
    for id in selections.into_iter().flatten() {
        let row = db::query!(
            tx,
            "SELECT id,name,price,bandage_qty,ifaks_qty,painkiller_qty FROM packages WHERE id={id}"
        )
        .select_one()
        .await?
        .or_abort(404)?;
        lines.push(SaleLine {
            id: row.try_get("id")?,
            name: row.try_get("name")?,
            price: row.try_get("price")?,
            bandage: row.try_get("bandage_qty")?,
            ifaks: row.try_get("ifaks_qty")?,
            painkiller: row.try_get("painkiller_qty")?,
        });
    }
    Ok(lines)
}

pub(crate) async fn selected_package(
    unit: &str,
    package_mode: &str,
    package_main: Option<i32>,
    package_bandage: Option<i32>,
    package_ifaks: Option<i32>,
    package_painkiller: Option<i32>,
) -> laravel::Result<(i32, String, i32, i32, i32, i32)> {
    if package_mode == "bundle" {
        let Some(package_id) = package_main else {
            invalid!(package_main => "Pilih Paket A atau Paket B.");
        };
        let row = db::query!(
            r#"SELECT id, name, price, bandage_qty, ifaks_qty, painkiller_qty
               FROM packages WHERE id = {package_id} AND LOWER(COALESCE(unit_code, 'roxwood')) = LOWER({unit})
                 AND UPPER(BTRIM(name)) ~ '^PAKET[[:space:]]+[A-Z]+([[:space:]]|$)' LIMIT 1"#
        )
        .select_one()
        .await?;
        let Some(row) = row else {
            invalid!(package_main => "Paket yang dipilih tidak tersedia.");
        };
        return Ok((
            row.try_get("id")?,
            row.try_get("name")?,
            row.try_get("price")?,
            row.try_get("bandage_qty")?,
            row.try_get("ifaks_qty")?,
            row.try_get("painkiller_qty")?,
        ));
    }

    if package_mode != "custom" {
        invalid!(package_mode => "Pilihan paket tidak valid.");
    }
    let selections = [
        (package_bandage, "bandage"),
        (package_ifaks, "ifaks"),
        (package_painkiller, "painkiller"),
    ];
    let mut selected_ids = Vec::new();
    let mut price = 0_i32;
    let mut bandage_qty = 0_i32;
    let mut ifaks_qty = 0_i32;
    let mut painkiller_qty = 0_i32;
    for (selected_id, category) in selections {
        let Some(selected_id) = selected_id else { continue };
        let row = db::query!(
            r#"SELECT id, price, bandage_qty, ifaks_qty, painkiller_qty,
                      CASE WHEN UPPER(BTRIM(name)) ~ '^PAKET[[:space:]]+[A-Z]+([[:space:]]|$)' THEN 'bundle'
                           WHEN bandage_qty > 0 AND ifaks_qty = 0 AND painkiller_qty = 0 THEN 'bandage'
                           WHEN ifaks_qty > 0 AND bandage_qty = 0 AND painkiller_qty = 0 THEN 'ifaks'
                           WHEN painkiller_qty > 0 AND bandage_qty = 0 AND ifaks_qty = 0 THEN 'painkiller'
                           ELSE 'other' END AS category
               FROM packages WHERE id = {selected_id} AND LOWER(COALESCE(unit_code, 'roxwood')) = LOWER({unit}) LIMIT 1"#
        )
        .select_one()
        .await?;
        let Some(row) = row else {
            invalid!(package_mode => "Salah satu paket custom tidak tersedia.");
        };
        let actual_category: String = row.try_get("category")?;
        if actual_category != category {
            invalid!(package_mode => "Jenis paket custom tidak sesuai.");
        }
        selected_ids.push(row.try_get::<i32>("id")?);
        price += row.try_get::<i32>("price")?;
        bandage_qty += row.try_get::<i32>("bandage_qty")?;
        ifaks_qty += row.try_get::<i32>("ifaks_qty")?;
        painkiller_qty += row.try_get::<i32>("painkiller_qty")?;
    }
    let Some(package_id) = selected_ids.first().copied() else {
        invalid!(package_mode => "Pilih minimal satu item untuk Paket Custom.");
    };
    Ok((
        package_id,
        "Paket Custom".to_owned(),
        price,
        bandage_qty,
        ifaks_qty,
        painkiller_qty,
    ))
}

fn validate_citizen_id(citizen_id: &str) -> laravel::Result<()> {
    if !citizen_id.bytes().all(|byte| byte.is_ascii_alphanumeric())
        || citizen_id.len() < 6
        || citizen_id.len() > 20
        || citizen_id.bytes().all(|byte| byte.is_ascii_digit())
    {
        invalid!(consumer_name => "Citizen ID harus 6–20 karakter huruf/angka dan tidak boleh hanya angka.");
    }
    Ok(())
}

pub(crate) fn normalize_mdt_birth_date(value: &str) -> Option<String> {
    let value = value.trim();
    let value = value.get(..10).unwrap_or(value);
    let separator = if value.contains('-') {
        '-'
    } else if value.contains('/') {
        '/'
    } else {
        return None;
    };
    let parts = value.split(separator).collect::<Vec<_>>();
    if parts.len() != 3 {
        return None;
    }

    let (year, month, day) = if parts[0].len() == 4 {
        (
            parts[0].parse::<u32>().ok()?,
            parts[1].parse::<u32>().ok()?,
            parts[2].parse::<u32>().ok()?,
        )
    } else {
        let first = parts[0].parse::<u32>().ok()?;
        let second = parts[1].parse::<u32>().ok()?;
        let year = parts[2].parse::<u32>().ok()?;
        let (month, day) = if first > 12 { (second, first) } else { (first, second) };
        (year, month, day)
    };

    if !(1900..=2100).contains(&year) || !(1..=12).contains(&month) {
        return None;
    }
    let leap_year = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days_in_month = match month {
        2 if leap_year => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if !(1..=days_in_month).contains(&day) {
        return None;
    }

    Some(format!("{year:04}-{month:02}-{day:02}"))
}

#[cfg(test)]
mod consumer_profile_tests {
    use super::normalize_mdt_birth_date;

    #[test]
    fn mdt_birth_dates_are_validated() {
        assert_eq!(normalize_mdt_birth_date("2004-10-21").as_deref(), Some("2004-10-21"));
        assert_eq!(normalize_mdt_birth_date("21/10/2004").as_deref(), Some("2004-10-21"));
        assert_eq!(normalize_mdt_birth_date("2003-02-29"), None);
    }
}

#[laravel::query]
pub struct CooperationMemberQuery {
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
    #[validate(max_length(32))]
    citizen_id: Option<String>,
}

pub async fn cooperation_member(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Query(query): Query<CooperationMemberQuery>,
) -> laravel::Result<Json<serde_json::Value>> {
    require_pharmacy_access(&user).await?;
    let citizen_id: String = query
        .citizen_id
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if !(6..=20).contains(&citizen_id.len()) || citizen_id.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(Json(
            serde_json::json!({"success":true,"is_cooperation_member":false,"member":null}),
        ));
    }
    let (unit, _) = crate::http::unit_scope::selected_in_session(&user, query.unit.as_deref(), &session, false).await?;
    Ok(Json(
        super::pharmacy_cooperation::legacy_member(&unit, &citizen_id).await?,
    ))
}

pub async fn legacy_presence_notification(
    Authenticated(user): Authenticated<UserRh>,
) -> laravel::Result<laravel::http::Response> {
    let key = format!("pharmacy-notification:{}", user.id);
    let limit = Limit::per_minute(30);
    rate_limit::check(&key, limit).await??;
    rate_limit::hit(&key, limit).await?;
    let unit = pharmacy_unit(&user, None);
    let row = db::query!(
        r#"SELECT status.status, n.message,
        GREATEST(0, FLOOR(EXTRACT(EPOCH FROM (
          LEAST(status.last_activity_at + (COALESCE((SELECT auto_offline_minutes FROM farmasi_online_settings
            WHERE unit_code={unit} ORDER BY updated_at DESC NULLS LAST,id DESC LIMIT 1),3) * INTERVAL '1 minute'),
            COALESCE(status.auto_offline_at, TIMESTAMP '9999-12-31'))
          - (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')))))::bigint AS remaining
        FROM user_farmasi_status status
        LEFT JOIN LATERAL (SELECT message FROM user_farmasi_notifications
          WHERE user_id=status.user_id AND type='check_online' AND is_read=0
          ORDER BY created_at DESC,id DESC LIMIT 1) n ON TRUE
        WHERE status.user_id={user.id}::bigint LIMIT 1"#
    )
    .select_one()
    .await?;
    let (status, message, remaining) = if let Some(row) = row {
        (
            row.try_get::<String>("status")?,
            row.try_get::<Option<String>>("message")?,
            row.try_get::<i64>("remaining")?,
        )
    } else {
        ("offline".to_owned(), None, 0)
    };
    let online = status == "online";
    let response = serde_json::json!({
        "status": if online { "online" } else { "offline" },
        "has_notif": online && message.is_some() && remaining > 0,
        "message": if online && remaining > 0 { message } else { None },
        "remaining": if online { remaining } else { 0 }
    });
    Ok(Json(response).with_header("cache-control", "no-store"))
}

pub async fn legacy_duty_limits(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Json<Value>> {
    let unit = pharmacy_unit(&user, None);
    expire_pharmacy_sessions(&unit, Some(user.id as i32)).await?;
    let row = db::query!(r#"SELECT
        COALESCE((SELECT max_duty_minutes FROM farmasi_online_settings WHERE unit_code={unit}
          ORDER BY updated_at DESC NULLS LAST,id DESC LIMIT 1),0) AS max_duty,
        COALESCE((SELECT cooldown_minutes FROM farmasi_online_settings WHERE unit_code={unit}
          ORDER BY updated_at DESC NULLS LAST,id DESC LIMIT 1),0) AS cooldown,
        COALESCE((SELECT GREATEST(0,FLOOR(EXTRACT(EPOCH FROM ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')-session_start))))::bigint
          FROM user_farmasi_sessions WHERE user_id={user.id}::bigint AND session_end IS NULL ORDER BY session_start DESC LIMIT 1),0) AS current_seconds,
        COALESCE((SELECT GREATEST(0,FLOOR(EXTRACT(EPOCH FROM (session_end + (COALESCE(
          (SELECT cooldown_minutes FROM farmasi_online_settings WHERE unit_code={unit}
            ORDER BY updated_at DESC NULLS LAST,id DESC LIMIT 1),0) * INTERVAL '1 minute')
            - (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')))))::bigint
          FROM user_farmasi_sessions WHERE user_id={user.id}::bigint AND session_end IS NOT NULL ORDER BY session_end DESC LIMIT 1),0) AS remaining
    "#).select_one().await?.or_abort(500)?;
    let max_duty: i32 = row.try_get("max_duty")?;
    let current: i64 = row.try_get("current_seconds")?;
    let remaining: i64 = row.try_get("remaining")?;
    let max_seconds = i64::from(max_duty) * 60;
    let expired = max_duty > 0 && current >= max_seconds;
    Ok(Json(
        serde_json::json!({"success":true,"current_session_seconds":current,
        "current_session_minutes":current / 60,"max_duty_minutes":max_duty,"max_duty_seconds":max_seconds,
        "should_auto_offline":expired,"auto_offline_reason":if expired {"max_duty_time"} else {""},
        "cooldown_remaining_seconds":remaining,"cooldown_remaining_minutes":(remaining + 59) / 60}),
    ))
}

pub async fn legacy_auto_offline(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Json<Value>> {
    let unit = pharmacy_unit(&user, None);
    expire_pharmacy_sessions(&unit, Some(user.id as i32)).await?;
    let online =
        db::query!("SELECT user_id FROM user_farmasi_status WHERE user_id={user.id}::bigint AND status='online'")
            .select_one()
            .await?
            .is_some();
    Ok(Json(if online {
        serde_json::json!({"success":false,"message":"Batas waktu jaga belum tercapai."})
    } else {
        serde_json::json!({"success":true,"message":"Auto offline berhasil","status":"offline"})
    }))
}

pub async fn legacy_presence_status(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Json<Value>> {
    require_pharmacy_access(&user).await?;
    let unit = pharmacy_unit(&user, None);
    expire_stale_pharmacy_sessions(&unit).await?;
    let row = db::query!("SELECT status FROM user_farmasi_status WHERE user_id={user.id}::bigint LIMIT 1")
        .select_one()
        .await?;
    let status = row
        .map(|r| r.try_get::<String>("status"))
        .transpose()?
        .unwrap_or_else(|| "offline".into());
    Ok(Json(serde_json::json!({"status":status})))
}

pub async fn legacy_deadline(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<laravel::http::Response> {
    let key = format!("pharmacy-deadline:{}", user.id);
    let limit = Limit::per_minute(30);
    rate_limit::check(&key, limit).await??;
    rate_limit::hit(&key, limit).await?;
    require_pharmacy_access(&user).await?;
    let unit = pharmacy_unit(&user, None);
    expire_stale_pharmacy_sessions(&unit).await?;
    let row = db::query!("SELECT floor(extract(epoch FROM (auto_offline_at-(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'))))::bigint AS remaining FROM user_farmasi_status WHERE user_id={user.id}::bigint AND status='online' AND auto_offline_at IS NOT NULL")
        .select_one().await?;
    let remaining = row
        .map(|r| r.try_get::<i64>("remaining"))
        .transpose()?
        .unwrap_or_default();
    Ok(Json(if remaining > 0 {
        serde_json::json!({"active":true,"remaining":remaining})
    } else {
        serde_json::json!({"active":false})
    })
    .with_header("cache-control", "no-store"))
}

pub async fn legacy_fairness(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Json<Value>> {
    require_pharmacy_access(&user).await?;
    let unit = pharmacy_unit(&user, None);
    expire_stale_pharmacy_sessions(&unit).await?;
    let self_status = db::query!("SELECT status FROM user_farmasi_status WHERE user_id={user.id}::bigint")
        .select_one()
        .await?
        .map(|r| r.try_get::<String>("status"))
        .transpose()?
        .unwrap_or_else(|| "offline".into());
    let rows = db::query!("SELECT u.id,u.full_name,u.position,count(s.id) AS total FROM user_farmasi_status f JOIN user_rh u ON u.id=f.user_id LEFT JOIN pharmacy_summary_sales s ON s.medic_user_id=u.id AND lower(coalesce(s.unit_code,'roxwood'))=lower({unit}) AND s.created_at >= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date AND s.created_at < (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date + INTERVAL '1 day' WHERE f.status='online' AND lower(coalesce(u.unit_code,'roxwood'))=lower({unit}) GROUP BY u.id,u.full_name,u.position ORDER BY total,u.id")
        .select().await?;
    let mut result = serde_json::json!({"blocked":false,"selisih":0,"threshold":10,"user_status":self_status});
    if rows.len() < 2 {
        return Ok(Json(result));
    }
    let own = rows
        .iter()
        .find(|r| r.try_get::<i32>("id").ok() == Some(user.id as i32));
    if let Some(own) = own {
        let lowest = &rows[0];
        let diff = (own.try_get::<i64>("total")? - lowest.try_get::<i64>("total")?).max(0);
        result["selisih"] = serde_json::json!(diff);
        if diff >= 10 && lowest.try_get::<i32>("id")? != user.id as i32 {
            result["blocked"] = serde_json::json!(true);
            result["medic_name"] = serde_json::json!(lowest.try_get::<String>("full_name")?);
            result["medic_jabatan"] = serde_json::json!(lowest.try_get::<Option<String>>("position")?);
            result["total_transaksi"] = serde_json::json!(lowest.try_get::<i64>("total")?);
        }
    }
    Ok(Json(result))
}

pub async fn legacy_cooldown(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Json<Value>> {
    require_pharmacy_access(&user).await?;
    let unit = pharmacy_unit(&user, None);
    let hour: i32 = db::query!("SELECT extract(hour FROM CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::int AS hour")
        .select_one()
        .await?
        .unwrap()
        .try_get("hour")?;
    if (15..18).contains(&hour) || !(3..21).contains(&hour) {
        return Ok(Json(serde_json::json!({"active":false,"reason":"peak_hours"})));
    }
    let row = db::query!("WITH clock AS (SELECT CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' AS now), latest AS (SELECT medic_user_id,medic_name,created_at FROM pharmacy_summary_sales,clock WHERE lower(coalesce(unit_code,'roxwood'))=lower({unit}) AND created_at>=clock.now::date AND created_at<clock.now::date+INTERVAL '1 day' ORDER BY created_at DESC,id DESC LIMIT 1) SELECT medic_name,extract(epoch FROM (created_at+INTERVAL '60 seconds'-clock.now))::bigint AS remaining,(extract(epoch FROM ((created_at+INTERVAL '60 seconds') AT TIME ZONE 'Asia/Jakarta')))::bigint AS until,extract(epoch FROM (clock.now AT TIME ZONE 'Asia/Jakarta'))::bigint AS now,extract(hour FROM clock.now)::int AS hour FROM latest,clock WHERE medic_user_id={user.id}::bigint")
        .select_one().await?;
    let Some(row) = row else {
        return Ok(Json(serde_json::json!({"active":false})));
    };
    let hour: i32 = row.try_get("hour")?;
    if (15..18).contains(&hour) || !(3..21).contains(&hour) {
        return Ok(Json(serde_json::json!({"active":false,"reason":"peak_hours"})));
    }
    let remaining: i64 = row.try_get("remaining")?;
    if remaining <= 0 {
        return Ok(Json(serde_json::json!({"active":false})));
    }
    Ok(Json(
        serde_json::json!({"active":true,"remain":remaining,"last_by":row.try_get::<Option<String>>("medic_name")?,
        "server_now":row.try_get::<i64>("now")?,"cooldown_until":row.try_get::<i64>("until")?}),
    ))
}

pub async fn legacy_online_medics(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Query(query): Query<crate::http::unit_scope::WriteUnitQuery>,
) -> laravel::Result<Json<Value>> {
    use super::staff_search::{position_label, role_label};
    require_pharmacy_access(&user).await?;
    let (unit, _) = crate::http::unit_scope::selected_in_session(&user, query.unit.as_deref(), &session, false).await?;
    expire_stale_pharmacy_sessions(&unit).await?;
    let data = load_online_medics(user.id as i32, &unit, can_manage_unit(&user, &unit)).await?;
    let rows = data.medics.into_iter().map(|m| {
        let seconds = m.current_online_seconds.max(0);
        let division = crate::http::middleware::normalize_division(&m.division);
        let division = match division.as_str() {
            "medical affair" => "Medical Affair".to_owned(),
            "general affair" => "General Affair".to_owned(),
            "executive" => "Executive".to_owned(),
            "forensic" => "Forensic".to_owned(),
            _ if m.division == "—" => "-".to_owned(),
            _ => m.division.clone(),
        };
        serde_json::json!({"user_id":m.user_id,"medic_name":m.full_name,"medic_jabatan":m.position,
            "medic_role":m.role,"medic_division":m.division,"medic_batch":m.batch,"tanggal_masuk":m.joined_date,
            "total_transaksi":m.today_transactions,"total_pendapatan":m.today_revenue,"bonus_40":m.today_bonus,
            "total_transaksi_semua":m.all_transactions,"weekly_transaksi":m.weekly_transactions,
            "current_online_seconds":seconds,"current_online_text":format!("{}j {}m {}d",seconds/3600,(seconds%3600)/60,seconds%60),
            "join_duration_text":m.join_duration_text,"medic_role_label":role_label(&m.role),
            "medic_position_label":position_label(Some(&m.position)),"medic_division_label":division})
    }).collect::<Vec<_>>();
    Ok(Json(serde_json::json!(rows)))
}

pub async fn legacy_settings(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Json<Value>> {
    let unit = pharmacy_unit(&user, None);
    let row = db::query!("SELECT max_online_medics,max_duty_minutes,cooldown_minutes,updated_at::text AS updated_at FROM farmasi_online_settings WHERE lower(unit_code)=lower({unit}) ORDER BY updated_at DESC NULLS LAST,id DESC LIMIT 1")
        .select_one().await?;
    let (online, duty, cooldown, updated) = if let Some(r) = row {
        (
            r.try_get::<i32>("max_online_medics")?,
            r.try_get::<i32>("max_duty_minutes")?,
            r.try_get::<i32>("cooldown_minutes")?,
            r.try_get::<Option<String>>("updated_at")?,
        )
    } else {
        (0, 0, 0, None)
    };
    let can_edit = legacy_settings_allowed(&user).await?;
    let duration = if duty > 0 {
        format!("{:02}:{:02}:00", duty / 60, duty % 60)
    } else {
        String::new()
    };
    Ok(Json(
        serde_json::json!({"success":true,"settings":{"max_online_medics":online,"max_duty_minutes":duty,
        "cooldown_minutes":cooldown,"updated_at":updated,"max_duty_duration":duration},"can_edit":can_edit}),
    ))
}

async fn legacy_settings_allowed(user: &UserRh) -> laravel::Result<bool> {
    let division = db::query!("SELECT division FROM user_rh WHERE id={user.id}::bigint")
        .select_one()
        .await?
        .map(|r| r.try_get::<Option<String>>("division"))
        .transpose()?
        .flatten()
        .unwrap_or_default();
    let compact: String = division
        .chars()
        .filter(|c| !matches!(c, ' ' | '_' | '-'))
        .flat_map(char::to_lowercase)
        .collect();
    Ok(matches!(
        compact.as_str(),
        "generalaffair" | "executive" | "comitedisiplin" | "disciplinarycommittee"
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyPharmacySettings {
    max_online_medics: Option<i32>,
    max_duty_minutes: Option<i32>,
    max_duty_duration: Option<String>,
    cooldown_minutes: Option<i32>,
}

pub async fn legacy_save_settings(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyPharmacySettings>,
) -> laravel::Result<Json<Value>> {
    let failure = |message: &str| Json(serde_json::json!({"success":false,"message":message}));
    if !legacy_settings_allowed(&user).await? {
        return Ok(failure("Akses ditolak"));
    }
    let duty = match form.max_duty_duration.as_deref().map(str::trim) {
        Some(value) if !value.is_empty() && value != "0" => match duty_duration_minutes(value) {
            Some(minutes) => minutes,
            None => return Ok(failure("Format maksimal waktu jaga harus HH:MM:SS atau H:MM:SS")),
        },
        _ => form.max_duty_minutes.unwrap_or(0).max(0),
    };
    let online = form.max_online_medics.unwrap_or(0).max(0);
    let cooldown = form.cooldown_minutes.unwrap_or(0).max(0);
    if online > 500 || duty > 1440 || cooldown > 1440 {
        return Ok(failure("Pengaturan melebihi batas yang diizinkan."));
    }
    let unit = pharmacy_unit(&user, None);
    save_pharmacy_settings(&user, &unit, online, duty, None, cooldown).await?;
    Ok(Json(
        serde_json::json!({"success":true,"message":"Settings berhasil disimpan",
        "settings":{"max_online_medics":online,"max_duty_minutes":duty,"cooldown_minutes":cooldown}}),
    ))
}

fn duty_duration_minutes(value: &str) -> Option<i32> {
    let parts: Vec<_> = value.split(':').collect();
    let (hours, minutes, seconds) = match parts.as_slice() {
        [minutes, seconds] => (0, minutes.parse::<i32>().ok()?, seconds.parse::<i32>().ok()?),
        [hours, minutes, seconds] => (
            hours.parse::<i32>().ok()?,
            minutes.parse::<i32>().ok()?,
            seconds.parse::<i32>().ok()?,
        ),
        _ => return None,
    };
    if hours < 0 || !(0..60).contains(&minutes) || !(0..60).contains(&seconds) {
        return None;
    }
    hours
        .checked_mul(60)?
        .checked_add(minutes)?
        .checked_add(i32::from(seconds > 0))
}

#[laravel::input]
#[validate(authenticated)]
pub struct MdtRequest {
    #[validate(required, one_of("roxwood"))]
    unit: String,
    #[validate(required, min_length(6), max_length(20))]
    citizen_id: String,
}

pub async fn mdt_request(
    Authenticated(user): Authenticated<UserRh>,
    Valid(input): Valid<MdtRequest>,
) -> laravel::Result<Json<Value>> {
    require_pharmacy_access(&user).await?;
    super::consumers::require_access(&user).await?;
    if crate::http::unit_scope::hospital() != "roxwood"
        || input.unit != "roxwood"
        || user.unit_code.as_deref() != Some("roxwood")
        || user.is_active != 1
        || user.is_verified != 1
    {
        laravel::abort!(403);
    }
    let cid = input.citizen_id.trim().to_ascii_uppercase();
    if !(6..=20).contains(&cid.len())
        || !cid.bytes().all(|c| c.is_ascii_alphanumeric())
        || !cid.bytes().any(|c| c.is_ascii_alphabetic())
    {
        laravel::abort!(422);
    }
    let uid = user.id as i64;
    let key = format!("pharmacy-mdt:{uid}");
    let limit = Limit::per_minute(30);
    rate_limit::check(&key, limit).await??;
    rate_limit::hit(&key, limit).await?;
    let row = db::query!(
        r#"SELECT EXISTS(SELECT 1 FROM consumer_profiles WHERE citizen_id={cid}
                    AND NULLIF(BTRIM(name),'') IS NOT NULL) AS ready,
              EXISTS(SELECT 1 FROM pharmacy_mdt_requests WHERE citizen_id={cid}
                    AND requested_at > NOW()-INTERVAL '90 seconds') AS pending"#
    )
    .select_one()
    .await?
    .or_abort(500)?;
    let ready = row.try_get::<bool>("ready")? || confirmed_missing("roxwood", &cid).await?;
    if !ready && !row.try_get::<bool>("pending")? {
        let key = format!("pharmacy-mdt-new:{uid}");
        let limit = Limit::per_minute(8);
        rate_limit::check(&key, limit).await??;
        rate_limit::hit(&key, limit).await?;
        db::query!(
            r#"INSERT INTO pharmacy_mdt_requests (citizen_id,requested_by) VALUES ({cid},{uid})
               ON CONFLICT (citizen_id) DO UPDATE SET requested_at=NOW(),requested_by=EXCLUDED.requested_by,claimed_at=NULL
               WHERE pharmacy_mdt_requests.requested_at <= NOW()-INTERVAL '90 seconds'"#
        ).statement().await?;
    }
    Ok(Json(serde_json::json!({"ready":ready})))
}

pub async fn mdt_next(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Json<Value>> {
    if crate::http::unit_scope::hospital() != "roxwood" || user.id != 5 || !user.is_programmer_roxwood() {
        laravel::abort!(403);
    }
    super::consumers::require_access(&user).await?;
    db::query!("DELETE FROM pharmacy_mdt_requests WHERE requested_at < NOW()-INTERVAL '2 minutes'")
        .statement()
        .await?;
    let row = db::query!(
        r#"UPDATE pharmacy_mdt_requests SET claimed_at=NOW()
           WHERE citizen_id=(
               SELECT q.citizen_id FROM pharmacy_mdt_requests q
               WHERE q.requested_at > NOW()-INTERVAL '90 seconds'
                 AND (q.claimed_at IS NULL OR q.claimed_at < NOW()-INTERVAL '40 seconds')
                 AND NOT EXISTS (SELECT 1 FROM consumer_profiles p WHERE p.citizen_id=q.citizen_id
                                  AND NULLIF(BTRIM(p.name),'') IS NOT NULL)
                 AND NOT EXISTS (SELECT 1 FROM consumer_mdt_checks c WHERE c.unit_code='roxwood'
                                  AND c.citizen_id=q.citizen_id AND c.result IN ('empty','verified'))
               ORDER BY q.claimed_at NULLS FIRST,(q.requested_by=5),q.requested_at LIMIT 1 FOR UPDATE SKIP LOCKED
           ) RETURNING citizen_id"#
    )
    .select_one()
    .await?;
    let id = row.map(|r| r.try_get::<String>("citizen_id")).transpose()?;
    Ok(Json(serde_json::json!({"id":id})))
}

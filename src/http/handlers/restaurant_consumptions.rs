use chrono::{Datelike, Duration, NaiveDate};
use laravel::auth::Authenticated;
use laravel::db;
use laravel::http::{Download, UploadedFile};
use laravel::inertia::{self, Page, props};
use laravel::prelude::{IntoResponse, Json, OrAbort, Params, Query, Redirect, Response, Valid};
use laravel::storage::{self, FileResponse};
use laravel::validation::invalid;
use serde::Serialize;

use crate::http::middleware::{normalize_division, normalize_role};
use crate::models::UserRh;

#[laravel::query]
pub struct ConsumptionFilters {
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
    #[validate(date)]
    from: Option<String>,
    #[validate(date)]
    to: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ConsumptionInput {
    #[validate(required, min_value(1))]
    restaurant_id: i32,
    #[validate(required, date)]
    delivery_date: String,
    #[validate(required, min_length(5), max_length(5))]
    delivery_time: String,
    #[validate(required, min_value(1), max_value(1000))]
    packet_count: i32,
    #[validate(max_length(1000))]
    notes: Option<String>,
    #[validate(required, image, max_kilobytes(8192))]
    ktp_file: UploadedFile,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ConsumptionUpdate {
    #[validate(required, min_value(1))]
    restaurant_id: i32,
    #[validate(required, date)]
    delivery_date: String,
    #[validate(required, min_length(5), max_length(5))]
    delivery_time: String,
    #[validate(required, min_value(1), max_value(1000))]
    packet_count: i32,
    #[validate(max_length(1000))]
    notes: Option<String>,
    #[validate(image, max_kilobytes(8192))]
    ktp_file: Option<UploadedFile>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ConsumptionAction {
    #[validate(required, one_of("approve", "paid", "delete"))]
    action: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct BulkConsumptionAction {
    #[validate(required, min_items(1))]
    ids: Vec<i32>,
    #[validate(required, one_of("paid", "delete"))]
    action: String,
}

#[laravel::query]
pub struct LegacyActionQuery {
    action: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyActionInput {
    id: Option<i32>,
    #[validate(min_value(1))]
    restaurant_id: Option<i32>,
    #[validate(date)]
    delivery_date: Option<String>,
    #[validate(min_length(5), max_length(5))]
    delivery_time: Option<String>,
    #[validate(min_value(1), max_value(1000))]
    packet_count: Option<i32>,
    #[validate(max_length(1000))]
    notes: Option<String>,
    #[validate(image, max_kilobytes(8192))]
    ktp_file: Option<UploadedFile>,
}

#[derive(Serialize)]
struct Restaurant {
    id: i32,
    name: String,
    price: String,
    tax: String,
}

#[derive(Serialize)]
struct Consumption {
    id: i32,
    code: String,
    restaurant_id: i32,
    restaurant: String,
    recipient: String,
    recipient_id: i32,
    date: String,
    time: String,
    packets: i32,
    price: String,
    subtotal: String,
    tax: String,
    tax_percentage: String,
    total: String,
    notes: Option<String>,
    status: String,
    paid_by_name: Option<String>,
    paid_at: Option<String>,
    created_at: String,
    has_local_file: bool,
    has_legacy_file: bool,
    can_edit: bool,
}

#[derive(Serialize)]
struct ConsumptionTotals {
    packets: i64,
    subtotal: String,
    tax: String,
    total: String,
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<ConsumptionFilters>,
) -> laravel::Result<Page> {
    let range = filters.range.as_deref().unwrap_or("week4");
    if range == "custom" && (filters.from.is_none() || filters.to.is_none()) {
        invalid!(from => "Pilih tanggal awal dan akhir.");
    }
    if range == "custom" && filters.from > filters.to {
        invalid!(to => "Tanggal akhir harus setelah tanggal awal.");
    }
    let from = if range == "custom" { filters.from.clone() } else { None };
    let to = if range == "custom" { filters.to.clone() } else { None };
    let (start, end) = period_bounds(range, from.as_deref(), to.as_deref(), jakarta_today())?;
    let manager = can_manage(&user);
    let editable = can_edit(&user).await?;
    let consumptions = load_consumptions(1, Some(start.to_string()), Some(end.to_string()), editable).await?;
    let totals = consumption_totals(start, end).await?;
    let restaurants = db::query!(
        r#"SELECT id, restaurant_name, price_per_packet::text AS price, tax_percentage::text AS tax
           FROM restaurant_settings WHERE is_active = 1 ORDER BY restaurant_name"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| -> laravel::Result<Restaurant> {
        Ok(Restaurant {
            id: row.try_get("id")?,
            name: row.try_get("restaurant_name")?,
            price: row.try_get("price")?,
            tax: row.try_get("tax")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    Ok(inertia::render(
        "RestaurantConsumptions",
        props! {
            consumptions, totals, restaurants, range, from, to, can_manage => manager, can_delete => is_director(&user), recipient => user.full_name,
        },
    ))
}

async fn consumption_totals(start: NaiveDate, end: NaiveDate) -> laravel::Result<ConsumptionTotals> {
    let start = start.to_string();
    let end = end.to_string();
    let row = db::query!(
        r#"SELECT COALESCE(SUM(packet_count), 0)::bigint AS packets,
           COALESCE(SUM(subtotal), 0)::text AS subtotal,
           COALESCE(SUM(tax_amount), 0)::text AS tax,
           COALESCE(SUM(total_amount), 0)::text AS total
           FROM restaurant_consumptions WHERE delivery_date BETWEEN {start}::date AND {end}::date"#
    )
    .select_one()
    .await?
    .or_abort(500)?;
    Ok(ConsumptionTotals {
        packets: row.try_get("packets")?,
        subtotal: row.try_get("subtotal")?,
        tax: row.try_get("tax")?,
        total: row.try_get("total")?,
    })
}

async fn load_consumptions(
    days: i32,
    from: Option<String>,
    to: Option<String>,
    editable: bool,
) -> laravel::Result<Vec<Consumption>> {
    let rows = db::query!(
        r#"SELECT c.id, c.consumption_code, c.restaurant_id, c.restaurant_name, c.recipient_name, c.recipient_user_id,
           TO_CHAR(c.delivery_date, 'YYYY-MM-DD') AS delivery_date, TO_CHAR(c.delivery_time, 'HH24:MI') AS delivery_time,
           c.packet_count, c.price_per_packet::text AS price, c.subtotal::text AS subtotal,
           c.tax_amount::text AS tax, c.tax_percentage::text AS tax_percentage, c.total_amount::text AS total, c.notes, c.status,
           c.created_at::text AS created_at, payer.full_name AS paid_by_name,
           TO_CHAR(c.paid_at AT TIME ZONE 'Asia/Jakarta', 'YYYY-MM-DD"T"HH24:MI:SS') AS paid_at,
           COALESCE((c.ktp_file LIKE 'restaurant-ktp/%' OR starts_with(c.ktp_file, 'storage/restaurant_ktp/')), false) AS has_local_file,
           false AS has_legacy_file,
           {editable} AND c.status IN ('pending', 'approved') AS can_edit
           FROM restaurant_consumptions c
           LEFT JOIN user_rh payer ON payer.id = c.paid_by
           WHERE c.delivery_date >= COALESCE({from}::date, (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - ({days} - 1))
             AND c.delivery_date <= COALESCE({to}::date, (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date)
           ORDER BY c.delivery_date DESC, c.delivery_time DESC, c.id DESC"#
    ).select().await?;
    let consumptions = rows
        .into_iter()
        .map(|row| -> laravel::Result<Consumption> {
            Ok(Consumption {
                id: row.try_get("id")?,
                code: row.try_get("consumption_code")?,
                restaurant_id: row.try_get("restaurant_id")?,
                restaurant: row.try_get("restaurant_name")?,
                recipient: row.try_get("recipient_name")?,
                recipient_id: row.try_get("recipient_user_id")?,
                date: row.try_get("delivery_date")?,
                time: row.try_get("delivery_time")?,
                packets: row.try_get("packet_count")?,
                price: row.try_get("price")?,
                subtotal: row.try_get("subtotal")?,
                tax: row.try_get("tax")?,
                tax_percentage: row.try_get("tax_percentage")?,
                total: row.try_get("total")?,
                notes: row.try_get("notes")?,
                status: row.try_get("status")?,
                paid_by_name: row.try_get("paid_by_name")?,
                paid_at: row.try_get("paid_at")?,
                created_at: row.try_get::<Option<String>>("created_at")?.unwrap_or_default(),
                has_local_file: row.try_get("has_local_file")?,
                has_legacy_file: row.try_get("has_legacy_file")?,
                can_edit: row.try_get("can_edit")?,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;
    Ok(consumptions)
}

pub async fn export(
    Authenticated(_user): Authenticated<UserRh>,
    Query(filters): Query<ConsumptionFilters>,
) -> laravel::Result<Download> {
    let range = filters.range.as_deref().unwrap_or("week4");
    let (start, end) = period_bounds(range, filters.from.as_deref(), filters.to.as_deref(), jakarta_today())?;
    let mut rows = load_consumptions(1, Some(start.to_string()), Some(end.to_string()), false).await?;
    rows.sort_by(|a, b| {
        a.date
            .cmp(&b.date)
            .then_with(|| a.created_at.cmp(&b.created_at))
            .then_with(|| a.id.cmp(&b.id))
    });
    let bytes = match consumption_workbook(&rows, start, end) {
        Ok(bytes) => bytes,
        Err(_) => laravel::abort!(500),
    };
    let now = chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now())
        .with_timezone(&chrono::FixedOffset::east_opt(7 * 3600).unwrap());
    Ok(Download::new(
        format!("konsumsi_restoran_{}.xlsx", now.format("%Y-%m-%d_%H-%M-%S")),
        bytes,
    ))
}

fn jakarta_today() -> NaiveDate {
    chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now())
        .with_timezone(&chrono::FixedOffset::east_opt(7 * 3600).unwrap())
        .date_naive()
}

fn period_bounds(
    range: &str,
    from: Option<&str>,
    to: Option<&str>,
    today: NaiveDate,
) -> laravel::Result<(NaiveDate, NaiveDate)> {
    let monday = today - Duration::days(today.weekday().num_days_from_monday() as i64);
    Ok(match range {
        "today" => (today, today),
        "yesterday" => (today - Duration::days(1), today - Duration::days(1)),
        "last7" => (today - Duration::days(6), today),
        "month1" => {
            let first = today.with_day(1).unwrap();
            let next = first.checked_add_months(chrono::Months::new(1)).unwrap();
            (first, next - Duration::days(1))
        }
        "custom" => {
            let parse = |s: Option<&str>| s.and_then(|v| NaiveDate::parse_from_str(v, "%Y-%m-%d").ok());
            let (Some(start), Some(end)) = (parse(from), parse(to)) else {
                invalid!(from => "Pilih rentang tanggal yang valid.");
            };
            if start > end {
                invalid!(to => "Tanggal akhir harus setelah tanggal awal.");
            }
            (start, end)
        }
        _ => {
            let offset = match range {
                "week1" => 21,
                "week2" => 14,
                "week3" => 7,
                _ => 0,
            };
            let start = monday - Duration::days(offset);
            (start, start + Duration::days(6))
        }
    })
}

fn consumption_workbook(
    rows: &[Consumption],
    start: NaiveDate,
    end: NaiveDate,
) -> Result<Vec<u8>, rust_xlsxwriter::XlsxError> {
    use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder};
    let mut workbook = rust_xlsxwriter::Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.set_name("Konsumsi Restoran")?;
    sheet.set_zoom(80);
    let title = Format::new()
        .set_bold()
        .set_font_size(16)
        .set_font_color(Color::RGB(0x0F766E))
        .set_align(FormatAlign::Center);
    let subtitle = Format::new()
        .set_font_color(Color::RGB(0x64748B))
        .set_align(FormatAlign::Center);
    let header = Format::new()
        .set_bold()
        .set_font_color(Color::White)
        .set_background_color(Color::RGB(0x0D9488))
        .set_border(FormatBorder::Thin)
        .set_border_color(Color::RGB(0x0F766E))
        .set_align(FormatAlign::Center);
    let normal = Format::new()
        .set_border(FormatBorder::Thin)
        .set_border_color(Color::RGB(0xE2E8F0));
    let numeric = normal.clone().set_num_format("#,##0").set_align(FormatAlign::Right);
    let centered = normal.clone().set_align(FormatAlign::Center);
    let paid = Color::RGB(0xD1FAE5);
    let approved = Color::RGB(0xDBEAFE);
    let pending = Color::RGB(0xFEF3C7);
    sheet.merge_range(0, 0, 0, 13, "LAPORAN KONSUMSI RESTORAN", &title)?;
    sheet.merge_range(
        1,
        0,
        1,
        13,
        &format!("Periode: {} – {}", start.format("%d %b %Y"), end.format("%d %b %Y")),
        &subtitle,
    )?;
    for (row, height) in [(0, 28), (1, 20), (2, 8), (3, 26)] {
        sheet.set_row_height(row, height)?;
    }
    for (col, label) in [
        "No",
        "Kode",
        "Hari",
        "Tanggal",
        "Jam",
        "Restoran",
        "Penerima",
        "Paket",
        "Harga/Paket",
        "Subtotal",
        "Pajak (%)",
        "Pajak ($)",
        "Total",
        "Status",
    ]
    .iter()
    .enumerate()
    {
        sheet.write_string_with_format(3, col as u16, *label, &header)?;
    }
    let mut packets = 0i64;
    let mut subtotal = 0.0;
    let mut tax = 0.0;
    let mut grand = 0.0;
    for (index, item) in rows.iter().enumerate() {
        let row = (index + 4) as u32;
        let date = NaiveDate::parse_from_str(&item.date, "%Y-%m-%d").ok();
        let day = date
            .map(|d| {
                ["Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu", "Minggu"]
                    [d.weekday().num_days_from_monday() as usize]
            })
            .unwrap_or("-");
        let date_label = date
            .map(|d| d.format("%d %b %Y").to_string())
            .unwrap_or_else(|| item.date.clone());
        let color = match item.status.to_lowercase().as_str() {
            "paid" => Some(paid),
            "approved" => Some(approved),
            "pending" => Some(pending),
            _ => None,
        };
        let style = |base: &Format| match color {
            Some(c) => base.clone().set_background_color(c),
            None => base.clone(),
        };
        let normal = style(&normal);
        let centered = style(&centered);
        let numeric = style(&numeric);
        sheet.write_number_with_format(row, 0, (index + 1) as f64, &centered)?;
        for (col, value) in [
            (1, item.code.as_str()),
            (2, day),
            (3, &date_label),
            (4, &item.time),
            (5, &item.restaurant),
            (6, &item.recipient),
            (13, &item.status.to_uppercase()),
        ] {
            let format = if matches!(col, 2 | 3 | 6 | 13) {
                &centered
            } else {
                &normal
            };
            sheet.write_string_with_format(row, col, value, format)?;
        }
        sheet.write_number_with_format(row, 7, item.packets as f64, &normal)?;
        let amount = |s: &str| s.parse::<f64>().unwrap_or(0.0);
        for (col, value) in [
            (8, &item.price),
            (9, &item.subtotal),
            (10, &item.tax_percentage),
            (11, &item.tax),
            (12, &item.total),
        ] {
            sheet.write_number_with_format(row, col, amount(value), &numeric)?;
        }
        packets += item.packets as i64;
        subtotal += amount(&item.subtotal);
        tax += amount(&item.tax);
        grand += amount(&item.total);
    }
    let summary = (rows.len() + 5) as u32;
    let summary_title = Format::new()
        .set_bold()
        .set_font_size(12)
        .set_font_color(Color::RGB(0x0F766E));
    let grand_format = numeric.clone().set_bold().set_font_color(Color::RGB(0x047857));
    sheet.merge_range(summary, 0, summary, 2, "RINGKASAN", &summary_title)?;
    for (index, (label, value)) in [
        ("Total Record", rows.len() as f64),
        ("Total Paket", packets as f64),
        ("Subtotal", subtotal),
        ("Total Pajak", tax),
        ("GRAND TOTAL", grand),
    ]
    .into_iter()
    .enumerate()
    {
        let row = summary + 1 + index as u32;
        sheet.write_string_with_format(row, 0, label, if index == 4 { &summary_title } else { &normal })?;
        sheet.write_string_with_format(row, 1, ":", &centered)?;
        sheet.write_number_with_format(row, 2, value, if index == 4 { &grand_format } else { &numeric })?;
    }
    sheet.set_freeze_panes(3, 0)?;
    for (col, width) in [6., 18., 10., 14., 8., 20., 20., 10., 14., 14., 12., 14., 14., 12.]
        .iter()
        .enumerate()
    {
        sheet.set_column_width(col as u16, *width)?;
    }
    workbook.save_to_buffer()
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<ConsumptionInput>,
) -> laravel::Result<Redirect> {
    create_consumption(
        &user,
        ConsumptionUpdate {
            restaurant_id: form.restaurant_id,
            delivery_date: form.delivery_date,
            delivery_time: form.delivery_time,
            packet_count: form.packet_count,
            notes: form.notes,
            ktp_file: Some(form.ktp_file),
        },
    )
    .await?;
    Ok(Redirect::to("/dashboard/restaurant-consumptions").with("status", "Konsumsi berhasil dicatat."))
}

async fn create_consumption(user: &UserRh, form: ConsumptionUpdate) -> laravel::Result<()> {
    validate_time(&form.delivery_time)?;
    ensure_restaurant(form.restaurant_id).await?;
    let path = match form.ktp_file {
        Some(file) => Some(file.store("restaurant-ktp").disk("local").await?),
        None => None,
    };
    let user_id = user.id as i32;
    let result = db::query!(
        r#"INSERT INTO restaurant_consumptions
           (consumption_code, restaurant_id, restaurant_name, recipient_user_id, recipient_name,
            delivery_date, delivery_time, packet_count, price_per_packet, tax_percentage,
            subtotal, tax_amount, total_amount, ktp_file, notes, created_by)
           SELECT 'CONS-' || TO_CHAR(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta', 'YYYYMMDD') || '-' ||
                  UPPER(SUBSTRING(MD5(random()::text || clock_timestamp()::text), 1, 6)),
             r.id, r.restaurant_name, u.id, u.full_name, {form.delivery_date}::date, {form.delivery_time}::time,
             {form.packet_count}, r.price_per_packet, r.tax_percentage,
             ROUND(r.price_per_packet * {form.packet_count}, 2),
             ROUND(r.price_per_packet * {form.packet_count} * r.tax_percentage / 100, 2),
             ROUND(r.price_per_packet * {form.packet_count} + ROUND(r.price_per_packet * {form.packet_count} * r.tax_percentage / 100, 2), 2),
             {path}, {form.notes}, u.id
           FROM restaurant_settings r CROSS JOIN user_rh u
           WHERE r.id = {form.restaurant_id} AND r.is_active = 1 AND u.id = {user_id}
             AND r.price_per_packet * {form.packet_count} * (1 + r.tax_percentage / 100) <= 99999999.99
           RETURNING id"#
    ).select_one().await;
    match result {
        Ok(Some(_)) => (),
        Ok(None) => {
            remove_local(path.as_deref()).await?;
            invalid!(restaurant_id => "Restoran tidak tersedia.");
        }
        Err(error) => {
            let _ = remove_local(path.as_deref()).await;
            return Err(error);
        }
    }
    Ok(())
}

pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    Valid(form): Valid<ConsumptionUpdate>,
) -> laravel::Result<Redirect> {
    update_consumption(&user, id, form).await?;
    Ok(Redirect::to("/dashboard/restaurant-consumptions").with("status", "Konsumsi berhasil diperbarui."))
}

async fn update_consumption(user: &UserRh, id: i32, form: ConsumptionUpdate) -> laravel::Result<()> {
    validate_time(&form.delivery_time)?;
    let old_path = editable_path(id, user).await?;
    ensure_restaurant(form.restaurant_id).await?;
    let new_path = match form.ktp_file {
        Some(file) => Some(file.store("restaurant-ktp").disk("local").await?),
        None => old_path.clone(),
    };
    let result = db::query!(
        r#"UPDATE restaurant_consumptions c SET restaurant_id = r.id, restaurant_name = r.restaurant_name,
           delivery_date = {form.delivery_date}::date, delivery_time = {form.delivery_time}::time,
           packet_count = {form.packet_count}, price_per_packet = r.price_per_packet, tax_percentage = r.tax_percentage,
           subtotal = ROUND(r.price_per_packet * {form.packet_count}, 2),
           tax_amount = ROUND(r.price_per_packet * {form.packet_count} * r.tax_percentage / 100, 2),
           total_amount = ROUND(r.price_per_packet * {form.packet_count} + ROUND(r.price_per_packet * {form.packet_count} * r.tax_percentage / 100, 2), 2),
           ktp_file = {new_path}, notes = {form.notes}
           FROM restaurant_settings r WHERE c.id = {id} AND c.status IN ('pending', 'approved')
             AND r.id = {form.restaurant_id} AND r.is_active = 1
             AND r.price_per_packet * {form.packet_count} * (1 + r.tax_percentage / 100) <= 99999999.99 RETURNING c.id"#
    ).select_one().await;
    match result {
        Ok(Some(_)) => {
            if new_path != old_path {
                remove_local(old_path.as_deref()).await?;
            }
        }
        other => {
            if new_path != old_path {
                remove_local(new_path.as_deref()).await?;
            }
            match other {
                Err(error) => return Err(error),
                _ => invalid!(restaurant_id => "Konsumsi atau restoran sudah berubah."),
            }
        }
    }
    Ok(())
}

pub async fn action(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    Valid(form): Valid<ConsumptionAction>,
) -> laravel::Result<Redirect> {
    if !can_manage(&user) || (form.action == "delete" && !is_director(&user)) {
        laravel::abort!(403);
    }
    apply_action(&user, id, &form.action).await?;
    Ok(Redirect::to("/dashboard/restaurant-consumptions").with("status", "Status konsumsi berhasil diperbarui."))
}

async fn apply_action(user: &UserRh, id: i32, action: &str) -> laravel::Result<()> {
    let actor = user.id as i32;
    match action {
        "approve" => {
            db::query!(
                r#"UPDATE restaurant_consumptions SET status = 'approved', approved_by = {actor},
               approved_at = CURRENT_TIMESTAMP WHERE id = {id} AND status = 'pending' RETURNING id"#
            )
            .select_one()
            .await?
            .or_abort(404)?;
        }
        "paid" => {
            db::query!(
                r#"UPDATE restaurant_consumptions SET status = 'paid', paid_by = {actor},
               paid_at = CURRENT_TIMESTAMP WHERE id = {id} AND status IN ('pending', 'approved') RETURNING id"#
            )
            .select_one()
            .await?
            .or_abort(404)?;
        }
        "delete" => {
            let row = db::query!(r#"DELETE FROM restaurant_consumptions WHERE id = {id} RETURNING ktp_file"#)
                .select_one()
                .await?
                .or_abort(404)?;
            let path: Option<String> = row.try_get("ktp_file")?;
            remove_local(path.as_deref()).await?;
        }
        _ => laravel::abort!(422),
    }
    Ok(())
}

pub async fn legacy_action(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<LegacyActionQuery>,
    Valid(form): Valid<LegacyActionInput>,
) -> laravel::Result<Response> {
    let action = query.action.as_deref().unwrap_or_default();
    let failure = |message: &str| Json(serde_json::json!({ "success": false, "message": message })).into_response();
    match action {
        "create" | "update" => {
            if action == "update" && !can_edit(&user).await? {
                return Ok(failure("Hanya manager General Affair atau Director yang bisa mengedit"));
            }
            let (Some(restaurant_id), Some(delivery_date), Some(delivery_time), Some(packet_count)) = (
                form.restaurant_id,
                form.delivery_date,
                form.delivery_time,
                form.packet_count,
            ) else {
                return Ok(failure("Restoran, tanggal, jam, dan jumlah paket wajib diisi"));
            };
            let input = ConsumptionUpdate {
                restaurant_id,
                delivery_date,
                delivery_time,
                packet_count,
                notes: form.notes,
                ktp_file: form.ktp_file,
            };
            if action == "create" {
                create_consumption(&user, input).await?;
            } else {
                let Some(id) = form.id.filter(|id| *id > 0) else {
                    return Ok(failure("ID tidak valid"));
                };
                if !has_status(id, &["pending", "approved"]).await? {
                    return Ok(failure("Data tidak ditemukan atau sudah lunas"));
                }
                update_consumption(&user, id, input).await?;
            }
        }
        "approve" | "paid" | "delete" => {
            if !can_manage(&user) || (action == "delete" && !is_director(&user)) {
                return Ok(failure("Anda tidak memiliki izin"));
            }
            let Some(id) = form.id.filter(|id| *id > 0) else {
                return Ok(failure("ID tidak valid"));
            };
            let exists = match action {
                "approve" => has_status(id, &["pending"]).await?,
                "paid" => has_status(id, &["pending", "approved"]).await?,
                _ => db::query!("SELECT id FROM restaurant_consumptions WHERE id = {id}")
                    .select_one()
                    .await?
                    .is_some(),
            };
            if !exists {
                return Ok(failure("Data tidak ditemukan atau status tidak valid"));
            }
            apply_action(&user, id, action).await?;
        }
        _ => return Ok(failure("Action tidak dikenali")),
    }
    let message = match action {
        "create" => Some("Konsumsi berhasil dicatat!"),
        "update" => Some("Konsumsi berhasil diperbarui!"),
        _ => None,
    };
    Ok(Json(serde_json::json!({ "success": true, "message": message })).into_response())
}

async fn has_status(id: i32, statuses: &[&str]) -> laravel::Result<bool> {
    let row = db::query!("SELECT status FROM restaurant_consumptions WHERE id = {id}")
        .select_one()
        .await?;
    let Some(row) = row else { return Ok(false) };
    let status: String = row.try_get("status")?;
    Ok(statuses.contains(&status.as_str()))
}

pub async fn bulk_action(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<BulkConsumptionAction>,
) -> laravel::Result<Redirect> {
    if !can_manage(&user) || (form.action == "delete" && !is_director(&user)) {
        laravel::abort!(403);
    }
    let ids = format!(
        "[{}]",
        form.ids.iter().map(i32::to_string).collect::<Vec<_>>().join(",")
    );
    let actor = user.id as i32;
    if form.action == "paid" {
        db::query!(
            r#"UPDATE restaurant_consumptions SET status = 'paid', paid_by = {actor},
            paid_at = CURRENT_TIMESTAMP WHERE id IN (SELECT jsonb_array_elements_text({ids}::jsonb)::integer) AND status IN ('pending', 'approved')"#
        )
        .statement()
        .await?;
    } else {
        let rows = db::query!(r#"DELETE FROM restaurant_consumptions WHERE id IN (SELECT jsonb_array_elements_text({ids}::jsonb)::integer) RETURNING ktp_file"#)
            .select()
            .await?;
        for row in rows {
            let path: Option<String> = row.try_get("ktp_file")?;
            remove_local(path.as_deref()).await?;
        }
    }
    Ok(Redirect::to("/dashboard/restaurant-consumptions").with("status", "Konsumsi terpilih berhasil diperbarui."))
}

pub async fn file(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
) -> laravel::Result<FileResponse> {
    let row = db::query!(r#"SELECT ktp_file, created_by FROM restaurant_consumptions WHERE id = {id}"#)
        .select_one()
        .await?
        .or_abort(404)?;
    let creator: i32 = row.try_get("created_by")?;
    if creator != user.id as i32 && !can_manage(&user) {
        laravel::abort!(403);
    }
    let path: Option<String> = row.try_get("ktp_file")?;
    let path = path
        .filter(|p| (p.starts_with("restaurant-ktp/") || p.starts_with("storage/restaurant_ktp/")) && !p.contains(".."))
        .or_abort(404)?;
    storage::response(&path)
}

async fn editable_path(id: i32, user: &UserRh) -> laravel::Result<Option<String>> {
    let row = db::query!(r#"SELECT ktp_file, status FROM restaurant_consumptions WHERE id = {id}"#)
        .select_one()
        .await?
        .or_abort(404)?;
    let status: String = row.try_get("status")?;
    if !can_edit(user).await? || !matches!(status.as_str(), "pending" | "approved") {
        laravel::abort!(403);
    }
    Ok(row.try_get("ktp_file")?)
}

async fn ensure_restaurant(id: i32) -> laravel::Result<()> {
    if db::query!(r#"SELECT id FROM restaurant_settings WHERE id = {id} AND is_active = 1"#)
        .select_one()
        .await?
        .is_none()
    {
        invalid!(restaurant_id => "Restoran tidak tersedia.");
    }
    Ok(())
}

async fn remove_local(path: Option<&str>) -> laravel::Result<()> {
    if let Some(path) = path.filter(|p| p.starts_with("restaurant-ktp/") && !p.contains("..")) {
        storage::disk("local")?.delete(path).await?;
    }
    Ok(())
}

fn validate_time(time: &str) -> laravel::Result<()> {
    if time.parse::<laravel::time::civil::Time>().is_err() {
        invalid!(delivery_time => "Jam pengiriman tidak valid.");
    }
    Ok(())
}

fn can_manage(user: &UserRh) -> bool {
    let role = user.role.trim().to_lowercase();
    !role.is_empty() && !matches!(role.as_str(), "staff" | "manager")
}

fn is_director(user: &UserRh) -> bool {
    matches!(user.role.trim().to_lowercase().as_str(), "vice director" | "director")
}

async fn can_edit(user: &UserRh) -> laravel::Result<bool> {
    if is_director(user) {
        return Ok(true);
    }
    let role = normalize_role(&user.role);
    if !matches!(
        role.as_str(),
        "probation manager" | "assisten manager" | "lead manager" | "head manager"
    ) {
        return Ok(false);
    }
    let id = user.id as i32;
    let row = db::query!("SELECT COALESCE(division, '') AS division FROM user_rh WHERE id = {id}")
        .select_one()
        .await?
        .or_abort(404)?;
    let division: String = row.try_get("division")?;
    Ok(normalize_division(&division) == "general affair")
}

#[cfg(test)]
mod export_tests {
    use super::{Consumption, NaiveDate, consumption_workbook, period_bounds};
    use std::io::{Cursor, Read};

    #[test]
    fn periods_follow_calendar_weeks_and_months() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();
        for (range, start, end) in [
            ("week1", "2026-11-23", "2026-11-29"),
            ("week4", "2026-12-14", "2026-12-20"),
            ("month1", "2026-12-01", "2026-12-31"),
            ("last7", "2026-12-13", "2026-12-19"),
        ] {
            let bounds = period_bounds(range, None, None, today).unwrap();
            assert_eq!((bounds.0.to_string(), bounds.1.to_string()), (start.into(), end.into()));
        }
        assert!(period_bounds("custom", Some("2026-12-20"), Some("2026-12-01"), today).is_err());
    }

    #[test]
    fn workbook_includes_status_and_totals() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();
        let rows = [Consumption {
            id: 1,
            code: "CONS-QA".into(),
            restaurant_id: 1,
            restaurant: "QA Restaurant".into(),
            recipient: "QA Recipient".into(),
            recipient_id: 1,
            date: date.to_string(),
            time: "10:30".into(),
            packets: 3,
            price: "400".into(),
            subtotal: "1200".into(),
            tax: "60".into(),
            tax_percentage: "5".into(),
            total: "1260".into(),
            notes: None,
            status: "paid".into(),
            paid_by_name: None,
            paid_at: None,
            created_at: String::new(),
            has_local_file: false,
            has_legacy_file: false,
            can_edit: false,
        }];
        let bytes = consumption_workbook(&rows, date, date).unwrap();
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut strings = String::new();
        archive
            .by_name("xl/sharedStrings.xml")
            .unwrap()
            .read_to_string(&mut strings)
            .unwrap();
        for expected in ["LAPORAN KONSUMSI RESTORAN", "Sabtu", "GRAND TOTAL", "Pajak (%)", "PAID"] {
            assert!(strings.contains(expected), "missing {expected}");
        }
        let mut styles = String::new();
        archive
            .by_name("xl/styles.xml")
            .unwrap()
            .read_to_string(&mut styles)
            .unwrap();
        assert!(styles.contains("FFD1FAE5"));
        let mut sheet = String::new();
        archive
            .by_name("xl/worksheets/sheet1.xml")
            .unwrap()
            .read_to_string(&mut sheet)
            .unwrap();
        assert!(sheet.contains("<v>1260</v>"));
    }
}

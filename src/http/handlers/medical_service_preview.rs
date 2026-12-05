use laravel::db::{self, col};
use laravel::prelude::*;
use serde::Serialize;

use crate::http::handlers::auth;
use crate::models::User;

#[laravel::input]
struct PreviewInput {
    service_type: Option<String>,
    service_detail: Option<String>,
    operasi_tingkat: Option<String>,
    qty: Option<i64>,
    is_gunshot: Option<String>,
    meds: Option<Vec<String>>,
}

#[laravel::input]
struct StoreInput {
    service_type: Option<String>,
    service_detail: Option<String>,
    operasi_tingkat: Option<String>,
    qty: Option<i64>,
    is_gunshot: Option<String>,
    meds: Option<Vec<String>>,
    dpjp_name: Option<String>,
    team_names: Option<Vec<String>>,
    patient_name: Option<String>,
    location: Option<String>,
    payment_type: Option<String>,
}

#[laravel::input]
struct DeleteMedicalServicesInput {
    #[serde(default)]
    ids: Vec<i64>,
}

#[laravel::query]
pub struct MedicalServiceSummaryQuery {
    range: Option<String>,
    from: Option<String>,
    to: Option<String>,
    page: Option<u32>,
}

#[derive(laravel::db::FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
struct MedicalServiceSale {
    id: i64,
    created_at: String,
    service_type: String,
    service_detail: String,
    patient_name: Option<String>,
    payment_type: Option<String>,
    total: i64,
}

#[derive(laravel::db::FromRow, Serialize)]
struct MedicalServiceRecap {
    bandage: i64,
    p3k: i64,
    gauze: i64,
    iodine: i64,
    syringe: i64,
    billing: i64,
    cash: i64,
    total: i64,
    record_count: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MedicalServiceSummaryResponse {
    range: String,
    from: String,
    to: String,
    recap: MedicalServiceRecap,
    sales: Vec<MedicalServiceSale>,
    page: u32,
    per_page: u32,
    page_count: u32,
    total_count: i64,
}

#[derive(laravel::db::FromRow)]
struct Regulation {
    price_type: String,
    price_min: i64,
    price_max: i64,
}

#[derive(Serialize)]
struct PreviewResponse {
    success: bool,
    total: i64,
    breakdown: PriceBreakdown,
}

#[derive(Serialize)]
struct PriceBreakdown {
    base_price: i64,
    medicine: MedicineBreakdown,
}

#[derive(Serialize)]
struct MedicineBreakdown {
    count: usize,
    per_item: i64,
    #[serde(rename = "type")]
    medicine_type: &'static str,
    subtotal: i64,
}

pub async fn preview(Authenticated(user): Authenticated<User>, request: Request) -> Response {
    if user.id <= 0 {
        return error_response("Unauthorized", 401);
    }
    let input: PreviewInput = match request.parse() {
        Ok(input) => input,
        Err(_) => return error_response("Data perhitungan tidak valid", 422),
    };

    match calculate(input).await {
        Ok(result) => Json(result)
            .into_response()
            .with_header("cache-control", "private, no-store, max-age=0"),
        Err((message, status)) => error_response(message, status),
    }
}

macro_rules! insert_sale {
    ($tx:ident, $service_type:expr, $detail:expr, $level:expr, $patient:expr, $location:expr, $qty:expr, $payment:expr, $price:expr, $total:expr, $medic:expr, $position:expr, $usage:expr, $unit:expr $(,)?) => {{
        let service_type = $service_type;
        let detail = $detail;
        let level_value = $level;
        let level = if level_value.is_empty() { None } else { Some(level_value) };
        let patient_value = $patient;
        let patient = if patient_value.is_empty() { None } else { Some(patient_value) };
        let location = $location;
        let qty = $qty;
        let payment = $payment;
        let price = $price;
        let total = $total;
        let medic = $medic;
        let position = $position;
        let usage_value = $usage;
        let usage = if usage_value.is_empty() { None } else { Some(usage_value) };
        let unit_value = $unit;
        let unit = if unit_value.is_empty() { None } else { Some(unit_value) };
        laravel::db::query!($tx, "INSERT INTO ems_sales (service_type, service_detail, operasi_tingkat, patient_name, location, qty, payment_type, price, total, medic_name, medic_jabatan, medicine_usage, unit_code) VALUES ({service_type}, {detail}, {level}, {patient}, {location}, {qty}, {payment}, {price}, {total}, {medic}, {position}, {usage}, {unit})")
            .insert().await
    }};
}

pub async fn store(Authenticated(user): Authenticated<User>, session: Session, request: Request) -> Response {
    if user.id <= 0 {
        return error_response("Unauthorized", 401);
    }
    match auth::user_is_on_cuti(user.id).await {
        Ok(true) => return error_response("Pengguna yang sedang cuti tidak dapat memasukkan layanan", 403),
        Ok(false) => {}
        Err(_) => {
            tracing::error!("Medical service leave-status check failed; details redacted");
            return error_response("Status pengguna sementara tidak dapat diperiksa", 503);
        }
    }
    let input: StoreInput = match request.parse() {
        Ok(input) => input,
        Err(_) => return error_response("Data layanan tidak valid", 422),
    };
    let service_type = input.service_type.as_deref().unwrap_or_default();
    let service_detail = input.service_detail.as_deref().unwrap_or_default();
    if !matches!(
        service_type,
        "Pingsan" | "Treatment" | "Surat" | "Operasi" | "Rawat Inap" | "Kematian" | "Plastik"
    ) {
        return error_response("Jenis layanan tidak valid", 422);
    }
    if service_type != "Plastik" && !valid_detail(service_type, service_detail) {
        return error_response("Detail layanan tidak valid", 422);
    }
    let allowed_medicine_areas = [
        "Head",
        "Body",
        "Left Arm",
        "Right Arm",
        "Left Leg",
        "Right Leg",
        "Left Foot",
        "Right Foot",
    ];
    if let Some(meds) = input.meds.as_ref() {
        let unique = meds.iter().collect::<std::collections::HashSet<_>>();
        if !matches!(service_type, "Pingsan" | "Treatment")
            || meds.len() > allowed_medicine_areas.len()
            || meds.iter().any(|area| !allowed_medicine_areas.contains(&area.as_str()))
            || unique.len() != meds.len()
        {
            return error_response("Pilihan obat tidak valid", 422);
        }
    }
    let dpjp = input.dpjp_name.as_deref().unwrap_or_default().trim();
    if service_type == "Operasi" && dpjp.is_empty() {
        return error_response("DPJP wajib dipilih", 422);
    }
    let qty = input.qty.unwrap_or(1).max(1);
    if qty > 365 {
        return error_response("Jumlah hari rawat inap tidak valid", 422);
    }
    let detail_owned = if service_type == "Plastik" {
        "Operasi Plastik".to_owned()
    } else {
        service_detail.to_owned()
    };
    let price = if service_type == "Plastik" {
        10_140
    } else {
        let preview = PreviewInput {
            service_type: input.service_type.clone(),
            service_detail: input.service_detail.clone(),
            operasi_tingkat: input.operasi_tingkat.clone(),
            qty: Some(qty),
            is_gunshot: input.is_gunshot.clone(),
            meds: input.meds.clone(),
        };
        match calculate(preview).await {
            Ok(result) if result.total > 0 => result.total,
            Ok(_) => return error_response("Total biaya belum dihitung", 422),
            Err((message, status)) => return error_response(message, status),
        }
    };
    let patient_name = input.patient_name.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if patient_name.is_some_and(|s| s.chars().count() > 100) {
        return error_response("Nama pasien terlalu panjang", 422);
    }
    let location = if service_type == "Plastik" {
        "4017"
    } else {
        input.location.as_deref().filter(|s| !s.is_empty()).unwrap_or("4017")
    };
    if location.chars().count() > 10 {
        return error_response("Lokasi tidak valid", 422);
    }
    let payment = input.payment_type.as_deref().filter(|s| !s.is_empty()).unwrap_or(
        if matches!(service_type, "Operasi" | "Rawat Inap") {
            "billing"
        } else {
            "cash"
        },
    );
    if !matches!(payment, "cash" | "billing") {
        return error_response("Metode pembayaran tidak valid", 422);
    }
    let medicine_usage = medicine_usage(
        service_type,
        input.is_gunshot.as_deref() == Some("1"),
        input.meds.as_deref(),
    );
    let medic_name = user.full_name.trim();
    let medic_position = position_label(user.position.as_deref().unwrap_or_default());
    let patient = patient_name.unwrap_or("");
    let operation_level = input.operasi_tingkat.as_deref().unwrap_or("");
    let unit = effective_unit(&user, &session);
    let teams = input
        .team_names
        .unwrap_or_default()
        .into_iter()
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .collect::<Vec<_>>();
    if teams.len() > 20 || teams.iter().any(|name| name.chars().count() > 100) {
        return error_response("Daftar tim operasi tidak valid", 422);
    }
    let inserted = laravel::db::transaction(async |tx| {
        if service_type == "Operasi" {
            let billing = price / 2;
            let cash = price - billing;
            let doctor_share = cash / 2;
            let team_pool = cash - doctor_share;
            let per_team = if teams.is_empty() {
                0
            } else {
                team_pool / teams.len() as i64
            };
            insert_sale!(
                tx,
                "Operasi",
                &detail_owned,
                operation_level,
                patient,
                location,
                1,
                "billing",
                billing,
                billing,
                dpjp,
                "DPJP",
                "Billing Operasi",
                unit,
            )?;
            insert_sale!(
                tx,
                "Operasi",
                &detail_owned,
                operation_level,
                patient,
                location,
                1,
                "cash",
                doctor_share,
                doctor_share,
                dpjp,
                "DPJP",
                "Jasa Dokter Operasi",
                unit,
            )?;
            for name in &teams {
                insert_sale!(
                    tx,
                    "Operasi",
                    &detail_owned,
                    operation_level,
                    patient,
                    location,
                    1,
                    "cash",
                    per_team,
                    per_team,
                    name,
                    "Tim Operasi",
                    "Jasa Tim Operasi",
                    unit,
                )?;
            }
        } else if service_type == "Plastik" {
            insert_sale!(
                tx,
                "Plastik",
                &detail_owned,
                "",
                patient,
                "4017",
                1,
                "cash",
                price,
                price,
                medic_name,
                medic_position.as_str(),
                "",
                unit,
            )?;
            insert_sale!(
                tx,
                "Plastik",
                &detail_owned,
                "",
                patient,
                "4017",
                1,
                "billing",
                price,
                price,
                medic_name,
                medic_position.as_str(),
                "",
                unit,
            )?;
        } else {
            insert_sale!(
                tx,
                service_type,
                &detail_owned,
                operation_level,
                patient,
                location,
                qty,
                payment,
                price,
                price,
                medic_name,
                medic_position.as_str(),
                &medicine_usage,
                unit,
            )?;
        }
        Ok::<(), laravel::Error>(())
    })
    .await;
    if inserted.is_err() {
        tracing::error!("Medical service transaction failed; details redacted");
        return error_response("Layanan gagal disimpan", 500);
    }
    let response_total = if service_type == "Plastik" { price * 2 } else { price };
    Json(serde_json::json!({"success": true, "message": "Data berhasil disimpan", "total": response_total}))
        .into_response()
        .with_header("cache-control", "private, no-store, max-age=0")
}

pub async fn summary(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<MedicalServiceSummaryQuery>,
) -> Response {
    if user.id <= 0 {
        return error_response("Unauthorized", 401);
    }
    match auth::user_is_on_cuti(user.id).await {
        Ok(true) => return error_response("Akses data layanan ditutup selama masa cuti", 403),
        Ok(false) => {}
        Err(_) => {
            tracing::error!("Medical service leave-status check failed; details redacted");
            return error_response("Status pengguna sementara tidak dapat diperiksa", 503);
        }
    }
    let date_range = match service_date_range(&query) {
        Ok(range) => range,
        Err(message) => return error_response(message, 422),
    };
    let medic = user.full_name;
    let page = query.page.unwrap_or(1).clamp(1, 10_000);
    let offset = i64::from(page - 1) * 100;
    let recap = laravel::db::query!(
        "SELECT COALESCE(SUM(CASE WHEN LOWER(COALESCE(medicine_usage, '')) LIKE '%bandage%' THEN 1 ELSE 0 END), 0) AS bandage, COALESCE(SUM(CASE WHEN LOWER(COALESCE(medicine_usage, '')) LIKE '%p3k%' THEN 1 ELSE 0 END), 0) AS p3k, COALESCE(SUM(CASE WHEN LOWER(COALESCE(medicine_usage, '')) LIKE '%gauze%' THEN 1 ELSE 0 END), 0) AS gauze, COALESCE(SUM(CASE WHEN LOWER(COALESCE(medicine_usage, '')) LIKE '%iodine%' THEN 1 ELSE 0 END), 0) AS iodine, COALESCE(SUM(CASE WHEN LOWER(COALESCE(medicine_usage, '')) LIKE '%syringe%' THEN 1 ELSE 0 END), 0) AS syringe, COALESCE(SUM(CASE WHEN payment_type = 'billing' THEN total ELSE 0 END), 0) AS billing, COALESCE(SUM(CASE WHEN payment_type = 'cash' THEN total ELSE 0 END), 0) AS cash, COALESCE(SUM(total), 0) AS total, COUNT(*) AS record_count FROM ems_sales WHERE medic_name = {medic} AND created_at BETWEEN {date_range.start} AND {date_range.end}"
    )
    .select_one_as::<MedicalServiceRecap>()
    .await;
    let recap = match recap {
        Ok(Some(recap)) => recap,
        Ok(None) => MedicalServiceRecap {
            bandage: 0,
            p3k: 0,
            gauze: 0,
            iodine: 0,
            syringe: 0,
            billing: 0,
            cash: 0,
            total: 0,
            record_count: 0,
        },
        Err(_) => {
            tracing::error!("Medical service recap query failed; details redacted");
            return error_response("Rekap layanan sementara tidak dapat dimuat", 503);
        }
    };
    let count = recap.record_count;
    let rows = laravel::db::query!(
        "SELECT id, DATE_FORMAT(created_at, '%Y-%m-%d %H:%i:%s') AS created_at, service_type, service_detail, patient_name, payment_type, total FROM ems_sales WHERE medic_name = {medic} AND created_at BETWEEN {date_range.start} AND {date_range.end} ORDER BY created_at DESC, id DESC LIMIT 100 OFFSET {offset}"
    )
    .select_as::<MedicalServiceSale>()
    .await;
    let sales = match rows {
        Ok(sales) => sales,
        Err(_) => {
            tracing::error!("Medical service record query failed; details redacted");
            return error_response("Riwayat layanan sementara tidak dapat dimuat", 503);
        }
    };
    let page_count = u32::try_from((count + 99) / 100).unwrap_or(u32::MAX).max(1);
    Json(MedicalServiceSummaryResponse {
        range: date_range.range,
        from: date_range.from,
        to: date_range.to,
        recap,
        sales,
        page,
        per_page: 100,
        page_count,
        total_count: count,
    })
    .into_response()
    .with_header("cache-control", "private, no-store, max-age=0")
}

pub async fn destroy(Authenticated(user): Authenticated<User>, request: Request) -> Response {
    if user.id <= 0 {
        return error_response("Unauthorized", 401);
    }
    match auth::user_is_on_cuti(user.id).await {
        Ok(true) => return error_response("Akses penghapusan layanan ditutup selama masa cuti", 403),
        Ok(false) => {}
        Err(_) => {
            tracing::error!("Medical service leave-status check failed; details redacted");
            return error_response("Status pengguna sementara tidak dapat diperiksa", 503);
        }
    }
    let input: DeleteMedicalServicesInput = match request.parse() {
        Ok(input) => input,
        Err(_) => return error_response("Pilihan transaksi tidak valid", 422),
    };
    if !valid_service_delete_ids(&input.ids) {
        return error_response("Pilih 1 sampai 100 transaksi valid untuk dihapus", 422);
    }
    match delete_selected_services(&user, &input.ids).await {
        Ok(0) => error_response("Tidak ada transaksi milik Anda yang dapat dihapus", 404),
        Ok(deleted) => Json(serde_json::json!({
            "success": true,
            "deleted": deleted,
            "message": format!("{deleted} data berhasil dihapus"),
        }))
        .into_response()
        .with_header("cache-control", "private, no-store, max-age=0"),
        Err(_) => {
            tracing::error!("Medical service delete failed; details redacted");
            error_response("Transaksi layanan sementara tidak dapat dihapus", 503)
        }
    }
}

pub async fn destroy_legacy(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Redirect> {
    let back = "/dashboard/ems_services.php";
    if user.id <= 0 {
        return Ok(Redirect::to("/login"));
    }
    match auth::user_is_on_cuti(user.id).await {
        Ok(true) => return Ok(Redirect::to("/dashboard/pengajuan_cuti_resign.php")),
        Ok(false) => {}
        Err(_) => {
            tracing::error!("Medical service leave-status check failed; details redacted");
            return Ok(Redirect::to(back).with("error", "Status pengguna sementara tidak dapat diperiksa."));
        }
    }
    let input: DeleteMedicalServicesInput = match request.parse() {
        Ok(input) => input,
        Err(_) => return Ok(Redirect::to(back).with("error", "Pilihan transaksi tidak valid.")),
    };
    if !valid_service_delete_ids(&input.ids) {
        return Ok(Redirect::to(back).with("error", "Pilih 1 sampai 100 transaksi valid untuk dihapus."));
    }
    match delete_selected_services(&user, &input.ids).await {
        Ok(0) => Ok(Redirect::to(back).with("error", "Tidak ada transaksi milik Anda yang dapat dihapus.")),
        Ok(deleted) => Ok(Redirect::to(back).with("status", format!("{deleted} data berhasil dihapus."))),
        Err(_) => {
            tracing::error!("Medical service delete failed; details redacted");
            Ok(Redirect::to(back).with("error", "Transaksi layanan sementara tidak dapat dihapus."))
        }
    }
}

fn valid_service_delete_ids(ids: &[i64]) -> bool {
    !ids.is_empty()
        && ids.len() <= 100
        && ids.iter().all(|id| *id > 0)
        && ids.iter().collect::<std::collections::HashSet<_>>().len() == ids.len()
}

async fn delete_selected_services(user: &User, ids: &[i64]) -> laravel::Result<u64> {
    let owner = user.full_name.as_str();
    db::table("ems_sales")
        .filter(col("id").is_in(ids) & col("medic_name").eq(owner))
        .delete()
        .await
}

struct ServiceDateRange {
    range: String,
    from: String,
    to: String,
    start: String,
    end: String,
}

fn service_date_range(query: &MedicalServiceSummaryQuery) -> Result<ServiceDateRange, &'static str> {
    service_date_range_on(query, jakarta_today())
}

fn service_date_range_on(
    query: &MedicalServiceSummaryQuery,
    today: time::Date,
) -> Result<ServiceDateRange, &'static str> {
    let range = query
        .range
        .as_deref()
        .filter(|value| !value.is_empty())
        .unwrap_or("week4");
    let (start, end) = match range {
        "today" => (today, today),
        "yesterday" => {
            let day = today - time::Duration::days(1);
            (day, day)
        }
        "last7" => (today - time::Duration::days(6), today),
        "week1" | "week2" | "week3" | "week4" => {
            let monday = today - time::Duration::days(i64::from(today.weekday().number_from_monday() - 1));
            let weeks_ago = match range {
                "week1" => 3,
                "week2" => 2,
                "week3" => 1,
                _ => 0,
            };
            let start = monday - time::Duration::days(7 * weeks_ago);
            (start, start + time::Duration::days(6))
        }
        "month1" => {
            let first = time::Date::from_calendar_date(today.year(), today.month(), 1)
                .map_err(|_| "Rentang tanggal tidak valid")?;
            let (year, month) = if today.month() == time::Month::December {
                (today.year() + 1, time::Month::January)
            } else {
                (today.year(), today.month().next())
            };
            let next_first =
                time::Date::from_calendar_date(year, month, 1).map_err(|_| "Rentang tanggal tidak valid")?;
            (first, next_first - time::Duration::days(1))
        }
        "custom" => match (query.from.as_deref(), query.to.as_deref()) {
            (Some(from), Some(to)) if !from.is_empty() && !to.is_empty() => {
                let start = parse_service_date(from).ok_or("Rentang tanggal tidak valid")?;
                let end = parse_service_date(to).ok_or("Rentang tanggal tidak valid")?;
                if start > end {
                    return Err("Tanggal awal harus sebelum tanggal akhir");
                }
                (start, end)
            }
            _ => {
                let monday = today - time::Duration::days(i64::from(today.weekday().number_from_monday() - 1));
                (monday, monday + time::Duration::days(6))
            }
        },
        _ => return Err("Rentang tanggal tidak valid"),
    };
    let from = format_service_date(start);
    let to = format_service_date(end);
    Ok(ServiceDateRange {
        range: range.to_owned(),
        start: format!("{from} 00:00:00"),
        end: format!("{to} 23:59:59"),
        from,
        to,
    })
}

fn parse_service_date(value: &str) -> Option<time::Date> {
    let format = time::format_description::parse_borrowed::<1>("[year]-[month]-[day]").ok()?;
    let date = time::Date::parse(value, &format).ok()?;
    (date.format(&format).ok()?.as_str() == value).then_some(date)
}

fn format_service_date(date: time::Date) -> String {
    date.format(&time::format_description::parse_borrowed::<1>("[year]-[month]-[day]").expect("fixed date format"))
        .unwrap_or_default()
}

fn jakarta_today() -> time::Date {
    let value = laravel::now()
        .in_tz("Asia/Jakarta")
        .map(|now| now.format("%Y-%m-%d"))
        .unwrap_or_else(|_| laravel::now().format("%Y-%m-%d"));
    parse_service_date(&value).expect("framework date is valid")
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

fn position_label(value: &str) -> String {
    match auth::normalize_position(Some(value)).as_str() {
        "trainee" => "Trainee".to_owned(),
        "paramedic" => "Paramedic".to_owned(),
        "co_asst" => "Co. Asst".to_owned(),
        "general_practitioner" => "Dokter Umum".to_owned(),
        "specialist" => "Dokter Spesialis".to_owned(),
        "" => "-".to_owned(),
        _ => value.to_owned(),
    }
}

fn valid_detail(service_type: &str, detail: &str) -> bool {
    match service_type {
        "Pingsan" => matches!(detail, "RS" | "Paleto" | "Gunung/Laut" | "Zona Perang" | "UFC"),
        "Treatment" => matches!(detail, "RS" | "Luar"),
        "Surat" => matches!(detail, "Kesehatan" | "Psikologi" | "Psychology"),
        "Operasi" => matches!(detail, "Besar" | "Kecil"),
        "Rawat Inap" => matches!(detail, "Reguler" | "VIP"),
        "Kematian" => matches!(detail, "Pemakaman" | "Kremasi"),
        _ => false,
    }
}

fn medicine_usage(service_type: &str, gunshot: bool, meds: Option<&[String]>) -> String {
    let mut usage = match service_type {
        "Treatment" => format!("Bandage 1 pcs{}", if gunshot { " (Luka Tembak)" } else { "" }),
        "Pingsan" => format!(
            "P3K{}{}",
            if meds.is_some_and(|items| !items.is_empty()) {
                " + Obat"
            } else {
                ""
            },
            if gunshot { " (Luka Tembak)" } else { "" }
        ),
        _ => String::new(),
    };
    let valid = [
        "Head",
        "Body",
        "Left Arm",
        "Right Arm",
        "Left Leg",
        "Right Leg",
        "Left Foot",
        "Right Foot",
    ];
    let names = meds
        .unwrap_or_default()
        .iter()
        .filter(|area| valid.contains(&area.as_str()))
        .map(|area| {
            let drug = match area.as_str() {
                "Head" | "Body" => "Gauze",
                "Left Arm" | "Right Arm" => "Iodine",
                _ => "Syringe",
            };
            format!("{area} ({drug})")
        })
        .collect::<Vec<_>>();
    if !names.is_empty() {
        if !usage.is_empty() {
            usage.push_str(", ");
        }
        usage.push_str(&names.join(", "));
        if gunshot {
            usage.push_str(" [Peluru]");
        }
    }
    usage
}

async fn calculate(input: PreviewInput) -> Result<PreviewResponse, (&'static str, u16)> {
    let gunshot = input.is_gunshot.as_deref() == Some("1");
    let medicine_count = input.meds.as_ref().map_or(0, Vec::len);
    let service_type = input.service_type.as_deref().unwrap_or_default();
    let service_detail = input.service_detail.as_deref().unwrap_or_default();
    let mut base_price = 0_i64;
    let mut medicine_price = 0_i64;

    let total = match service_type {
        "Pingsan" => {
            let code = match service_detail {
                "RS" => "PP_RS",
                "Paleto" => "PP_PALETO",
                "Gunung/Laut" => "PP_GUNUNG",
                "Zona Perang" => "PP_PERANG",
                "UFC" => "PP_UFC",
                _ => return Err(("Regulasi tidak ditemukan", 422)),
            };
            base_price = regulation_price(code).await?;
            medicine_price = regulation_price(if gunshot { "BLEEDING_PELURU" } else { "BLEEDING_OBAT" }).await?;
            base_price
                .checked_add(
                    medicine_price
                        .checked_mul(medicine_count as i64)
                        .ok_or(("Harga di luar batas", 422))?,
                )
                .ok_or(("Harga di luar batas", 422))?
        }
        "Treatment" => {
            base_price = regulation_price(if service_detail == "RS" { "TR_RS" } else { "TR_LUAR" }).await?;
            medicine_price = regulation_price(if gunshot { "BLEEDING_PELURU" } else { "BLEEDING_OBAT" }).await?;
            base_price
                .checked_add(
                    medicine_price
                        .checked_mul(medicine_count as i64)
                        .ok_or(("Harga di luar batas", 422))?,
                )
                .ok_or(("Harga di luar batas", 422))?
        }
        "Surat" => {
            base_price = regulation_price(if service_detail == "Kesehatan" {
                "SK_KES"
            } else {
                "SK_PSI"
            })
            .await?;
            base_price
        }
        "Operasi" => {
            let level = input
                .operasi_tingkat
                .as_deref()
                .filter(|value| !value.is_empty())
                .ok_or(("Tingkat operasi wajib dipilih", 422))?;
            let code = if service_detail == "Besar" {
                "OP_BESAR"
            } else {
                "OP_KECIL"
            };
            let regulation = find_regulation(code).await?;
            let Some(regulation) = regulation else {
                return Err(("Regulasi operasi tidak ditemukan", 422));
            };
            base_price = operation_price(&regulation, level)?;
            base_price
        }
        "Rawat Inap" => {
            let per_day = regulation_price(if service_detail == "Reguler" {
                "RI_REG"
            } else {
                "RI_VIP"
            })
            .await?;
            per_day
                .checked_mul(input.qty.unwrap_or(1).max(1))
                .ok_or(("Harga di luar batas", 422))?
        }
        "Kematian" => {
            base_price = regulation_price(if service_detail == "Pemakaman" {
                "PEMAKAMAN"
            } else {
                "KREMASI"
            })
            .await?;
            base_price
        }
        "Plastik" => {
            base_price = 20_280;
            base_price
        }
        _ => 0,
    };

    let medicine_subtotal = medicine_price
        .checked_mul(medicine_count as i64)
        .ok_or(("Harga di luar batas", 422))?;
    Ok(PreviewResponse {
        success: true,
        total,
        breakdown: PriceBreakdown {
            base_price,
            medicine: MedicineBreakdown {
                count: medicine_count,
                per_item: medicine_price,
                medicine_type: if gunshot { "PELURU" } else { "NORMAL" },
                subtotal: medicine_subtotal,
            },
        },
    })
}

async fn regulation_price(code: &str) -> Result<i64, (&'static str, u16)> {
    let regulation = find_regulation(code).await?;
    let Some(regulation) = regulation else {
        return Err(("Regulasi tidak ditemukan", 422));
    };
    if regulation.price_type == "RANGE" {
        return random_inclusive(regulation.price_min, regulation.price_max)
            .ok_or(("Rentang harga regulasi tidak valid", 422));
    }
    Ok(regulation.price_min)
}

async fn find_regulation(code: &str) -> Result<Option<Regulation>, (&'static str, u16)> {
    laravel::db::query!(
        "SELECT price_type, price_min, price_max FROM medical_regulations WHERE code = {code} AND is_active = 1 LIMIT 1"
    )
    .select_one_as::<Regulation>()
    .await
    .map_err(|error| {
        tracing::error!(error = %error, "Medical service price lookup failed; details redacted");
        ("Harga layanan sementara tidak tersedia", 503)
    })
}

fn operation_price(regulation: &Regulation, level: &str) -> Result<i64, (&'static str, u16)> {
    let min = regulation.price_min;
    let max = regulation.price_max;
    let difference = max
        .checked_sub(min)
        .filter(|value| *value >= 0)
        .ok_or(("Rentang harga regulasi tidak valid", 422))?;
    let step = difference / 3;
    let (low, high) = match level {
        "Ringan" => (min, min.checked_add(step).ok_or(("Harga di luar batas", 422))?),
        "Sedang" => (
            min.checked_add(step)
                .and_then(|value| value.checked_add(1))
                .ok_or(("Harga di luar batas", 422))?,
            min.checked_add(step.checked_mul(2).ok_or(("Harga di luar batas", 422))?)
                .ok_or(("Harga di luar batas", 422))?,
        ),
        "Berat" => (
            min.checked_add(step.checked_mul(2).ok_or(("Harga di luar batas", 422))?)
                .and_then(|value| value.checked_add(1))
                .ok_or(("Harga di luar batas", 422))?,
            max,
        ),
        _ => return Err(("Tingkat operasi tidak valid", 422)),
    };
    random_inclusive(low, high).ok_or(("Rentang harga regulasi tidak valid", 422))
}

fn random_inclusive(min: i64, max: i64) -> Option<i64> {
    if max < min {
        return None;
    }
    let width: u64 = (max as i128 - min as i128 + 1).try_into().ok()?;
    let threshold = width.wrapping_neg() % width;
    loop {
        let mut bytes = [0_u8; 8];
        getrandom::fill(&mut bytes).ok()?;
        let sample = u64::from_ne_bytes(bytes);
        if sample >= threshold {
            return (min as i128 + (sample % width) as i128).try_into().ok();
        }
    }
}

fn error_response(message: &str, status: u16) -> Response {
    Json(serde_json::json!({"success": false, "message": message}))
        .into_response()
        .with_status(status)
        .with_header("cache-control", "private, no-store, max-age=0")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operation_bands_match_legacy_thirds() {
        let regulation = Regulation {
            price_type: "RANGE".into(),
            price_min: 10,
            price_max: 40,
        };
        let light = operation_price(&regulation, "Ringan").unwrap();
        let medium = operation_price(&regulation, "Sedang").unwrap();
        let severe = operation_price(&regulation, "Berat").unwrap();
        assert!((10..=20).contains(&light));
        assert!((21..=30).contains(&medium));
        assert!((31..=40).contains(&severe));
        assert_eq!(
            operation_price(&regulation, "invalid").unwrap_err().0,
            "Tingkat operasi tidak valid"
        );
    }

    #[test]
    fn inclusive_random_range_handles_single_value_and_invalid_bounds() {
        for _ in 0..10 {
            assert_eq!(random_inclusive(7, 7), Some(7));
        }
        assert_eq!(random_inclusive(2, 1), None);
    }

    #[test]
    fn service_detail_allowlist_matches_legacy_form_options() {
        assert!(valid_detail("Pingsan", "Gunung/Laut"));
        assert!(valid_detail("Treatment", "Luar"));
        assert!(valid_detail("Surat", "Psikologi"));
        assert!(valid_detail("Operasi", "Besar"));
        assert!(valid_detail("Rawat Inap", "VIP"));
        assert!(valid_detail("Kematian", "Pemakaman"));
        assert!(!valid_detail("Surat", "Unlisted"));
    }

    #[test]
    fn legacy_position_labels_and_medicine_usage_are_preserved() {
        assert_eq!(position_label("general_practitioner"), "Dokter Umum");
        assert_eq!(position_label("co_asst"), "Co. Asst");
        let meds = vec!["Head".to_owned(), "Left Arm".to_owned()];
        assert_eq!(
            medicine_usage("Pingsan", true, Some(&meds)),
            "P3K + Obat (Luka Tembak), Head (Gauze), Left Arm (Iodine) [Peluru]"
        );
        assert_eq!(medicine_usage("Treatment", false, None), "Bandage 1 pcs");
    }

    #[test]
    fn medical_service_date_ranges_match_legacy_week_and_custom_windows() {
        let today = time::Date::from_calendar_date(2026, time::Month::December, 5).unwrap();
        let weekly = service_date_range_on(
            &MedicalServiceSummaryQuery {
                range: Some("week4".to_owned()),
                from: None,
                to: None,
                page: None,
            },
            today,
        )
        .unwrap();
        let monday = today - time::Duration::days(i64::from(today.weekday().number_from_monday() - 1));
        assert_eq!(parse_service_date(&weekly.from), Some(monday));
        assert_eq!(parse_service_date(&weekly.to), Some(monday + time::Duration::days(6)));

        let custom = service_date_range_on(
            &MedicalServiceSummaryQuery {
                range: Some("custom".to_owned()),
                from: Some("2026-12-01".to_owned()),
                to: Some("2026-12-04".to_owned()),
                page: Some(1),
            },
            today,
        )
        .unwrap();
        assert_eq!(custom.from, "2026-12-01");
        assert_eq!(custom.to, "2026-12-04");
        assert!(
            service_date_range_on(
                &MedicalServiceSummaryQuery {
                    range: Some("custom".to_owned()),
                    from: Some("2026-02-31".to_owned()),
                    to: Some("2026-03-01".to_owned()),
                    page: None,
                },
                today
            )
            .is_err()
        );
        assert!(
            service_date_range_on(
                &MedicalServiceSummaryQuery {
                    range: Some("unknown".to_owned()),
                    from: None,
                    to: None,
                    page: None,
                },
                today
            )
            .is_err()
        );
    }
}

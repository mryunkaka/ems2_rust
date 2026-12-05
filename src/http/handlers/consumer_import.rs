use calamine::{Data, DataType, Reader, open_workbook_auto};
use laravel::http::UploadedFile;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use time::{Date, Month, OffsetDateTime};

use crate::http::handlers::auth as auth_handlers;
use crate::models::User;

const MAX_IMPORT_BYTES: u64 = 8 * 1024 * 1024;
const MAX_IMPORT_ROWS: usize = 5_000;
const MAX_ROW_ERRORS: usize = 100;

#[laravel::input]
#[validate(authenticated)]
pub struct ImportConsumerSales {
    medic_name: String,
    medic_position: Option<String>,
    excel_file: Option<UploadedFile>,
}

#[derive(laravel::db::FromRow)]
struct Medic {
    id: i64,
    full_name: String,
    position: Option<String>,
}

#[derive(laravel::db::FromRow)]
struct Package {
    id: i64,
    name: String,
    bandage_qty: i32,
    ifaks_qty: i32,
    painkiller_qty: i32,
    price: i64,
}

#[derive(laravel::db::FromRow)]
struct PackageName {
    name: String,
}

#[derive(Serialize)]
struct ImportResult {
    success: bool,
    imported: usize,
    skipped: usize,
    row_errors: Vec<String>,
    message: String,
}

struct ParsedImportRow {
    row_number: usize,
    consumer_input: String,
    package_name: String,
    citizen_id: String,
    transaction_date: Option<String>,
    date_cell_empty: bool,
}

struct ImportedSale<'a> {
    consumer: &'a str,
    medic: &'a Medic,
    medic_position: &'a str,
    package: &'a Package,
    unit: &'a str,
    identity_id: Option<i64>,
    transaction_date: &'a str,
    time_now: &'a str,
    tx_hash: &'a str,
}

pub async fn import_sales(
    Authenticated(user): Authenticated<User>,
    session: Session,
    input: ValidRequest<ImportConsumerSales>,
) -> Response {
    let (input, _) = input.into_parts();
    if user.role.trim().eq_ignore_ascii_case("staff") {
        return failure("Akses import data konsumen ditolak.", 403);
    }
    let Some(file) = input.excel_file else {
        return failure("File Excel wajib diunggah.", 400);
    };
    if file.size() == 0 || file.size() > MAX_IMPORT_BYTES {
        return failure("Ukuran file harus di bawah 8 MB.", 413);
    }
    let extension = file.client_extension().unwrap_or_default().to_ascii_lowercase();
    if !matches!(extension.as_str(), "xlsx" | "xls") || !matches!(file.extension(), Some("xlsx" | "xls")) {
        return failure("File harus berupa Excel XLSX atau XLS yang valid.", 415);
    }

    let mut workbook = match open_workbook_auto(file.path()) {
        Ok(workbook) => workbook,
        Err(_) => return failure("File Excel tidak dapat dibaca. Periksa format dan isinya.", 422),
    };
    let Some(worksheet) = workbook.worksheet_range_at(0) else {
        return failure("Sheet pertama tidak memiliki data.", 422);
    };
    let worksheet = match worksheet {
        Ok(worksheet) => worksheet,
        Err(_) => return failure("Sheet pertama tidak dapat dibaca.", 422),
    };
    if worksheet.height() > MAX_IMPORT_ROWS + 1 {
        return failure("File melebihi batas 5.000 baris data.", 413);
    }
    let mut rows = Vec::new();
    for (index, cells) in worksheet.rows().enumerate().skip(1) {
        let get = |column: usize| cells.get(column).map(cell_text).unwrap_or_default();
        let raw_date = cells.get(3);
        let date_cell_empty = raw_date.is_none_or(DataType::is_empty);
        let transaction_date = raw_date.and_then(parse_excel_date);
        let row = ParsedImportRow {
            row_number: index + 1,
            consumer_input: get(0).trim().to_owned(),
            package_name: get(1).trim().to_owned(),
            citizen_id: get(2).trim().to_owned(),
            transaction_date,
            date_cell_empty,
        };
        if row.consumer_input.is_empty()
            && row.package_name.is_empty()
            && row.citizen_id.is_empty()
            && row.date_cell_empty
        {
            continue;
        }
        rows.push(row);
    }

    let medic_name = input.medic_name.trim().to_owned();
    if medic_name.is_empty() {
        return failure("Nama medis wajib diisi.", 422);
    }
    let unit = effective_unit(&user, &session);
    let medic = match find_medic(&medic_name, unit).await {
        Ok(Some(medic)) => medic,
        Ok(None) => return failure("Medis tidak ditemukan atau tidak aktif pada unit ini.", 422),
        Err(_) => {
            tracing::error!("Consumer sales import medic lookup failed");
            return failure("Import gagal diproses oleh server.", 503);
        }
    };
    let importer_position = input.medic_position.as_deref().unwrap_or_default().trim();
    if !importer_position.is_empty()
        && medic
            .position
            .as_deref()
            .is_some_and(|position| !position.eq_ignore_ascii_case(importer_position))
    {
        return failure("Jabatan medis tidak cocok dengan data aktif.", 422);
    }

    let mut imported = 0_usize;
    let mut skipped = 0_usize;
    let mut row_errors = Vec::new();
    let mut seen_rows = HashSet::new();
    let now = (OffsetDateTime::now_utc() + time::Duration::hours(7))
        .format(
            &time::format_description::parse_borrowed::<3>("[year]-[month]-[day] [hour]:[minute]:[second]")
                .expect("fixed date format"),
        )
        .unwrap_or_default();
    let sales_has_unit = match has_column("sales", "unit_code").await {
        Ok(value) => value,
        Err(_) => {
            tracing::error!("Consumer sales import schema check failed");
            return failure("Import gagal diproses oleh server.", 503);
        }
    };
    let packages_have_unit = match has_column("packages", "unit_code").await {
        Ok(value) => value,
        Err(_) => {
            tracing::error!("Consumer sales import schema check failed");
            return failure("Import gagal diproses oleh server.", 503);
        }
    };
    let identity_available = match has_table("identity_master").await {
        Ok(value) => value,
        Err(_) => {
            tracing::error!("Consumer sales import schema check failed");
            return failure("Import gagal diproses oleh server.", 503);
        }
    };

    let result = laravel::db::transaction(async |tx| {
        for row in rows {
            let raw_consumer = if row.citizen_id.is_empty() {
                &row.consumer_input
            } else {
                &row.citizen_id
            };
            let consumer_name = normalize_consumer(raw_consumer);
            let Some(transaction_date) = row.transaction_date.as_deref() else {
                skipped += 1;
                let mut missing = Vec::new();
                if consumer_name.is_empty() {
                    missing.push("identitas konsumen");
                }
                if row.package_name.is_empty() {
                    missing.push("nama paket");
                }
                missing.push("tanggal transaksi valid");
                add_row_error(
                    &mut row_errors,
                    format!("Baris {}: {} wajib diisi.", row.row_number, missing.join(", ")),
                );
                continue;
            };
            if consumer_name.is_empty() || row.package_name.is_empty() {
                skipped += 1;
                let missing = match (consumer_name.is_empty(), row.package_name.is_empty()) {
                    (true, true) => "identitas konsumen dan nama paket",
                    (true, false) => "identitas konsumen",
                    (false, true) => "nama paket",
                    _ => unreachable!(),
                };
                add_row_error(
                    &mut row_errors,
                    format!("Baris {}: {missing} wajib diisi.", row.row_number),
                );
                continue;
            }
            let key = format!("{}|{}|{}", transaction_date, medic.id, consumer_name);
            if !seen_rows.insert(key) {
                skipped += 1;
                add_row_error(
                    &mut row_errors,
                    format!(
                        "Baris {}: duplikat pada file untuk konsumen, tanggal, dan medis yang sama.",
                        row.row_number
                    ),
                );
                continue;
            }
            let duplicate = find_existing_sale(
                tx,
                transaction_date,
                &medic.full_name,
                &consumer_name,
                unit,
                sales_has_unit,
            )
            .await?;
            if duplicate.is_some() {
                skipped += 1;
                add_row_error(
                    &mut row_errors,
                    format!(
                        "Baris {}: transaksi konsumen, tanggal, dan medis yang sama sudah tercatat.",
                        row.row_number
                    ),
                );
                continue;
            }
            let package = find_package(tx, &row.package_name, unit, packages_have_unit).await?;
            let Some(package) = package else {
                skipped += 1;
                add_row_error(
                    &mut row_errors,
                    format!(
                        "Baris {}: paket yang dipilih tidak ditemukan pada unit aktif.",
                        row.row_number
                    ),
                );
                continue;
            };
            if package.bandage_qty + package.ifaks_qty + package.painkiller_qty <= 0 {
                skipped += 1;
                add_row_error(
                    &mut row_errors,
                    format!("Baris {}: paket tidak memiliki item farmasi.", row.row_number),
                );
                continue;
            }
            let identity_id = if identity_available {
                find_identity(
                    tx,
                    &normalize_consumer(if row.citizen_id.is_empty() {
                        &consumer_name
                    } else {
                        &row.citizen_id
                    }),
                )
                .await?
            } else {
                None
            };
            let tx_hash = import_tx_hash(&medic.full_name, &consumer_name, transaction_date, row.row_number);
            insert_imported_sale(
                tx,
                sales_has_unit,
                &ImportedSale {
                    consumer: &consumer_name,
                    medic: &medic,
                    medic_position: medic.position.as_deref().unwrap_or_default(),
                    package: &package,
                    unit,
                    identity_id,
                    transaction_date,
                    time_now: &now,
                    tx_hash: &tx_hash,
                },
            )
            .await?;
            imported += 1;
        }
        Ok(())
    })
    .await;
    if result.is_err() {
        tracing::error!("Consumer sales import transaction failed");
        return failure("Import gagal diproses oleh server.", 503);
    }
    Json(ImportResult {
        success: true,
        imported,
        skipped,
        row_errors,
        message: format!("Import selesai: {imported} berhasil, {skipped} dilewati."),
    })
    .into_response()
}

pub async fn download_template(Authenticated(user): Authenticated<User>, session: Session) -> Response {
    if user.role.trim().eq_ignore_ascii_case("staff") {
        return laravel::abort(403).into_response();
    }
    let unit = effective_unit(&user, &session);
    let packages = match find_template_packages(unit).await {
        Ok(packages) => packages,
        Err(_) => {
            tracing::error!("Consumer import template package lookup failed");
            return laravel::abort(503).into_response();
        }
    };
    match build_template(&packages) {
        Ok(bytes) => {
            let date = (OffsetDateTime::now_utc() + time::Duration::hours(7))
                .date()
                .format(
                    &time::format_description::parse_borrowed::<1>("[year][month][day]").expect("fixed date format"),
                )
                .unwrap_or_default();
            Response::new(bytes)
                .with_header(
                    "content-type",
                    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
                )
                .with_header(
                    "content-disposition",
                    format!("attachment; filename=\"template-import-data-konsumen-{date}.xlsx\""),
                )
                .with_header("cache-control", "no-store, max-age=0")
                .with_header("pragma", "no-cache")
        }
        Err(_) => {
            tracing::error!("Consumer import template generation failed");
            laravel::abort(500).into_response()
        }
    }
}

async fn find_medic(name: &str, unit: &str) -> laravel::Result<Option<Medic>> {
    if has_column("user_rh", "unit_code").await? {
        laravel::db::query!("SELECT id, full_name, position FROM user_rh WHERE full_name = {name} AND is_active = 1 AND COALESCE(unit_code, 'roxwood') = {unit} LIMIT 1")
            .select_one_as::<Medic>().await
    } else {
        laravel::db::query!(
            "SELECT id, full_name, position FROM user_rh WHERE full_name = {name} AND is_active = 1 LIMIT 1"
        )
        .select_one_as::<Medic>()
        .await
    }
}

async fn find_existing_sale(
    tx: &mut laravel::db::AnyTransaction<'_>,
    date: &str,
    medic_name: &str,
    consumer_name: &str,
    unit: &str,
    has_unit: bool,
) -> laravel::Result<Option<i64>> {
    if has_unit {
        laravel::db::query!(tx, "SELECT 1 AS total FROM sales WHERE DATE(created_at) = {date} AND UPPER(TRIM(medic_name)) = UPPER({medic_name}) AND UPPER(REPLACE(REPLACE(REPLACE(REPLACE(TRIM(consumer_name), ' ', ''), '-', ''), '.', ''), '/', '')) = {consumer_name} AND COALESCE(unit_code, 'roxwood') = {unit} LIMIT 1")
            .scalar::<i64>().await
    } else {
        laravel::db::query!(tx, "SELECT 1 AS total FROM sales WHERE DATE(created_at) = {date} AND UPPER(TRIM(medic_name)) = UPPER({medic_name}) AND UPPER(REPLACE(REPLACE(REPLACE(REPLACE(TRIM(consumer_name), ' ', ''), '-', ''), '.', ''), '/', '')) = {consumer_name} LIMIT 1")
            .scalar::<i64>().await
    }
}

async fn find_package(
    tx: &mut laravel::db::AnyTransaction<'_>,
    name: &str,
    unit: &str,
    has_unit: bool,
) -> laravel::Result<Option<Package>> {
    if has_unit {
        laravel::db::query!(tx, "SELECT id, name, bandage_qty, ifaks_qty, painkiller_qty, price FROM packages WHERE name = {name} AND COALESCE(unit_code, 'roxwood') = {unit} LIMIT 1")
            .select_one_as::<Package>().await
    } else {
        laravel::db::query!(
            tx,
            "SELECT id, name, bandage_qty, ifaks_qty, painkiller_qty, price FROM packages WHERE name = {name} LIMIT 1"
        )
        .select_one_as::<Package>()
        .await
    }
}

async fn find_identity(tx: &mut laravel::db::AnyTransaction<'_>, citizen_id: &str) -> laravel::Result<Option<i64>> {
    if citizen_id.is_empty() {
        return Ok(None);
    }
    let row = laravel::db::query!(
        tx,
        "SELECT id FROM identity_master WHERE UPPER(TRIM(citizen_id)) = {citizen_id} LIMIT 1"
    )
    .scalar::<i64>()
    .await?;
    Ok(row)
}

async fn insert_imported_sale(
    tx: &mut laravel::db::AnyTransaction<'_>,
    has_unit: bool,
    sale: &ImportedSale<'_>,
) -> laravel::Result<()> {
    let created_at = format!(
        "{} {}",
        sale.transaction_date,
        sale.time_now
            .split_once(' ')
            .map(|(_, time)| time)
            .unwrap_or("00:00:00")
    );
    if has_unit {
        laravel::db::query!(tx, "INSERT INTO sales (consumer_name, medic_name, medic_user_id, medic_jabatan, unit_code, qty_bandage, qty_ifaks, qty_painkiller, price, package_id, package_name, keterangan, identity_id, tx_hash, created_at) VALUES ({sale.consumer}, {sale.medic.full_name}, {sale.medic.id}, {sale.medic_position}, {sale.unit}, {sale.package.bandage_qty}, {sale.package.ifaks_qty}, {sale.package.painkiller_qty}, {sale.package.price}, {sale.package.id}, {sale.package.name}, '', {sale.identity_id}, {sale.tx_hash}, {created_at})")
            .insert().await?;
    } else {
        laravel::db::query!(tx, "INSERT INTO sales (consumer_name, medic_name, medic_user_id, medic_jabatan, qty_bandage, qty_ifaks, qty_painkiller, price, package_id, package_name, keterangan, identity_id, tx_hash, created_at) VALUES ({sale.consumer}, {sale.medic.full_name}, {sale.medic.id}, {sale.medic_position}, {sale.package.bandage_qty}, {sale.package.ifaks_qty}, {sale.package.painkiller_qty}, {sale.package.price}, {sale.package.id}, {sale.package.name}, '', {sale.identity_id}, {sale.tx_hash}, {created_at})")
            .insert().await?;
    }
    Ok(())
}

async fn find_template_packages(unit: &str) -> laravel::Result<Vec<String>> {
    if has_column("packages", "unit_code").await? {
        Ok(laravel::db::query!("SELECT name FROM packages WHERE (bandage_qty + ifaks_qty + painkiller_qty) > 0 AND COALESCE(unit_code, 'roxwood') = {unit} ORDER BY name ASC")
            .select_as::<PackageName>().await?.into_iter().map(|package| package.name).collect())
    } else {
        Ok(laravel::db::query!(
            "SELECT name FROM packages WHERE (bandage_qty + ifaks_qty + painkiller_qty) > 0 ORDER BY name ASC"
        )
        .select_as::<PackageName>()
        .await?
        .into_iter()
        .map(|package| package.name)
        .collect())
    }
}

fn build_template(packages: &[String]) -> Result<Vec<u8>, rust_xlsxwriter::XlsxError> {
    use rust_xlsxwriter::{Format, Workbook};
    let mut workbook = Workbook::new();
    let header = Format::new()
        .set_bold()
        .set_font_color("#FFFFFF")
        .set_background_color("#0EA5E9");
    let headers = [
        "Consumer Identifier / Legacy Consumer Name",
        "Package Name",
        "Citizen ID (Optional)",
        "Tanggal Transaksi",
    ];
    let example_date = (OffsetDateTime::now_utc() + time::Duration::hours(7))
        .date()
        .format(&time::format_description::parse_borrowed::<1>("[year]-[month]-[day]").expect("fixed date format"))
        .unwrap_or_default();
    {
        let sheet = workbook.add_worksheet().set_name("Data Import")?;
        for (column, value) in headers.iter().enumerate() {
            sheet.write_string_with_format(0, column as u16, *value, &header)?;
        }
        sheet.set_column_width(0, 42)?;
        sheet.set_column_width(1, 32)?;
        sheet.set_column_width(2, 24)?;
        sheet.set_column_width(3, 20)?;
        sheet.set_freeze_panes(1, 0)?;
        sheet.autofilter(0, 0, 0, 3)?;
    }
    {
        let sheet = workbook.add_worksheet().set_name("Contoh Import")?;
        for (column, value) in headers.iter().enumerate() {
            sheet.write_string_with_format(0, column as u16, *value, &header)?;
        }
        for (column, value) in [
            "RHCONTOH001",
            packages
                .first()
                .map(String::as_str)
                .unwrap_or("Nama paket dari Referensi Paket"),
            "RHCONTOH001",
            example_date.as_str(),
        ]
        .iter()
        .enumerate()
        {
            sheet.write_string(1, column as u16, *value)?;
        }
        sheet.set_column_width(0, 42)?;
        sheet.set_column_width(1, 32)?;
        sheet.set_column_width(2, 24)?;
        sheet.set_column_width(3, 20)?;
        sheet.set_freeze_panes(1, 0)?;
    }
    {
        let sheet = workbook.add_worksheet().set_name("Petunjuk")?;
        let example_package = packages
            .first()
            .map(String::as_str)
            .unwrap_or("Nama paket dari Referensi Paket");
        let instructions: [[&str; 4]; 19] = [
            ["PETUNJUK IMPORT DATA KONSUMEN", "", "", ""],
            ["File ini mengikuti format importer Data Konsumen EMS2.", "", "", ""],
            ["", "", "", ""],
            ["Kolom", "Isi", "Keterangan", "Format / Contoh"],
            [
                "A",
                "Consumer Identifier / Legacy Consumer Name",
                "Isi Citizen ID konsumen atau nama konsumen lama.",
                "RHCONTOH001",
            ],
            [
                "B",
                "Package Name",
                "Wajib. Salin nama paket persis dari sheet Referensi Paket.",
                example_package,
            ],
            [
                "C",
                "Citizen ID (Optional)",
                "Opsional. Jika diisi, nilai ini diprioritaskan.",
                "RHCONTOH001",
            ],
            [
                "D",
                "Tanggal Transaksi",
                "Wajib. Isi tanggal transaksi per baris.",
                "yyyy-mm-dd, d/m/Y, atau d-m-Y",
            ],
            ["", "", "", ""],
            ["CONTOH NILAI (JANGAN SALIN KE SHEET DATA IMPORT)", "", "", ""],
            ["RHCONTOH001", example_package, "RHCONTOH001", example_date.as_str()],
            ["", "", "", ""],
            ["Catatan penting", "", "", ""],
            [
                "1",
                "Nama medis diisi pada modal Import Excel. Tanggal transaksi diisi per baris pada kolom D.",
                "",
                "",
            ],
            ["2", "Satu baris berisi satu transaksi untuk satu paket.", "", ""],
            [
                "3",
                "Jangan mengubah urutan empat kolom pada sheet Data Import.",
                "",
                "",
            ],
            [
                "4",
                "Jangan menambahkan judul atau baris contoh sebelum header pada sheet Data Import.",
                "",
                "",
            ],
            [
                "5",
                "Baris kosong dilewati. Nama paket harus persis sama dengan Referensi Paket.",
                "",
                "",
            ],
            [
                "6",
                "Sheet Data Import hanya berisi header agar transaksi contoh tidak ikut tersimpan.",
                "",
                "",
            ],
        ];
        for (row, values) in instructions.iter().enumerate() {
            for (column, value) in values.iter().enumerate() {
                sheet.write_string(row as u32, column as u16, *value)?;
            }
        }
        for column in 0..4 {
            sheet.write_string_with_format(3, column, instructions[3][column as usize], &header)?;
        }
        sheet.set_column_width(0, 20)?;
        sheet.set_column_width(1, 64)?;
        sheet.set_column_width(2, 68)?;
        sheet.set_column_width(3, 28)?;
        sheet.set_freeze_panes(4, 0)?;
    }
    {
        let sheet = workbook.add_worksheet().set_name("Referensi Paket")?;
        sheet.write_string_with_format(0, 0, "Package Name", &header)?;
        for (index, package) in packages.iter().enumerate() {
            sheet.write_string((index + 1) as u32, 0, package)?;
        }
        sheet.set_column_width(0, 42)?;
        sheet.set_freeze_panes(1, 0)?;
        if !packages.is_empty() {
            sheet.autofilter(0, 0, packages.len() as u32, 0)?;
        }
    }
    workbook.save_to_buffer()
}

fn parse_excel_date(cell: &Data) -> Option<String> {
    if let Some(date_time) = cell.get_datetime() {
        let (year, month, day, ..) = date_time.to_ymd_hms_milli();
        return Date::from_calendar_date(i32::from(year), Month::try_from(month).ok()?, day)
            .ok()?
            .format(&time::format_description::parse_borrowed::<1>("[year]-[month]-[day]").ok()?)
            .ok();
    }
    if let Some(serial) = cell.as_f64() {
        if !(1.0..2_958_466.0).contains(&serial) {
            return None;
        }
        // Excel's 1900 system uses 1899-12-30 as the serial-zero compensation epoch.
        let base = Date::from_calendar_date(1899, Month::December, 30).ok()?;
        return (base + time::Duration::days(serial.floor() as i64))
            .format(&time::format_description::parse_borrowed::<1>("[year]-[month]-[day]").ok()?)
            .ok();
    }
    let value = cell.as_string()?.trim().to_owned();
    for pattern in ["[year]-[month]-[day]", "[day]/[month]/[year]", "[day]-[month]-[year]"] {
        let format = time::format_description::parse_borrowed::<1>(pattern).ok()?;
        if let Ok(date) = Date::parse(&value, &format)
            && date.format(&format).ok().as_deref() == Some(value.as_str())
        {
            return date
                .format(&time::format_description::parse_borrowed::<1>("[year]-[month]-[day]").ok()?)
                .ok();
        }
    }
    None
}

fn cell_text(cell: &Data) -> String {
    cell.as_string().unwrap_or_else(|| cell.to_string())
}

fn normalize_consumer(value: &str) -> String {
    value
        .trim()
        .to_ascii_uppercase()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect()
}

fn import_tx_hash(medic_name: &str, consumer_name: &str, date: &str, row: usize) -> String {
    let mut random = [0_u8; 32];
    if getrandom::fill(&mut random).is_err() {
        random.copy_from_slice(&Sha256::digest(format!(
            "{medic_name}|{consumer_name}|{date}|{row}|{}",
            OffsetDateTime::now_utc()
        )));
    }
    let mut hasher = Sha256::new();
    hasher.update(medic_name.as_bytes());
    hasher.update(consumer_name.as_bytes());
    hasher.update(date.as_bytes());
    hasher.update((row as u64).to_be_bytes());
    hasher.update(random);
    hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect()
}

fn add_row_error(errors: &mut Vec<String>, message: String) {
    if errors.len() < MAX_ROW_ERRORS {
        errors.push(message);
    }
}

fn failure(message: &str, status: u16) -> Response {
    Json(serde_json::json!({"success": false, "message": message}))
        .into_response()
        .with_status(status)
}

async fn has_column(table: &str, column: &str) -> laravel::Result<bool> {
    let count: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = {table} AND COLUMN_NAME = {column}")
        .scalar().await?.unwrap_or_default();
    Ok(count > 0)
}

async fn has_table(table: &str) -> laravel::Result<bool> {
    let count: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM information_schema.TABLES WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = {table}")
        .scalar().await?.unwrap_or_default();
    Ok(count > 0)
}

fn effective_unit(user: &User, session: &Session) -> &'static str {
    if user.can_view_all_units.unwrap_or(false) {
        session
            .get::<String>("ems_active_unit")
            .map(|unit| auth_handlers::normalize_unit(&unit))
            .unwrap_or_else(|| auth_handlers::normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood")))
    } else {
        auth_handlers::normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood"))
    }
}

#[cfg(test)]
mod tests {
    use super::{normalize_consumer, parse_excel_date};
    use calamine::{Data, DataType, ExcelDateTime, ExcelDateTimeType, Reader, open_workbook_auto_from_rs};
    use std::io::Cursor;

    #[test]
    fn dates_accept_excel_serial_and_legacy_string_formats() {
        assert_eq!(
            parse_excel_date(&Data::String("2026-12-04".to_owned())).as_deref(),
            Some("2026-12-04")
        );
        assert_eq!(
            parse_excel_date(&Data::String("04/12/2026".to_owned())).as_deref(),
            Some("2026-12-04")
        );
        assert_eq!(parse_excel_date(&Data::Float(46_360.0)).as_deref(), Some("2026-12-04"));
        assert_eq!(
            parse_excel_date(&Data::DateTime(ExcelDateTime::new(
                46_360.0,
                ExcelDateTimeType::DateTime,
                false
            )))
            .as_deref(),
            Some("2026-12-04")
        );
        assert_eq!(parse_excel_date(&Data::String("31/02/2026".to_owned())), None);
    }

    #[test]
    fn identifiers_are_normalized_without_echoing_them_in_errors() {
        assert_eq!(normalize_consumer(" rh-39iqlc "), "RH39IQLC");
    }

    #[test]
    fn template_contains_the_legacy_four_sheets_and_unit_package_reference() {
        let bytes = super::build_template(&["Synthetic Roxwood Package".to_owned()]).unwrap();
        let mut workbook = open_workbook_auto_from_rs(Cursor::new(bytes)).unwrap();
        assert_eq!(
            workbook.sheet_names(),
            ["Data Import", "Contoh Import", "Petunjuk", "Referensi Paket"]
        );
        let reference = workbook.worksheet_range("Referensi Paket").unwrap();
        assert_eq!(
            reference.get((0, 0)).unwrap().as_string().as_deref(),
            Some("Package Name")
        );
        assert_eq!(
            reference.get((1, 0)).unwrap().as_string().as_deref(),
            Some("Synthetic Roxwood Package")
        );
    }
}

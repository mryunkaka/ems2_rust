use std::io::{Cursor, Read};

use calamine::{Data, DataType, Reader, open_workbook_auto_from_rs};
use chrono::NaiveDate;
use laravel::auth::Authenticated;
use laravel::db;
use laravel::http::{Download, UploadedFile};
use laravel::inertia;
use laravel::prelude::{IntoResponse, Json, Redirect, Request, Response, StatusCode, Valid};
use laravel::validation::invalid;
use serde_json::{Value, json};

use super::consumers::permissions;
use super::pharmacy_summary::{lock_citizen_day, selected_package};
use crate::models::UserRh;

#[laravel::input]
#[validate(authenticated)]
pub struct ManualTransaction {
    manual_farmasi_token: Option<String>,
    #[validate(required, one_of("roxwood", "alta"))]
    unit: String,
    #[validate(required, date)]
    transaction_date: String,
    #[validate(required, min_length(6), max_length(100))]
    consumer_name: String,
    #[validate(required, min_value(1))]
    medic_id: i32,
    #[validate(required, one_of("bundle", "custom"))]
    package_mode: String,
    package_id: Option<i32>,
    bandage_id: Option<i32>,
    ifaks_id: Option<i32>,
    painkiller_id: Option<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ImportTransactions {
    #[validate(required, one_of("roxwood", "alta"))]
    unit: String,
    #[validate(required, min_value(1))]
    medic_id: i32,
    #[validate(required, max_kilobytes(5120))]
    excel_file: UploadedFile,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyImport {
    medic_name: Option<String>,
    excel_file: Option<UploadedFile>,
}

struct Medic {
    id: i32,
    name: String,
    position: String,
}

struct ImportRow {
    number: usize,
    identifier: String,
    package: String,
    citizen: String,
    date: String,
}

async fn authorize(user: &UserRh, unit: &str, manual: bool) -> laravel::Result<()> {
    let (can_manual, can_import) = permissions(user, unit).await?;
    if !(if manual { can_manual } else { can_import }) {
        laravel::abort!(403);
    }
    Ok(())
}

async fn medic(id: i32, unit: &str) -> laravel::Result<Option<Medic>> {
    let row = db::query!(
        r#"SELECT id, full_name, position FROM user_rh
           WHERE id = {id} AND is_active = 1 AND LOWER(unit_code) = LOWER({unit})
             AND NULLIF(BTRIM(position), '') IS NOT NULL
             AND position IN ('general_practitioner', 'specialist', 'paramedic', 'co_asst', 'trainee')"#
    )
    .select_one()
    .await?;
    row.map(|r| {
        Ok(Medic {
            id: r.try_get("id")?,
            name: r.try_get("full_name")?,
            position: r.try_get("position")?,
        })
    })
    .transpose()
}

fn citizen_id(value: &str) -> bool {
    (6..=20).contains(&value.len())
        && value.bytes().all(|b| b.is_ascii_alphanumeric())
        && value.bytes().any(|b| b.is_ascii_alphabetic())
}

fn cell_text(cell: Option<&Data>) -> String {
    match cell {
        Some(Data::String(s)) => s.trim().to_owned(),
        Some(Data::Int(n)) => n.to_string(),
        Some(Data::Float(n)) if n.fract() == 0.0 => format!("{n:.0}"),
        _ => String::new(),
    }
}

fn transaction_date(cell: Option<&Data>) -> String {
    let Some(cell) = cell else {
        return String::new();
    };
    if let Some(date) = cell.as_date() {
        return date.format("%Y-%m-%d").to_string();
    }
    let text = cell_text(Some(cell));
    for format in ["%Y-%m-%d", "%d/%m/%Y", "%d-%m-%Y"] {
        if let Ok(date) = NaiveDate::parse_from_str(&text, format) {
            if date.format(format).to_string() == text {
                return date.format("%Y-%m-%d").to_string();
            }
        }
    }
    text
}

fn normalize_identifier(value: &str) -> String {
    value
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

fn active_xlsx_sheet(bytes: &[u8]) -> Result<usize, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| "File Excel tidak valid.")?;
    let mut xml = String::new();
    archive
        .by_name("xl/workbook.xml")
        .map_err(|_| "Metadata Excel tidak valid.")?
        .take(1024 * 1024)
        .read_to_string(&mut xml)
        .map_err(|_| "Metadata Excel tidak valid.")?;
    let mut reader = quick_xml::Reader::from_str(&xml);
    loop {
        match reader.read_event().map_err(|_| "Metadata Excel tidak valid.")? {
            quick_xml::events::Event::Start(tag) | quick_xml::events::Event::Empty(tag)
                if tag.local_name().as_ref() == "workbookView" =>
            {
                for attribute in tag.attributes() {
                    let attribute = attribute.map_err(|_| "Metadata Excel tidak valid.")?;
                    if attribute.key.as_ref() == "activeTab" {
                        return attribute
                            .value
                            .parse()
                            .ok()
                            .ok_or_else(|| "Metadata lembar aktif tidak valid.".into());
                    }
                }
                return Ok(0);
            }
            quick_xml::events::Event::Eof => return Ok(0),
            _ => {}
        }
    }
}

fn active_xls_sheet(bytes: &[u8]) -> Result<usize, String> {
    let mut compound = cfb::CompoundFile::open(Cursor::new(bytes)).map_err(|_| "File Excel tidak valid.")?;
    let stream = compound
        .open_stream("/Workbook")
        .or_else(|_| compound.open_stream("/Book"))
        .map_err(|_| "Metadata Excel tidak valid.")?;
    let mut data = Vec::new();
    stream
        .take(8 * 1024 * 1024)
        .read_to_end(&mut data)
        .map_err(|_| "Metadata Excel tidak valid.")?;
    let mut records = data.as_slice();
    while records.len() >= 4 {
        let kind = u16::from_le_bytes([records[0], records[1]]);
        let size = u16::from_le_bytes([records[2], records[3]]) as usize;
        let payload = records.get(4..4 + size).ok_or("Metadata Excel tidak valid.")?;
        if kind == 0x003d {
            let index = payload.get(10..12).ok_or("Metadata lembar aktif tidak valid.")?;
            return Ok(u16::from_le_bytes([index[0], index[1]]) as usize);
        }
        if kind == 0x000a {
            break;
        }
        records = &records[4 + size..];
    }
    Ok(0)
}

fn parse_rows(bytes: &[u8]) -> Result<Vec<ImportRow>, String> {
    if bytes.starts_with(b"PK") {
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| "File Excel tidak valid.")?;
        if archive.len() > 1000 {
            return Err("File Excel terlalu kompleks.".into());
        }
        let mut size = 0_u64;
        for i in 0..archive.len() {
            size = size.saturating_add(archive.by_index(i).map_err(|_| "File Excel tidak valid.")?.size());
            if size > 32 * 1024 * 1024 {
                return Err("Ukuran isi Excel melebihi batas.".into());
            }
        }
    } else if !bytes.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]) {
        return Err("Gunakan file .xlsx atau .xls.".into());
    }
    let mut workbook = open_workbook_auto_from_rs(Cursor::new(bytes)).map_err(|_| "File Excel tidak dapat dibaca.")?;
    let sheets = workbook.sheet_names();
    let active = if bytes.starts_with(b"PK") {
        active_xlsx_sheet(bytes)?
    } else {
        active_xls_sheet(bytes)?
    };
    let sheet = sheets.get(active).ok_or("Lembar aktif tidak ditemukan.")?;
    let range = workbook
        .worksheet_range(sheet)
        .map_err(|_| "Lembar aktif tidak dapat dibaca.")?;
    if range.height() > 1001 || range.width() > 50 {
        return Err("Maksimal 1.000 baris data per impor.".into());
    }
    let mut rows = range.rows();
    let header = rows.next().ok_or("Sheet kosong.")?;
    let expected = [
        "Consumer Identifier / Legacy Consumer Name",
        "Package Name",
        "Citizen ID (Optional)",
        "Tanggal Transaksi",
    ];
    if expected
        .iter()
        .enumerate()
        .any(|(i, name)| cell_text(header.get(i)) != *name)
    {
        return Err("Urutan kolom tidak sesuai template.".into());
    }
    let mut result = Vec::new();
    for (i, row) in rows.enumerate() {
        let identifier = cell_text(row.first());
        let package = cell_text(row.get(1));
        let citizen = cell_text(row.get(2)).to_ascii_uppercase();
        let date = transaction_date(row.get(3));
        if identifier.is_empty() && package.is_empty() && citizen.is_empty() && date.is_empty() {
            continue;
        }
        result.push(ImportRow {
            number: i + 2,
            identifier,
            package,
            citizen,
            date,
        });
    }
    Ok(result)
}

async fn insert_transaction(
    unit: &str,
    medic: &Medic,
    consumer: &str,
    date: &str,
    package: &(i32, String, i32, i32, i32, i32),
    note: Option<&str>,
    actor: &UserRh,
) -> laravel::Result<bool> {
    db::transaction(async |tx| {
        insert_transaction_in(tx, unit, medic, consumer, date, package, note, actor, false).await
    })
    .await
}

async fn insert_transaction_in(
    tx: &mut db::AnyTransaction<'_>,
    unit: &str,
    medic: &Medic,
    consumer: &str,
    date: &str,
    package: &(i32, String, i32, i32, i32, i32),
    note: Option<&str>,
    actor: &UserRh,
    imported: bool,
) -> laravel::Result<bool> {
    let (package_id, package_name, price, bandage, ifaks, painkiller) = package.clone();
    let lock_identity = consumer.to_ascii_uppercase();
    lock_citizen_day(tx, unit, &lock_identity).await?;
    let duplicate = db::query!(
        tx,
        r#"SELECT id FROM sales
        WHERE regexp_replace(UPPER(consumer_name), '[^A-Z0-9]', '', 'g') = {consumer}
          AND LOWER(COALESCE(unit_code, 'roxwood')) = LOWER({unit})
          AND created_at >= {date}::date AND created_at < {date}::date + INTERVAL '1 day'
        LIMIT 1"#
    )
    .select_one()
    .await?;
    if duplicate.is_some() {
        return Ok(false);
    }
    let identity = db::query!(
        tx,
        r#"SELECT id::integer AS id FROM identity_master WHERE UPPER(citizen_id) = UPPER({consumer}) LIMIT 1"#
    )
    .select_one()
    .await?;
    let identity_id: Option<i32> = identity.map(|r| r.try_get("id")).transpose()?;
    let medic_id = medic.id;
    let medic_name = &medic.name;
    let position = &medic.position;
    db::query!(
        tx,
        r#"INSERT INTO sales
        (consumer_name, medic_name, medic_user_id, medic_jabatan, unit_code, package_id,
         package_name, price, original_price, qty_bandage, qty_ifaks, qty_painkiller,
         keterangan, tx_hash, identity_id, created_at)
        VALUES ({consumer}, {medic_name}, {medic_id}, {position}, {unit}, {package_id},
         {package_name}, {price}, {price}, {bandage}, {ifaks}, {painkiller}, {note},
         md5(random()::text || clock_timestamp()::text) || md5(random()::text || clock_timestamp()::text),
         {identity_id}, {date}::date + (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::time)"#
    )
    .statement()
    .await?;
    let actor_id = actor.id as i64;
    let actor_name = &actor.full_name;
    let description = format!(
        "{} transaksi {package_name} untuk {consumer} pada {date} oleh {actor_name}.",
        if imported { "Import" } else { "Input manual" }
    );
    let activity = if imported {
        "import_transaction"
    } else {
        "manual_transaction"
    };
    db::query!(
        tx,
        r#"INSERT INTO farmasi_activities
        (activity_type, medic_user_id, medic_name, description, unit_code)
        VALUES ({activity}, {actor_id}, {actor_name}, {description}, {unit})"#
    )
    .statement()
    .await?;
    Ok(true)
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyManualTransaction {
    manual_farmasi_token: Option<String>,
    manual_medic_position: Option<String>,
    action: String,
    transaction_date: String,
    consumer_name: String,
    manual_medic_user_id: Option<i32>,
    manual_medic_name: Option<String>,
    package_main: Option<String>,
    package_bandage: Option<String>,
    package_ifaks: Option<String>,
    package_painkiller: Option<String>,
}

fn consume_manual_token(
    session: &laravel::session::Session,
    user: &UserRh,
    unit: &str,
    token: Option<&str>,
) -> laravel::Result<()> {
    let key = format!("manual_farmasi_token_{}_{unit}", user.id);
    let expected = session.get::<String>(&key);
    if expected.is_none() || expected.as_deref() != token.map(str::trim) {
        invalid!(manual_farmasi_token => "Permintaan input manual tidak valid atau sudah diproses. Periksa daftar transaksi sebelum mengirim ulang.");
    }
    session.forget(&key);
    Ok(())
}

#[laravel::query]
pub struct ManualFilters {
    #[validate(max_length(100))]
    search: Option<String>,
    #[validate(max_length(100))]
    q: Option<String>,
    range: Option<String>,
    from: Option<String>,
    to: Option<String>,
    start_date: Option<String>,
    end_date: Option<String>,
    submitted: Option<String>,
}

impl ManualFilters {
    fn destination(self, unit: &str, legacy: bool) -> String {
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        query.append_pair("unit", unit);
        let submitted = if legacy {
            self.search.as_deref()
        } else {
            self.submitted.as_deref()
        } == Some("1");
        let search = if legacy { self.q } else { self.search };
        if let Some(value) = search.filter(|v| !v.trim().is_empty()) {
            query.append_pair("search", value.trim());
        }
        if let Some(range) = self.range.filter(|v| {
            matches!(
                v.as_str(),
                "all" | "this_week" | "last_week" | "2_weeks" | "3_weeks" | "custom"
            )
        }) {
            query.append_pair("range", &range);
        }
        for (key, date) in [
            ("from", self.from.or(self.start_date)),
            ("to", self.to.or(self.end_date)),
        ] {
            if let Some(value) = date.filter(|v| NaiveDate::parse_from_str(v, "%Y-%m-%d").is_ok()) {
                query.append_pair(key, &value);
            }
        }
        if submitted {
            query.append_pair("submitted", "1");
        }
        format!("/dashboard/consumers?{}", query.finish())
    }
}

pub async fn legacy_manual(
    laravel::prelude::Query(filters): laravel::prelude::Query<ManualFilters>,
    Authenticated(user): Authenticated<UserRh>,
    session: laravel::session::Session,
    Valid(form): Valid<LegacyManualTransaction>,
) -> laravel::Result<Redirect> {
    if form.action != "add_manual_farmasi" {
        laravel::abort!(400);
    }
    let (selected_unit, _) = crate::http::unit_scope::selected_in_session(&user, None, &session, false).await?;
    let unit = selected_unit.as_str();
    authorize(&user, unit, true).await?;
    consume_manual_token(&session, &user, unit, form.manual_farmasi_token.as_deref())?;
    let consumer = normalize_identifier(&form.consumer_name);
    if !citizen_id(&consumer) {
        invalid!(consumer_name => "Citizen ID tidak valid.");
    }
    if NaiveDate::parse_from_str(&form.transaction_date, "%Y-%m-%d").is_err() {
        invalid!(transaction_date => "Tanggal tidak valid.");
    }
    let Some(medic_id) = form.manual_medic_user_id.filter(|id| *id > 0) else {
        invalid!(manual_medic_user_id => "Pilih medis dari unit ini.");
    };
    let Some(medic) = medic(medic_id, unit).await? else {
        invalid!(manual_medic_user_id => "Pilih medis aktif dari unit ini.");
    };
    if !form
        .manual_medic_name
        .as_deref()
        .unwrap_or_default()
        .trim()
        .eq_ignore_ascii_case(&medic.name)
    {
        invalid!(manual_medic_name => "Nama medis tidak sesuai dengan data yang dipilih.");
    }
    if let Some(position) = form
        .manual_medic_position
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let label = super::staff_search::position_label(Some(&medic.position));
        if !position.eq_ignore_ascii_case(&label) && !position.eq_ignore_ascii_case(&medic.position) {
            invalid!(manual_medic_position => "Jabatan medis berubah. Pilih ulang medis.");
        }
    }
    let main = form.package_main.as_deref().unwrap_or_default();
    let parse_id = |value: Option<&str>| value.and_then(|s| s.parse::<i32>().ok()).filter(|id| *id > 0);
    let custom = main == "custom";
    let package = selected_package(
        unit,
        if custom { "custom" } else { "bundle" },
        if custom { None } else { parse_id(Some(main)) },
        if custom {
            parse_id(form.package_bandage.as_deref())
        } else {
            None
        },
        if custom {
            parse_id(form.package_ifaks.as_deref())
        } else {
            None
        },
        if custom {
            parse_id(form.package_painkiller.as_deref())
        } else {
            None
        },
    )
    .await?;
    if !insert_transaction(unit, &medic, &consumer, &form.transaction_date, &package, None, &user).await? {
        invalid!(consumer_name => "Citizen ID sudah memiliki transaksi pada tanggal tersebut.");
    }
    Ok(Redirect::to(&filters.destination(unit, true)).with("status", "Transaksi manual berhasil disimpan."))
}

pub async fn manual(
    laravel::prelude::Query(filters): laravel::prelude::Query<ManualFilters>,
    Authenticated(user): Authenticated<UserRh>,
    session: laravel::session::Session,
    Valid(form): Valid<ManualTransaction>,
) -> laravel::Result<Redirect> {
    authorize(&user, &form.unit, true).await?;
    consume_manual_token(&session, &user, &form.unit, form.manual_farmasi_token.as_deref())?;
    let consumer = normalize_identifier(&form.consumer_name);
    if !citizen_id(&consumer) {
        invalid!(consumer_name => "Citizen ID tidak valid.");
    }
    let Some(medic) = medic(form.medic_id, &form.unit).await? else {
        invalid!(medic_id => "Pilih medis aktif dari unit ini.");
    };
    let Some(_) = NaiveDate::parse_from_str(&form.transaction_date, "%Y-%m-%d").ok() else {
        invalid!(transaction_date => "Tanggal tidak valid.");
    };
    let package = selected_package(
        &form.unit,
        &form.package_mode,
        form.package_id,
        form.bandage_id,
        form.ifaks_id,
        form.painkiller_id,
    )
    .await?;
    if !insert_transaction(
        &form.unit,
        &medic,
        &consumer,
        &form.transaction_date,
        &package,
        None,
        &user,
    )
    .await?
    {
        invalid!(consumer_name => "Citizen ID sudah memiliki transaksi pada tanggal tersebut.");
    }
    Ok(Redirect::to(&filters.destination(&form.unit, false)).with("status", "Transaksi manual berhasil disimpan."))
}

pub async fn import(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<ImportTransactions>,
) -> laravel::Result<Redirect> {
    authorize(&user, &form.unit, false).await?;
    let Some(medic) = medic(form.medic_id, &form.unit).await? else {
        invalid!(medic_id => "Pilih medis aktif dari unit ini.");
    };
    let bytes = match form.excel_file.bytes().await {
        Ok(bytes) => bytes,
        Err(_) => {
            invalid!(excel_file => "File tidak dapat dibaca.");
        }
    };
    let rows = match parse_rows(&bytes) {
        Ok(rows) => rows,
        Err(message) => {
            invalid!(excel_file => message);
        }
    };
    let (imported, errors) = import_rows(rows, &form.unit, &medic, &user).await?;
    inertia::flash(
        "consumer_import",
        serde_json::json!({"imported": imported, "errors": errors}),
    )?;
    Ok(Redirect::to(&format!("/dashboard/consumers?unit={}", form.unit)))
}

async fn import_rows(
    rows: Vec<ImportRow>,
    unit: &str,
    medic: &Medic,
    user: &UserRh,
) -> laravel::Result<(usize, Vec<String>)> {
    db::transaction(async |tx| {
        let mut imported = 0;
        let mut errors = Vec::new();
        for row in rows {
            let consumer = normalize_identifier(if row.citizen.is_empty() { &row.identifier } else { &row.citizen });
            if consumer.is_empty()
                || consumer.len() > 100
                || NaiveDate::parse_from_str(&row.date, "%Y-%m-%d").is_err()
            {
                errors.push(format!("Baris {}: identitas atau tanggal tidak valid.", row.number));
                continue;
            }
            let package_name = row.package.as_str();
            let package = db::query!(tx,
                r#"SELECT id, name, price, bandage_qty, ifaks_qty, painkiller_qty FROM packages
                WHERE LOWER(COALESCE(unit_code, 'roxwood')) = LOWER({unit})
                  AND UPPER(BTRIM(name)) = UPPER({package_name}) AND (bandage_qty + ifaks_qty + painkiller_qty) > 0 ORDER BY id LIMIT 1"#
            )
            .select_one()
            .await?;
            let Some(p) = package else {
                errors.push(format!("Baris {}: paket tidak ditemukan.", row.number));
                continue;
            };
            let package = (
                p.try_get("id")?,
                p.try_get("name")?,
                p.try_get("price")?,
                p.try_get("bandage_qty")?,
                p.try_get("ifaks_qty")?,
                p.try_get("painkiller_qty")?,
            );
            let note = if !row.citizen.is_empty()
                && !row.identifier.is_empty()
                && !row.identifier.eq_ignore_ascii_case(&row.citizen)
            {
                Some(format!("Nama konsumen lama: {}", row.identifier))
            } else {
                None
            };
            if insert_transaction_in(
                tx,
                unit,
                medic,
                &consumer,
                &row.date,
                &package,
                note.as_deref(),
                user,
                true,
            )
            .await?
            {
                imported += 1;
            } else {
                errors.push(format!(
                    "Baris {}: transaksi pada tanggal tersebut sudah ada.",
                    row.number
                ));
            }
        }
        Ok((imported, errors))
    }).await
}

pub async fn legacy_import(
    Authenticated(user): Authenticated<UserRh>,
    session: laravel::session::Session,
    Valid(form): Valid<LegacyImport>,
) -> laravel::Result<Json<Value>> {
    let (selected_unit, _) = crate::http::unit_scope::selected_in_session(&user, None, &session, false).await?;
    let unit = selected_unit.as_str();
    authorize(&user, unit, false).await?;
    let failure = |message: &str| Json(json!({"success": false, "message": message}));
    let (Some(name), Some(file)) = (form.medic_name, form.excel_file) else {
        return Ok(failure("Data tidak lengkap."));
    };
    let name = name.trim();
    let id = db::query!(
        r#"SELECT id FROM user_rh WHERE LOWER(BTRIM(full_name)) = LOWER({name})
           AND is_active = 1 AND LOWER(COALESCE(unit_code, 'roxwood')) = LOWER({unit})
           AND position IN ('general_practitioner', 'specialist', 'paramedic', 'co_asst', 'trainee')
           ORDER BY id LIMIT 1"#
    )
    .select_one()
    .await?
    .map(|row| row.try_get::<i32>("id"))
    .transpose()?;
    let Some(id) = id else {
        return Ok(failure("Medis tidak ditemukan di unit ini."));
    };
    let Some(medic) = medic(id, unit).await? else {
        return Ok(failure("Medis tidak ditemukan di unit ini."));
    };
    let Ok(bytes) = file.bytes().await else {
        return Ok(failure("Upload file gagal."));
    };
    if bytes.len() > 5 * 1024 * 1024 {
        return Ok(failure("Ukuran file maksimal 5 MB."));
    }
    let rows = match parse_rows(&bytes) {
        Ok(rows) => rows,
        Err(message) => return Ok(failure(&message)),
    };
    let (imported, errors) = import_rows(rows, unit, &medic, &user).await?;
    Ok(Json(json!({
        "success": true,
        "imported": imported,
        "skipped": errors.len(),
        "row_errors": errors,
        "message": format!("Import selesai: {imported} berhasil, {} dilewati.", errors.len())
    })))
}

#[laravel::query]
pub struct TemplateQuery {
    #[validate(required, one_of("roxwood", "alta"))]
    unit: String,
}

pub async fn template(
    Authenticated(user): Authenticated<UserRh>,
    laravel::prelude::Query(query): laravel::prelude::Query<TemplateQuery>,
) -> laravel::Result<Download> {
    authorize(&user, &query.unit, false).await?;
    template_for_unit(&query.unit).await
}

pub async fn legacy_template(
    Authenticated(user): Authenticated<UserRh>,
    session: laravel::session::Session,
) -> laravel::Result<Download> {
    let (selected_unit, _) = crate::http::unit_scope::selected_in_session(&user, None, &session, false).await?;
    let unit = selected_unit.as_str();
    authorize(&user, unit, false).await?;
    template_for_unit(unit).await
}

async fn template_for_unit(unit: &str) -> laravel::Result<Download> {
    let packages = db::query!(
        r#"SELECT name FROM packages
        WHERE LOWER(COALESCE(unit_code, 'roxwood')) = LOWER({unit})
          AND (bandage_qty + ifaks_qty + painkiller_qty) > 0 ORDER BY name"#
    )
    .select()
    .await?;
    let today: String = db::query!("SELECT (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date::text AS today")
        .select_one()
        .await?
        .unwrap()
        .try_get("today")?;
    let example_package = packages
        .first()
        .map(|r| r.try_get::<String>("name"))
        .transpose()?
        .unwrap_or_else(|| "Nama paket dari Referensi Paket".into());
    let mut workbook = rust_xlsxwriter::Workbook::new();
    let result = (|| -> Result<Vec<u8>, rust_xlsxwriter::XlsxError> {
        let headers = [
            "Consumer Identifier / Legacy Consumer Name",
            "Package Name",
            "Citizen ID (Optional)",
            "Tanggal Transaksi",
        ];
        let header_format = rust_xlsxwriter::Format::new()
            .set_bold()
            .set_font_color(rust_xlsxwriter::Color::White)
            .set_background_color(rust_xlsxwriter::Color::RGB(0x0EA5E9))
            .set_border(rust_xlsxwriter::FormatBorder::Thin);
        for name in ["Data Import", "Contoh Import"] {
            let sheet = workbook.add_worksheet();
            sheet.set_name(name)?;
            for (col, header) in headers.iter().enumerate() {
                sheet.write_string_with_format(0, col as u16, *header, &header_format)?;
            }
            if name == "Contoh Import" {
                for (col, value) in ["RHCONTOH001", example_package.as_str(), "RHCONTOH001", today.as_str()]
                    .iter()
                    .enumerate()
                {
                    sheet.write_string(1, col as u16, *value)?;
                }
            }
            sheet.set_freeze_panes(1, 0)?;
            for (col, width) in [42.0, 32.0, 24.0, 20.0].into_iter().enumerate() {
                sheet.set_column_width(col as u16, width)?;
            }
            sheet.set_row_height(0, 30)?;
        }
        let sheet = workbook.add_worksheet();
        sheet.set_name("Petunjuk")?;
        for (i, text) in [
            "PETUNJUK IMPORT DATA KONSUMEN",
            "Isi sheet Data Import tanpa mengubah urutan empat kolom.",
            "A: Citizen ID atau nama konsumen lama.",
            "B: Nama paket wajib sesuai Referensi Paket.",
            "C: Citizen ID opsional, diprioritaskan jika diisi.",
            "D: Tanggal transaksi yyyy-mm-dd.",
        ]
        .iter()
        .enumerate()
        {
            sheet.write_string(i as u32, 0, *text)?;
        }
        sheet.autofit();
        let sheet = workbook.add_worksheet();
        sheet.set_name("Referensi Paket")?;
        sheet.write_string_with_format(0, 0, "Package Name", &header_format)?;
        for (i, row) in packages.iter().enumerate() {
            let name: String = row.try_get("name").unwrap_or_default();
            sheet.write_string((i + 1) as u32, 0, name)?;
        }
        sheet.autofit();
        workbook.save_to_buffer()
    })();
    let Ok(bytes) = result else {
        laravel::abort!(500);
    };
    Ok(Download::new(
        &format!("template-import-data-konsumen-{today}.xlsx"),
        bytes,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_template_rows_and_rejects_invalid_headers() {
        let mut workbook = rust_xlsxwriter::Workbook::new();
        let sheet = workbook.add_worksheet();
        sheet.set_name("Data Import").unwrap();
        for (col, value) in [
            "Consumer Identifier / Legacy Consumer Name",
            "Package Name",
            "Citizen ID (Optional)",
            "Tanggal Transaksi",
        ]
        .iter()
        .enumerate()
        {
            sheet.write_string(0, col as u16, *value).unwrap();
        }
        for (col, value) in ["ABC12345", "10 BANDAGE", "ABC12345", "2026-09-06"].iter().enumerate() {
            sheet.write_string(1, col as u16, *value).unwrap();
        }
        let bytes = workbook.save_to_buffer().unwrap();
        let rows = parse_rows(&bytes).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].citizen, "ABC12345");
        assert_eq!(rows[0].date, "2026-09-06");
        assert!(parse_rows(b"not an excel file").is_err());
    }

    #[test]
    fn accepts_source_date_formats_and_normalizes_identifiers() {
        for input in ["2026-09-06", "06/09/2026", "06-09-2026"] {
            assert_eq!(transaction_date(Some(&Data::String(input.into()))), "2026-09-06");
        }
        assert_eq!(transaction_date(Some(&Data::Int(46271))), "2026-09-06");
        assert_eq!(transaction_date(Some(&Data::String("31/02/2026".into()))), "31/02/2026");
        assert_eq!(normalize_identifier("  Ab-c. 123 / "), "ABC123");
    }

    #[test]
    fn imports_the_active_sheet_even_when_renamed() {
        let mut workbook = rust_xlsxwriter::Workbook::new();
        workbook.add_worksheet().set_name("Petunjuk").unwrap();
        let sheet = workbook.add_worksheet();
        sheet.set_name("Transaksi September").unwrap();
        sheet.set_active(true);
        for (row, values) in [
            [
                "Consumer Identifier / Legacy Consumer Name",
                "Package Name",
                "Citizen ID (Optional)",
                "Tanggal Transaksi",
            ],
            ["QA123456", "PAKET A", "QA123456", "2026-09-06"],
        ]
        .iter()
        .enumerate()
        {
            for (col, value) in values.iter().enumerate() {
                sheet.write_string(row as u32, col as u16, *value).unwrap();
            }
        }
        let rows = parse_rows(&workbook.save_to_buffer().unwrap()).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].citizen, "QA123456");
    }

    #[test]
    fn reads_legacy_excel_active_sheet_from_workbook_window() {
        use std::io::Write;

        let mut compound = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
        {
            let mut stream = compound.create_stream("/Workbook").unwrap();
            stream.write_all(&[0x3d, 0x00, 0x12, 0x00]).unwrap();
            let mut window = [0_u8; 18];
            window[10] = 2;
            stream.write_all(&window).unwrap();
            stream.write_all(&[0x0a, 0x00, 0x00, 0x00]).unwrap();
        }
        let bytes = compound.into_inner().into_inner();
        assert_eq!(active_xls_sheet(&bytes).unwrap(), 2);
        assert!(active_xls_sheet(b"invalid").is_err());
    }

    #[test]
    fn imports_complete_legacy_xls_with_renamed_active_sheet() {
        let bytes = include_bytes!("../../../tests/fixtures/consumer-import-active.xls");
        let rows = parse_rows(bytes).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].citizen, "QA111111");
        assert_eq!(rows[1].citizen, "QA222222");
        assert_eq!(rows[1].date, "2026-09-08");
    }
}

#[laravel::input]
#[validate(authenticated)]
pub struct NameCorrection {
    #[validate(required, one_of("roxwood", "alta"))]
    unit: String,
    #[validate(required, min_length(2), max_length(100))]
    old_name: String,
    #[validate(required, min_length(2), max_length(100))]
    new_name: String,
}

pub async fn correct_name(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<NameCorrection>,
) -> laravel::Result<Redirect> {
    authorize(&user, &form.unit, false).await?;
    let old = form.old_name.trim().to_owned();
    let new = form.new_name.trim().to_owned();
    if old.chars().count() < 2 || new.chars().count() < 2 || old.eq_ignore_ascii_case(&new) {
        invalid!(new_name => "Nama baru harus berbeda dan valid.");
    }
    let count = correct_consumer_name(&user, &form.unit, &old, &new).await?;
    if count == 0 {
        invalid!(old_name => "Nama lama tidak ditemukan pada transaksi unit ini.");
    }
    Ok(Redirect::to(format!("/dashboard/consumers?unit={}", form.unit))
        .with("status", format!("{count} transaksi berhasil dikoreksi.")))
}

async fn correct_consumer_name(user: &UserRh, unit: &str, old: &str, new: &str) -> laravel::Result<usize> {
    let actor_id = user.id as i64;
    let actor_name = &user.full_name;
    let count = db::transaction(async |tx| {
        let rows = db::query!(tx, "UPDATE sales SET consumer_name={new} WHERE consumer_name={old} AND identity_id IS NULL AND lower(coalesce(unit_code,'roxwood'))=lower({unit}) RETURNING id")
            .select().await?;
        if rows.is_empty() { return Ok(0usize); }
        let description = format!("Koreksi nama konsumen lama dari {old} menjadi {new} ({} transaksi).", rows.len());
        db::query!(tx, "INSERT INTO farmasi_activities (activity_type,medic_user_id,medic_name,description,unit_code) VALUES ('consumer_name_correction',{actor_id},{actor_name},{description},{unit})")
            .statement().await?;
        Ok(rows.len())
    }).await?;
    Ok(count)
}

#[laravel::input]
struct LegacyNameCorrection {
    old_name: Option<String>,
    new_name: Option<String>,
}

pub async fn legacy_name_correction(
    Authenticated(user): Authenticated<UserRh>,
    session: laravel::session::Session,
    mut request: Request,
) -> laravel::Result<Response> {
    let (selected_unit, _) = crate::http::unit_scope::selected_in_session(&user, None, &session, false).await?;
    let unit = selected_unit.as_str();
    authorize(&user, unit, false).await?;
    request.load_input().await?;
    let form: LegacyNameCorrection = request.parse()?;
    let old = form.old_name.as_deref().unwrap_or_default().trim();
    let new = form.new_name.as_deref().unwrap_or_default().trim();
    if !(2..=100).contains(&old.chars().count()) || !(2..=100).contains(&new.chars().count()) {
        return Ok((StatusCode::BAD_REQUEST, "Nama tidak valid").into_response());
    }
    if old.eq_ignore_ascii_case(new) {
        return Ok("Nama sama, tidak perlu dikoreksi".into_response());
    }
    let count = correct_consumer_name(&user, unit, old, new).await?;
    Ok(format!("OK|{count}").into_response())
}

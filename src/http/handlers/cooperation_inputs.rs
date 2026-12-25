use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use laravel::auth::Authenticated;
use laravel::db;
use laravel::http::{Download, UploadedFile};
use laravel::inertia::{self, Page, props};
use laravel::prelude::{OrAbort, Params, Query, Redirect, Valid};
use laravel::storage::{self, FileResponse};
use laravel::validation::invalid;
use serde::Serialize;

use crate::models::UserRh;

fn can_pay(user: &UserRh) -> bool {
    matches!(
        user.role.trim().to_ascii_lowercase().as_str(),
        "executive vice director" | "vice director" | "director"
    )
}

async fn can_delete(user: &UserRh) -> laravel::Result<bool> {
    let id = user.id as i64;
    let row = db::query!("SELECT division FROM user_rh WHERE id={id}::bigint")
        .select_one()
        .await?
        .or_abort(403)?;
    let division = row.try_get::<Option<String>>("division")?.unwrap_or_default();
    let normalized = division
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    Ok(matches!(
        normalized.as_str(),
        "general affair"
            | "devisi general affair"
            | "divisi general affair"
            | "division general affair"
            | "executive"
            | "devisi executive"
            | "divisi executive"
            | "division executive"
    ))
}

#[laravel::query]
pub struct InputFilters {
    #[validate(one_of(
        "today",
        "yesterday",
        "last7",
        "week1",
        "week2",
        "week3",
        "week4",
        "month",
        "month1",
        "custom"
    ))]
    range: Option<String>,
    #[validate(date)]
    from: Option<String>,
    #[validate(date)]
    to: Option<String>,
    cooperation_id: Option<i64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreInput {
    #[validate(required, min_value(1))]
    cooperation_id: i64,
    #[validate(required, min_length(16), max_length(16))]
    document_at: String,
    #[validate(max_length(1000))]
    notes: Option<String>,
    #[validate(required, image, max_kilobytes(8192))]
    kta_file: UploadedFile,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ChangeStatus {
    #[validate(required, one_of("pending", "review", "active", "paid", "archived"))]
    status: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyAction {
    action: String,
    cooperation_id: Option<i64>,
    document_date: Option<String>,
    document_time: Option<String>,
    notes: Option<String>,
    #[validate(image, max_kilobytes(8192))]
    kta_file: Option<UploadedFile>,
    record_id: Option<i64>,
    status: Option<String>,
}

#[derive(Serialize)]
struct Setting {
    id: i64,
    name: String,
    period: String,
    active: bool,
    mode: String,
    scope: String,
    notes: String,
    quota: String,
    members: i64,
    bandage: i64,
    ifaks: i64,
    painkiller: i64,
    total: i64,
}

#[derive(Serialize)]
struct Input {
    id: i64,
    code: String,
    date: String,
    institution: String,
    period: String,
    mode: String,
    scope: String,
    quota: String,
    actor: Option<String>,
    medicine: String,
    total: i64,
    status: String,
    notes: Option<String>,
    document: bool,
    document_reference: bool,
    paid_by: Option<String>,
    paid_at: Option<String>,
}

fn setting_value(notes: &str, key: &str) -> Option<String> {
    let prefix = format!("[{key}:");
    notes.split(&prefix).nth(1)?.split(']').next().map(str::to_owned)
}

async fn settings(unit: &str) -> laravel::Result<Vec<Setting>> {
    let prices = super::cooperation_settings::prices(unit).await?;
    let rows = db::query!(
        r#"SELECT c.id,c.institution_name,c.period_type,c.notes,c.is_active,
      count(m.id) FILTER (WHERE m.is_active<>0)::bigint AS members FROM general_affair_cooperations c
      LEFT JOIN general_affair_cooperation_members m ON m.cooperation_id=c.id
      WHERE lower(c.unit_code)=lower({unit}) GROUP BY c.id ORDER BY c.is_active DESC,c.institution_name"#
    )
    .select()
    .await?;
    let mut settings = Vec::with_capacity(rows.len());
    for r in rows {
        let id: i64 = r.try_get("id")?;
        let notes: Option<String> = r.try_get("notes")?;
        let notes = notes.as_deref().unwrap_or("");
        let mode = setting_value(notes, "calculation_mode").unwrap_or_else(|| "manual".into());
        let members: i64 = r.try_get("members")?;
        let multiplier = if mode == "per_member_auto" { members } else { 1 };
        let quantities = super::cooperation_settings::medicine_quantities(id, notes).await?;
        let [bandage, ifaks, painkiller] = quantities.map(|qty| qty.saturating_mul(multiplier));
        let active: i16 = r.try_get("is_active")?;
        let scope = setting_value(notes, "claim_scope").unwrap_or_else(|| "per_person".into());
        let claims = if scope == "per_institution" { 1 } else { members };
        settings.push(Setting {
            id,
            name: r.try_get("institution_name")?,
            period: r.try_get("period_type")?,
            active: active != 0,
            mode,
            scope,
            notes: super::cooperation_settings::display_notes(notes),
            quota: format!("{claims}x / periode"),
            members,
            bandage,
            ifaks,
            painkiller,
            total: bandage
                .saturating_mul(i64::from(prices[0]))
                .saturating_add(ifaks.saturating_mul(i64::from(prices[1])))
                .saturating_add(painkiller.saturating_mul(i64::from(prices[2]))),
        });
    }
    Ok(settings)
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<InputFilters>,
) -> laravel::Result<Page> {
    let can_pay = can_pay(&user);
    let can_delete = can_delete(&user).await?;
    let can_export = super::cooperation_settings::allowed(&user).await?;
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let (range, from, to) = input_window(filters.range, filters.from, filters.to).await?;
    let settings = settings(&unit).await?;
    let institution = filters.cooperation_id.filter(|id| *id > 0);
    let inputs = db::query!(
        r#"SELECT i.id,i.code,i.cooperation_id,coalesce(r.document_date+r.document_time,i.document_at)::text AS date,c.institution_name,i.quota_snapshot,
      i.input_by_name,i.setting_snapshot->>'medicine' AS medicine,i.medicine_total,
      CASE WHEN r.status='draft' THEN 'pending' ELSE coalesce(r.status,i.status) END AS status,
      CASE WHEN r.id IS NOT NULL THEN r.description ELSE i.notes END AS notes,
      nullif(i.kta_path,'') IS NOT NULL AS document,
      EXISTS(SELECT 1 FROM secretary_file_record_attachments a WHERE a.record_id=r.id AND a.file_name='KTA') AS document_reference,
      coalesce(i.setting_snapshot->>'period',c.period_type) AS period,
      u.full_name AS paid_by,r.paid_at::text AS paid_at
      FROM general_affair_cooperation_inputs i JOIN general_affair_cooperations c ON c.id=i.cooperation_id
      LEFT JOIN secretary_file_records r ON r.file_code=i.code AND r.file_category='cooperation'
        AND 'ga_cooperation_input'=ANY(string_to_array(coalesce(r.keywords,''),','))
      LEFT JOIN user_rh u ON u.id=r.paid_by
      WHERE lower(i.unit_code)=lower({unit}) AND lower(c.unit_code)=lower({unit})
        AND coalesce(r.document_date,i.document_at::date) BETWEEN {from}::date AND {to}::date
        AND ({institution}::bigint IS NULL OR i.cooperation_id={institution})
      ORDER BY coalesce(r.document_date+r.document_time,i.document_at) DESC,i.id DESC"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Input> {
        let cooperation_id: i64 = r.try_get("cooperation_id")?;
        let setting = settings.iter().find(|s| s.id == cooperation_id);
        Ok(Input {
            id: r.try_get("id")?,
            code: r.try_get("code")?,
            date: r.try_get("date")?,
            institution: r.try_get("institution_name")?,
            period: setting.map(|s| s.period.clone()).unwrap_or(r.try_get("period")?),
            mode: setting.map(|s| s.mode.clone()).unwrap_or_default(),
            scope: setting.map(|s| s.scope.clone()).unwrap_or_default(),
            quota: setting.map(|s| s.quota.clone()).unwrap_or(r.try_get("quota_snapshot")?),
            actor: r.try_get("input_by_name")?,
            medicine: setting.map(|s| [("Bandage", s.bandage), ("IFAKS", s.ifaks), ("Painkiller", s.painkiller)]
                .into_iter().filter(|(_, qty)| *qty > 0)
                .map(|(label, qty)| format!("{label} = {}", format_quantity(qty)))
                .collect::<Vec<_>>().join("\n")).unwrap_or(r.try_get::<Option<String>>("medicine")?.unwrap_or_default()),
            total: setting.map(|s| s.total).unwrap_or(i64::from(r.try_get::<i32>("medicine_total")?)),
            status: r.try_get("status")?,
            notes: r.try_get("notes")?,
            document: r.try_get("document")?,
            document_reference: r.try_get("document_reference")?,
            paid_by: r.try_get("paid_by")?,
            paid_at: r.try_get("paid_at")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    Ok(inertia::render(
        "CooperationInputs",
        props! { settings,inputs,range,from,to,institution,can_pay,can_delete,can_export },
    ))
}

async fn input_window(
    range: Option<String>,
    from: Option<String>,
    to: Option<String>,
) -> laravel::Result<(String, String, String)> {
    let range = range.unwrap_or_else(|| "week4".into());
    if range == "custom" && (from.is_none() || to.is_none() || from > to) {
        invalid!(from => "Pilih rentang tanggal yang valid.");
    }
    let from = if range == "custom" { from } else { None };
    let to = if range == "custom" { to } else { None };
    let dates = db::query!(r#"WITH clock AS (SELECT (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date AS today)
      SELECT coalesce({from}::date,CASE {range} WHEN 'week1' THEN date_trunc('week',today)::date-21
        WHEN 'week2' THEN date_trunc('week',today)::date-14 WHEN 'week3' THEN date_trunc('week',today)::date-7
        WHEN 'month' THEN date_trunc('month',today)::date WHEN 'month1' THEN date_trunc('month',today)::date
        WHEN 'today' THEN today WHEN 'yesterday' THEN today-1 WHEN 'last7' THEN today-6
        ELSE date_trunc('week',today)::date END)::text AS first,
      coalesce({to}::date,CASE {range} WHEN 'week1' THEN date_trunc('week',today)::date-15
        WHEN 'week2' THEN date_trunc('week',today)::date-8 WHEN 'week3' THEN date_trunc('week',today)::date-1
        WHEN 'week4' THEN date_trunc('week',today)::date+6 WHEN 'month' THEN (date_trunc('month',today)+interval '1 month - 1 day')::date
        WHEN 'month1' THEN (date_trunc('month',today)+interval '1 month - 1 day')::date
        WHEN 'today' THEN today WHEN 'yesterday' THEN today-1 WHEN 'last7' THEN today
        ELSE today END)::text AS last FROM clock"#).select_one().await?.unwrap();
    let from: String = dates.try_get("first")?;
    let to: String = dates.try_get("last")?;
    Ok((range, from, to))
}

pub async fn export(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<InputFilters>,
) -> laravel::Result<Download> {
    if !super::cooperation_settings::allowed(&user).await? {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let (range, from, to) = input_window(filters.range, filters.from, filters.to).await?;
    let settings = settings(&unit).await?;
    let selected = filters.cooperation_id.filter(|id| *id > 0);
    let title = match selected {
        Some(id) => match settings.iter().find(|s| s.id == id) {
            Some(setting) => setting.name.as_str(),
            None => {
                laravel::abort!(400);
            }
        },
        None => "Semua Instansi",
    };
    let rows = db::query!(
        r#"SELECT i.code,i.cooperation_id,to_char(coalesce(r.document_date+r.document_time,i.document_at),'DD Mon YYYY') AS date,
          to_char(coalesce(r.document_date+r.document_time,i.document_at),'HH24:MI') AS time,i.input_by_name,
          CASE WHEN r.status='draft' THEN 'pending' ELSE coalesce(r.status,i.status) END AS status,
          u.full_name AS paid_name,to_char(r.paid_at,'DD Mon YYYY HH24:MI') AS paid_at
          FROM general_affair_cooperation_inputs i
          JOIN general_affair_cooperations c ON c.id=i.cooperation_id
          LEFT JOIN secretary_file_records r ON r.file_code=i.code AND r.file_category='cooperation'
            AND 'ga_cooperation_input'=ANY(string_to_array(coalesce(r.keywords,''),','))
          LEFT JOIN user_rh u ON u.id=r.paid_by
          WHERE lower(i.unit_code)=lower({unit}) AND lower(c.unit_code)=lower({unit})
            AND coalesce(r.document_date,i.document_at::date) BETWEEN {from}::date AND {to}::date
            AND ({selected}::bigint IS NULL OR i.cooperation_id={selected})
          ORDER BY i.document_at ASC,i.id ASC"#
    )
    .select()
    .await?;
    let result = (|| -> Result<Vec<u8>, rust_xlsxwriter::XlsxError> {
        use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder};
        let mut book = rust_xlsxwriter::Workbook::new();
        let sheet = book.add_worksheet();
        sheet.set_name("Input Kerja Sama")?;
        sheet.set_zoom(80);
        let title_style = Format::new()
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
            .set_border_color(Color::RGB(0xE2E8F0))
            .set_align(FormatAlign::VerticalCenter);
        let styles = [
            normal.clone(),
            normal.clone().set_background_color(Color::RGB(0xFEF3C7)),
            normal.clone().set_background_color(Color::RGB(0xD1FAE5)),
        ];
        let centered = styles.clone().map(|f| f.set_align(FormatAlign::Center));
        let numeric = styles
            .clone()
            .map(|f| f.set_num_format("#,##0").set_align(FormatAlign::Right));
        let wrapped = styles.clone().map(|f| f.set_text_wrap());
        let date_label = |date: &str| {
            chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
                .map(|d| d.format("%d %b %Y").to_string())
                .unwrap_or_else(|_| date.to_owned())
        };
        sheet.merge_range(
            0,
            0,
            0,
            11,
            &format!("LAPORAN INPUT KERJA SAMA - {title}"),
            &title_style,
        )?;
        let period_label = if range == "custom" {
            format!("{} - {}", date_label(&from), date_label(&to))
        } else {
            format!("{} – {}", date_label(&from), date_label(&to))
        };
        sheet.merge_range(1, 0, 1, 11, &format!("Periode: {period_label}"), &subtitle)?;
        for (row, height) in [(0, 28), (1, 20), (2, 8), (3, 24)] {
            sheet.set_row_height(row, height)?;
        }
        for (col, label) in [
            "No",
            "Kode",
            "Tanggal",
            "Jam",
            "Instansi",
            "Setting",
            "Mode",
            "Input Oleh",
            "Obat Gratis",
            "Total Regulasi",
            "Status",
            "Keterangan Bayar",
        ]
        .iter()
        .enumerate()
        {
            sheet.write_string_with_format(3, col as u16, *label, &header)?;
        }
        let mut review_count = 0;
        let mut total = 0i64;
        for (index, row) in rows.iter().enumerate() {
            let n = index as u32 + 4;
            let id: i64 = row.try_get("cooperation_id").unwrap_or_default();
            let setting = settings.iter().find(|s| s.id == id);
            let status: String = row.try_get("status").unwrap_or_default();
            let style = match status.as_str() {
                "review" => {
                    review_count += 1;
                    1
                }
                "paid" => 2,
                _ => 0,
            };
            let name = setting.map(|s| s.name.as_str()).unwrap_or("-");
            let mode = setting
                .map(|s| {
                    let scope = if s.scope == "per_institution" {
                        "Per Instansi"
                    } else {
                        "Per Orang"
                    };
                    let mode = if s.mode == "per_member_auto" {
                        "Otomatis x Anggota"
                    } else {
                        "Manual Hitung"
                    };
                    format!("{scope} | {mode}")
                })
                .unwrap_or_else(|| "- | -".into());
            let medicine = setting
                .map(|s| {
                    [("Bandage", s.bandage), ("Ifaks", s.ifaks), ("Painkiller", s.painkiller)]
                        .into_iter()
                        .filter(|(_, qty)| *qty > 0)
                        .map(|(label, qty)| format!("{label} = {}", format_quantity(qty)))
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .unwrap_or_default();
            let value = setting.map(|s| s.total).unwrap_or_default();
            total = total.saturating_add(value);
            let actor: Option<String> = row.try_get("input_by_name").unwrap_or_default();
            let paid_name: Option<String> = row.try_get("paid_name").unwrap_or_default();
            let paid_at: Option<String> = row.try_get("paid_at").unwrap_or_default();
            let paid_info = if status == "paid" {
                paid_name
                    .map(|name| match paid_at {
                        Some(date) => format!("{name}\n{date}"),
                        None => name,
                    })
                    .unwrap_or_else(|| "-".into())
            } else {
                "-".into()
            };
            let label = match status.as_str() {
                "review" => "VERIFIKASI",
                "paid" => "PAID",
                "active" => "AKTIF",
                "archived" => "ARSIP",
                _ => "PENDING",
            };
            let code: String = row.try_get("code").unwrap_or_default();
            let date: String = row.try_get("date").unwrap_or_default();
            let time: String = row.try_get("time").unwrap_or_default();
            sheet.write_number_with_format(n, 0, (index + 1) as f64, &centered[style])?;
            for (col, text) in [(1, code.as_str()), (2, date.as_str()), (3, time.as_str())] {
                sheet.write_string_with_format(n, col, text, &centered[style])?;
            }
            for (col, text) in [
                (4, name),
                (5, name),
                (6, mode.as_str()),
                (7, actor.as_deref().unwrap_or("-")),
                (8, medicine.as_str()),
                (11, paid_info.as_str()),
            ] {
                sheet.write_string_with_format(n, col, text, &wrapped[style])?;
            }
            sheet.write_number_with_format(n, 9, value as f64, &numeric[style])?;
            sheet.write_string_with_format(n, 10, label, &centered[style])?;
        }
        let summary = rows.len() as u32 + 5;
        sheet.merge_range(summary, 0, summary, 2, "RINGKASAN", &title_style)?;
        for (i, (label, value)) in [
            ("Total Record", rows.len() as i64),
            ("Verifikasi", review_count),
            ("Grand Total Regulasi", total),
        ]
        .into_iter()
        .enumerate()
        {
            let n = summary + i as u32 + 1;
            sheet.write_string_with_format(n, 0, label, &normal)?;
            sheet.write_string_with_format(n, 1, ":", &centered[0])?;
            sheet.write_number_with_format(n, 2, value as f64, &numeric[0])?;
        }
        sheet.set_freeze_panes(3, 0)?;
        for (col, width) in [6., 18., 14., 8., 20., 20., 22., 20., 28., 14., 12., 24.]
            .iter()
            .enumerate()
        {
            sheet.set_column_width(col as u16, *width)?;
        }
        book.save_to_buffer()
    })();
    let Ok(bytes) = result else {
        laravel::abort!(500);
    };
    let now = chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now())
        .with_timezone(&chrono::FixedOffset::east_opt(7 * 3600).unwrap());
    Ok(Download::new(
        format!("input_kerja_sama_{}.xlsx", now.format("%Y-%m-%d_%H-%M-%S")),
        bytes,
    ))
}

fn format_quantity(value: i64) -> String {
    let digits = value.to_string();
    digits
        .chars()
        .enumerate()
        .fold(String::new(), |mut result, (i, digit)| {
            if i > 0 && (digits.len() - i) % 3 == 0 {
                result.push('.');
            }
            result.push(digit);
            result
        })
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<StoreInput>,
) -> laravel::Result<Redirect> {
    store_input(&user, form).await
}

async fn store_input(user: &UserRh, form: StoreInput) -> laravel::Result<Redirect> {
    if form.notes.as_ref().is_some_and(|notes| notes.chars().count() > 1000) {
        invalid!(notes => "Catatan maksimal 1000 karakter.");
    }
    if form.document_at.parse::<laravel::time::civil::DateTime>().is_err() {
        invalid!(document_at => "Tanggal dan jam dokumen tidak valid.");
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let setting = settings(&unit)
        .await?
        .into_iter()
        .find(|s| s.id == form.cooperation_id && s.active);
    let Some(setting) = setting else {
        invalid!(cooperation_id => "Instansi tidak aktif atau tidak tersedia.");
    };
    if setting.total <= 0 || setting.total > i32::MAX as i64 {
        invalid!(cooperation_id => "Jumlah obat regulasi tidak valid.");
    }
    let medicine = format!(
        "Bandage {}, IFAKS {}, Painkiller {}",
        setting.bandage, setting.ifaks, setting.painkiller
    );
    let snapshot = serde_json::json!({"name":setting.name,"period":setting.period,"mode":setting.mode,
      "scope":setting.scope,"members":setting.members,"bandage":setting.bandage,"ifaks":setting.ifaks,"painkiller":setting.painkiller,"medicine":medicine}).to_string();
    let quota = &setting.quota;
    let bytes = match form.kta_file.bytes().await {
        Ok(bytes) => bytes,
        Err(_) => {
            invalid!(kta_file => "File KTA tidak dapat dibaca.");
        }
    };
    let compressed = match compress_document(&bytes) {
        Ok(bytes) => bytes,
        Err(_) => {
            invalid!(kta_file => "Gambar KTA tidak dapat diproses.");
        }
    };
    let original = form.kta_file.store("cooperation-kta").disk("local").await?;
    let path = original
        .rsplit_once('.')
        .map(|(stem, _)| format!("{stem}.jpg"))
        .unwrap_or_else(|| format!("{original}.jpg"));
    let disk = storage::disk("local")?;
    disk.put(&path, compressed.as_slice()).await?;
    if path != original {
        let _ = disk.delete(&original).await;
    }
    let actor = user.id as i32;
    let total = setting.total as i32;
    let result = db::transaction(async |tx| {
        let code: String = db::query!(tx, "SELECT 'GACOOP-'||to_char(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta','YYYYMMDD-HH24MISS')||'-'||{actor}::text||'-'||upper(substr(replace(gen_random_uuid()::text,'-',''),1,8)) AS code")
            .select_one().await?.or_abort(500)?.try_get("code")?;
        let record: i64 = db::query!(tx, r#"INSERT INTO secretary_file_records
          (file_code,file_category,reference_number,title,counterparty_name,document_date,document_time,
           status,keywords,description,created_by,owner_division)
          VALUES ({code},'cooperation','-',{user.full_name},{setting.name},{form.document_at}::timestamp::date,
            {form.document_at}::timestamp::time,'draft','ga_cooperation_input,cooperation_id:'||{form.cooperation_id}::text,
            {form.notes},{actor},'General Affair') RETURNING id"#)
            .select_one().await?.or_abort(500)?.try_get("id")?;
        db::query!(tx, "INSERT INTO secretary_file_record_attachments (record_id,file_path,file_name,sort_order) VALUES ({record},{path},'KTA',1)")
            .statement().await?;
        db::query!(tx, r#"INSERT INTO general_affair_cooperation_inputs
          (code,unit_code,cooperation_id,document_at,input_by,input_by_name,setting_snapshot,quota_snapshot,medicine_total,kta_path,notes)
          VALUES ({code},{unit},{form.cooperation_id},{form.document_at}::timestamp,
            {actor},{user.full_name},{snapshot}::jsonb,{quota},{total},{path},{form.notes})"#)
            .statement().await?;
        Ok(())
    }).await;
    if let Err(error) = result {
        if let Ok(disk) = storage::disk("local") {
            let _ = disk.delete(&path).await;
        }
        return Err(error);
    }
    Ok(Redirect::to("/dashboard/cooperation-inputs").with("status", "Input kerja sama berhasil disimpan."))
}

pub async fn legacy_action(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyAction>,
) -> laravel::Result<Redirect> {
    match form.action.as_str() {
        "create_record" => {
            let Some(cooperation_id) = form.cooperation_id.filter(|id| *id > 0) else {
                invalid!(cooperation_id => "Pilih instansi kerja sama.");
            };
            let Some(kta_file) = form.kta_file else {
                invalid!(kta_file => "Upload KTA wajib diisi.");
            };
            let date = form.document_date.as_deref().unwrap_or_default();
            let time = form.document_time.as_deref().unwrap_or_default();
            let document_at = format!("{date}T{}", time.get(..5).unwrap_or_default());
            store_input(
                &user,
                StoreInput {
                    cooperation_id,
                    document_at,
                    notes: form.notes,
                    kta_file,
                },
            )
            .await
        }
        "update_status" => {
            let Some(id) = form.record_id.filter(|id| *id > 0) else {
                laravel::abort!(400);
            };
            let status = match form.status.as_deref() {
                Some("draft") => "pending",
                Some("review") => "review",
                Some("active") => "active",
                Some("paid") => "paid",
                Some("archived") => "archived",
                _ => {
                    invalid!(status => "Status input kerja sama tidak valid.");
                }
            };
            if status == "paid" && !can_pay(&user) {
                laravel::abort!(403);
            }
            if !change_status(&user, id, status, true).await? {
                laravel::abort!(404);
            }
            Ok(Redirect::to("/dashboard/cooperation-inputs").with("status", "Status kerja sama diperbarui."))
        }
        "delete_record" => {
            let Some(id) = form.record_id.filter(|id| *id > 0) else {
                laravel::abort!(400);
            };
            destroy(Authenticated(user), Params(id)).await
        }
        _ => {
            laravel::abort!(400);
        }
    }
}

pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i64>,
    Valid(form): Valid<ChangeStatus>,
) -> laravel::Result<Redirect> {
    if form.status == "paid" && !can_pay(&user) {
        laravel::abort!(403);
    }
    if !change_status(&user, id, &form.status, false).await? {
        invalid!(status => "Status tidak dapat diubah dari tahap saat ini.");
    }
    Ok(Redirect::to("/dashboard/cooperation-inputs").with("status", "Status kerja sama diperbarui."))
}

async fn change_status(user: &UserRh, id: i64, status: &str, legacy: bool) -> laravel::Result<bool> {
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let actor = user.id as i32;
    let secretary_status = if status == "pending" { "draft" } else { status };
    db::transaction(async |tx| {
        let row = db::query!(
            tx,
            r#"WITH current AS (
              SELECT i.id,coalesce((SELECT CASE WHEN r.status='draft' THEN 'pending' ELSE r.status END
                FROM secretary_file_records r WHERE r.file_code=i.code AND r.file_category='cooperation'
                  AND 'ga_cooperation_input'=ANY(string_to_array(coalesce(r.keywords,''),','))),i.status) AS status
              FROM general_affair_cooperation_inputs i WHERE i.id={id} AND lower(i.unit_code)=lower({unit})
              FOR UPDATE OF i
            ) UPDATE general_affair_cooperation_inputs i SET status={status},updated_by={actor},
          updated_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
          FROM current c WHERE i.id=c.id AND
          (({legacy} AND ({status}<>'paid' OR c.status<>'archived')) OR
           (NOT {legacy} AND (({status}='review' AND c.status='pending') OR
             ({status}='paid' AND c.status IN ('pending','review'))))) RETURNING i.code"#
        )
        .select_one()
        .await?;
        let Some(row) = row else { return Ok(false) };
        let code: String = row.try_get("code")?;
        db::query!(
            tx,
            r#"UPDATE secretary_file_records SET status={secretary_status},updated_by={actor},
          paid_by=CASE WHEN {status}='paid' THEN {actor} ELSE paid_by END,
          paid_at=CASE WHEN {status}='paid' THEN CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' ELSE paid_at END
          WHERE file_code={code} AND file_category='cooperation'
            AND 'ga_cooperation_input'=ANY(string_to_array(coalesce(keywords,''),','))"#
        )
        .statement()
        .await?;
        Ok(true)
    })
    .await
}

pub async fn destroy(Authenticated(user): Authenticated<UserRh>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    if !can_delete(&user).await? {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let path = db::transaction(async |tx| {
        let row = db::query!(
            tx,
            r#"DELETE FROM general_affair_cooperation_inputs WHERE id={id}
          AND lower(unit_code)=lower({unit}) RETURNING code,kta_path"#
        )
        .select_one()
        .await?;
        let Some(row) = row else { return Ok(None) };
        let code: String = row.try_get("code")?;
        let path: Option<String> = row.try_get("kta_path")?;
        db::query!(
            tx,
            r#"DELETE FROM secretary_file_records WHERE file_code={code}
          AND file_category='cooperation'
          AND 'ga_cooperation_input'=ANY(string_to_array(coalesce(keywords,''),','))"#
        )
        .statement()
        .await?;
        Ok(Some(path))
    })
    .await?;
    let Some(path) = path else {
        laravel::abort!(404);
    };
    if let Some(path) = path.filter(|p| {
        (p.starts_with("cooperation-kta/") || p.starts_with("storage/general_affair/cooperation_inputs/"))
            && !p.contains("..")
    }) {
        let referenced = db::query!(
            "SELECT 1 AS found WHERE
          EXISTS(SELECT 1 FROM general_affair_cooperation_inputs WHERE kta_path={path})
          OR EXISTS(SELECT 1 FROM secretary_file_record_attachments WHERE file_path={path})"
        )
        .select_one()
        .await?
        .is_some();
        if !referenced {
            storage::disk("local")?.delete(&path).await?;
        }
    }
    Ok(Redirect::to("/dashboard/cooperation-inputs").with("status", "Input kerja sama dihapus."))
}

pub async fn document(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i64>,
) -> laravel::Result<FileResponse> {
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let row = db::query!(
        "SELECT kta_path FROM general_affair_cooperation_inputs WHERE id={id} AND lower(unit_code)=lower({unit})"
    )
    .select_one()
    .await?;
    let Some(row) = row else {
        laravel::abort!(404);
    };
    let path: Option<String> = row.try_get("kta_path")?;
    let Some(path) = path.filter(|p| {
        (p.starts_with("cooperation-kta/") || p.starts_with("storage/general_affair/cooperation_inputs/"))
            && !p.contains("..")
    }) else {
        laravel::abort!(404);
    };
    storage::response(&path)
}

fn compress_document(bytes: &[u8]) -> Result<Vec<u8>, image::ImageError> {
    let mut image = image::load_from_memory(bytes)?;
    if image.width() > 1600 || image.height() > 1600 {
        image = image.resize(1600, 1600, FilterType::Lanczos3);
    }
    let mut output = Vec::new();
    for quality in (65..=85).rev().step_by(5) {
        output.clear();
        JpegEncoder::new_with_quality(&mut output, quality).encode_image(&image)?;
        if output.len() <= 300 * 1024 {
            break;
        }
    }
    Ok(output)
}

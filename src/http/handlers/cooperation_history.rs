use std::collections::HashSet;

use laravel::auth::Authenticated;
use laravel::db;
use laravel::http::Download;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{OrAbort, Query};
use laravel::validation::invalid;
use serde::Serialize;

use crate::http::handlers::cooperation_settings::allowed;
use crate::models::UserRh;

#[laravel::query]
pub struct Filters {
    #[validate(one_of("week1", "week2", "week3", "week4", "month1", "custom"))]
    range: Option<String>,
    #[validate(date)]
    from: Option<String>,
    #[validate(date)]
    to: Option<String>,
    institution_id: Option<i64>,
}

#[derive(Serialize)]
struct Institution {
    id: i64,
    name: String,
}
#[derive(Serialize)]
struct Row {
    date: String,
    institution: String,
    institution_id: i64,
    member: String,
    citizen: String,
    medic: String,
    position: String,
    packages: String,
    count: i64,
    discount: i64,
    period: String,
    #[serde(skip)]
    member_id: Option<i64>,
}

fn period_label(kind: Option<&str>, key: Option<&str>) -> String {
    use chrono::Datelike;
    let key = key.unwrap_or_default().trim();
    if key.is_empty() || kind.unwrap_or_default().trim().is_empty() {
        return "-".into();
    }
    let date = match kind.unwrap_or_default().trim() {
        "daily" => chrono::NaiveDate::parse_from_str(key, "%Y-%m-%d").ok(),
        "monthly" => chrono::NaiveDate::parse_from_str(&format!("{key}-01"), "%Y-%m-%d").ok(),
        "weekly" => key.split_once("-W").and_then(|(year, week)| {
            chrono::NaiveDate::from_isoywd_opt(year.parse().ok()?, week.parse().ok()?, chrono::Weekday::Mon)
        }),
        _ => None,
    };
    match (kind.unwrap_or_default().trim(), date) {
        ("monthly", Some(day)) => day.format("%B %Y").to_string(),
        ("weekly", Some(day)) => format!(
            "{} - {}",
            day.format("%d %b %Y"),
            (day + chrono::Duration::days(6)).format("%d %b %Y")
        ),
        (_, Some(day)) if day.year() > 0 => day.format("%d %b %Y").to_string(),
        _ => key.to_owned(),
    }
}

async fn load(
    user: &UserRh,
    filters: Filters,
) -> laravel::Result<(Vec<Institution>, Vec<Row>, String, String, String, Option<i64>)> {
    if !allowed(user).await? {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let range = filters.range.unwrap_or_else(|| "week4".into());
    if range == "custom" && (filters.from.is_none() || filters.to.is_none() || filters.from > filters.to) {
        invalid!(from => "Pilih rentang tanggal yang valid.");
    }
    let from = if range == "custom" { filters.from } else { None };
    let to = if range == "custom" { filters.to } else { None };
    let dates = db::query!(
        r#"WITH clock AS (SELECT (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date AS today)
      SELECT coalesce({from}::date,CASE {range} WHEN 'week1' THEN date_trunc('week',today)::date-21
        WHEN 'week2' THEN date_trunc('week',today)::date-14 WHEN 'week3' THEN date_trunc('week',today)::date-7
        WHEN 'month1' THEN date_trunc('month',today)::date ELSE date_trunc('week',today)::date END)::text AS first,
      coalesce({to}::date,CASE {range} WHEN 'week1' THEN date_trunc('week',today)::date-15
        WHEN 'week2' THEN date_trunc('week',today)::date-8 WHEN 'week3' THEN date_trunc('week',today)::date-1
        WHEN 'month1' THEN (date_trunc('month',today)+interval '1 month - 1 day')::date
        ELSE date_trunc('week',today)::date+6 END)::text AS last FROM clock"#
    )
    .select_one()
    .await?
    .or_abort(500)?;
    let first: String = dates.try_get("first")?;
    let last: String = dates.try_get("last")?;
    let institutions = db::query!("SELECT id,institution_name FROM general_affair_cooperations WHERE lower(unit_code)=lower({unit}) ORDER BY is_active DESC,institution_name")
      .select().await?.into_iter().map(|r| -> laravel::Result<Institution> {
          Ok(Institution { id:r.try_get("id")?, name:r.try_get("institution_name")? })
      }).collect::<laravel::Result<Vec<_>>>()?;
    let id = filters.institution_id.filter(|v| *v > 0);
    let rows = db::query!(
        r#"SELECT min(s.created_at)::text AS date,c.institution_name,c.id::bigint AS institution_id,
      coalesce(nullif(trim(m.member_name),''),regexp_replace(upper(trim(coalesce(m.citizen_id,s.consumer_name))),'[^A-Z0-9]','','g')) AS member,
      regexp_replace(upper(trim(coalesce(m.citizen_id,s.consumer_name))),'[^A-Z0-9]','','g') AS citizen,
      s.cooperation_member_id::bigint AS member_id,
      s.medic_name,s.medic_jabatan,string_agg(DISTINCT s.package_name,', ' ORDER BY s.package_name) AS packages,
      count(*)::bigint AS count,sum(s.cooperation_discount_amount)::bigint AS discount,
      (array_agg(coalesce(nullif(s.cooperation_period_type,''),c.period_type) ORDER BY s.id DESC))[1] AS period_type,
      (array_agg(s.cooperation_period_key ORDER BY s.id DESC))[1] AS period_key
      FROM sales s JOIN general_affair_cooperations c ON c.id=s.cooperation_id
      LEFT JOIN general_affair_cooperation_members m ON m.id=s.cooperation_member_id
      WHERE lower(c.unit_code)=lower({unit}) AND s.cooperation_claimed_free=1
      AND s.created_at >= {first}::date AND s.created_at < {last}::date+1
      AND ({id}::bigint IS NULL OR c.id={id})
      GROUP BY s.created_at,c.id,c.institution_name,s.cooperation_member_id,m.member_name,m.citizen_id,
        s.consumer_name,s.medic_name,s.medic_jabatan
      ORDER BY min(s.created_at) DESC,c.institution_name,s.consumer_name"# 
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Row> {
        Ok(Row {
            date: r.try_get("date")?,
            institution: r.try_get("institution_name")?,
            institution_id: r.try_get("institution_id")?,
            member: r.try_get("member")?,
            citizen: r.try_get("citizen")?,
            medic: r.try_get("medic_name")?,
            position: r.try_get("medic_jabatan")?,
            packages: r.try_get("packages")?,
            count: r.try_get("count")?,
            discount: r.try_get("discount")?,
            period: period_label(r.try_get::<Option<String>>("period_type")?.as_deref(), r.try_get::<Option<String>>("period_key")?.as_deref()),
            member_id: r.try_get("member_id")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    Ok((institutions, rows, first, last, range, id))
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<Filters>,
) -> laravel::Result<Page> {
    let (institutions, rows, from, to, range, institution_id) = load(&user, filters).await?;
    let institutions_count = rows.iter().map(|r| r.institution_id).collect::<HashSet<_>>().len();
    let members_count = rows
        .iter()
        .map(|r| (r.member_id, &r.citizen))
        .collect::<HashSet<_>>()
        .len();
    let discount: i64 = rows.iter().map(|r| r.discount).sum();
    Ok(inertia::render(
        "CooperationHistory",
        props! { institutions,rows,from,to,range,institution_id,institutions_count,members_count,discount },
    ))
}

pub async fn export(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<Filters>,
) -> laravel::Result<Download> {
    let (institutions, rows, first, last, _, selected) = load(&user, filters).await?;
    let institution = institutions
        .iter()
        .find(|i| Some(i.id) == selected)
        .map(|i| i.name.as_str())
        .unwrap_or("Semua Instansi");
    let result = (|| -> Result<Vec<u8>, rust_xlsxwriter::XlsxError> {
        use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder};
        let mut book = rust_xlsxwriter::Workbook::new();
        let sheet = book.add_worksheet();
        sheet.set_name("History Paket Gratis")?;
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
        let styles = [normal.clone().set_background_color(Color::RGB(0xF8FAFC)), normal];
        let centered = styles.clone().map(|f| f.set_align(FormatAlign::Center));
        let numeric = styles
            .clone()
            .map(|f| f.set_align(FormatAlign::Right).set_num_format("#,##0"));
        sheet.merge_range(0, 0, 0, 8, "LAPORAN HISTORY PAKET GRATIS KERJASAMA", &title)?;
        let date_label = |value: &str| {
            chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d")
                .map(|d| d.format("%d %b %Y").to_string())
                .unwrap_or_else(|_| value.to_owned())
        };
        sheet.merge_range(
            1,
            0,
            1,
            8,
            &format!("Periode: {} – {}", date_label(&first), date_label(&last)),
            &subtitle,
        )?;
        sheet.merge_range(2, 0, 2, 8, &format!("Instansi: {institution}"), &subtitle)?;
        for (row, height) in [(0, 28), (1, 20), (2, 20), (3, 8), (4, 26)] {
            sheet.set_row_height(row, height)?;
        }
        for (col, label) in [
            "No",
            "Tanggal",
            "Jam",
            "Instansi",
            "Anggota",
            "Citizen ID",
            "Paket Gratis",
            "Jumlah Paket",
            "Nilai Gratis",
        ]
        .iter()
        .enumerate()
        {
            sheet.write_string_with_format(4, col as u16, *label, &header)?;
        }
        for (i, r) in rows.iter().enumerate() {
            let n = i as u32 + 5;
            let style = i % 2;
            let time = r.date.get(11..16).unwrap_or("-");
            let date = date_label(r.date.get(..10).unwrap_or("-"));
            sheet.write_number_with_format(n, 0, (i + 1) as f64, &centered[style])?;
            sheet.write_string_with_format(n, 1, &date, &centered[style])?;
            sheet.write_string_with_format(n, 2, time, &centered[style])?;
            for (col, value) in [(3, &r.institution), (4, &r.member), (5, &r.citizen), (6, &r.packages)] {
                sheet.write_string_with_format(n, col, value, &styles[style])?;
            }
            sheet.write_number_with_format(n, 7, r.count as f64, &numeric[style])?;
            sheet.write_number_with_format(n, 8, r.discount as f64, &numeric[style])?;
        }
        let summary = (rows.len() + 6) as u32;
        let summary_title = Format::new()
            .set_bold()
            .set_font_size(12)
            .set_font_color(Color::RGB(0x0F766E));
        let total_style = numeric[0].clone().set_bold().set_font_color(Color::RGB(0x047857));
        sheet.merge_range(summary, 0, summary, 2, "RINGKASAN", &summary_title)?;
        let institution_count = rows.iter().map(|r| r.institution_id).collect::<HashSet<_>>().len();
        let member_count = rows
            .iter()
            .filter(|r| r.member_id.is_some() || !r.citizen.is_empty())
            .map(|r| (r.member_id, &r.citizen))
            .collect::<HashSet<_>>()
            .len();
        for (i, (label, value)) in [
            ("Transaksi Gratis", rows.len() as i64),
            ("Instansi", institution_count as i64),
            ("Anggota Ambil", member_count as i64),
            ("Total Paket", rows.iter().map(|r| r.count).sum()),
            ("TOTAL NILAI GRATIS", rows.iter().map(|r| r.discount).sum()),
        ]
        .into_iter()
        .enumerate()
        {
            let row = summary + i as u32 + 1;
            sheet.write_string_with_format(row, 0, label, if i == 4 { &summary_title } else { &styles[1] })?;
            sheet.write_string_with_format(row, 1, ":", &centered[1])?;
            sheet.write_number_with_format(row, 2, value as f64, if i == 4 { &total_style } else { &numeric[1] })?;
        }
        sheet.set_freeze_panes(4, 0)?;
        for (col, width) in [6., 14., 10., 28., 22., 18., 40., 14., 16.].iter().enumerate() {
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
        format!(
            "history_paket_gratis_kerjasama_{}.xlsx",
            now.format("%Y-%m-%d_%H-%M-%S")
        ),
        bytes,
    ))
}

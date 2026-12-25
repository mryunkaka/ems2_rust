use laravel::auth::Authenticated;
use laravel::db;
use laravel::http::Download;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{OrAbort, Params, Query};
use laravel::session::Session;
use laravel::storage::{self, FileResponse};
use serde::Serialize;
use serde_json::Value;

use crate::http::handlers::forensic_access::permissions;
use crate::models::UserRh;

#[derive(Serialize)]
struct Medic {
    id: i32,
    name: String,
    position: String,
    batch: Option<i32>,
    status: String,
    status_detail: String,
    promotion: Option<String>,
    tenure: i32,
    plastic: bool,
    minor: bool,
    major: bool,
    visum: bool,
    visum_link: bool,
    class: String,
    certificates: String,
    certificate_detail: String,
}

fn display_date(value: Option<&str>) -> String {
    let Some(date) = value.and_then(|v| chrono::NaiveDate::parse_from_str(v, "%Y-%m-%d").ok()) else {
        return "-".into();
    };
    let months = [
        "Januari",
        "Februari",
        "Maret",
        "April",
        "Mei",
        "Juni",
        "Juli",
        "Agustus",
        "September",
        "Oktober",
        "November",
        "Desember",
    ];
    use chrono::Datelike;
    format!("{} {} {}", date.day(), months[date.month0() as usize], date.year())
}

async fn load_medics(user: &UserRh, unit: &str, position: Option<&str>) -> laravel::Result<Vec<Medic>> {
    if !permissions(user).await?.can_view_forensic_medics {
        laravel::abort!(403);
    }
    let rows = db::query!(r#"SELECT id,full_name,position,batch,
        CASE WHEN coalesce(is_active,0)<>1 THEN CASE WHEN resigned_at IS NOT NULL OR nullif(trim(resign_reason),'') IS NOT NULL
          THEN 'Resigned' ELSE 'Inactive' END
          WHEN cuti_status='active' AND cuti_start_date<=cuti_end_date
            AND (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date < cuti_start_date THEN 'Scheduled Leave'
          WHEN cuti_status='active' AND (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date BETWEEN cuti_start_date AND cuti_end_date
            THEN 'On Leave' ELSE 'Available' END AS status,
        cuti_start_date::text AS leave_start,cuti_end_date::text AS leave_end,resigned_at::date::text AS resigned,
        snap.source_fields::text AS snapshot_source,snap.local_fields::text AS snapshot_local,
        jsonb_build_object(
          'tanggal_masuk',tanggal_masuk::text,'tanggal_naik_paramedic',tanggal_naik_paramedic::text,
          'tanggal_naik_co_asst',tanggal_naik_co_asst::text,'tanggal_naik_dokter',tanggal_naik_dokter::text,
          'tanggal_naik_dokter_spesialis',tanggal_naik_dokter_spesialis::text,
          'sertifikat_operasi_plastik',nullif(trim(sertifikat_operasi_plastik),'') IS NOT NULL,
          'sertifikat_operasi_kecil',nullif(trim(sertifikat_operasi_kecil),'') IS NOT NULL,
          'sertifikat_operasi_besar',nullif(trim(sertifikat_operasi_besar),'') IS NOT NULL,
          'sertifikat_class_paramedic',nullif(trim(sertifikat_class_paramedic),'') IS NOT NULL,
          'sertifikat_class_co_asst',nullif(trim(sertifikat_class_co_asst),'') IS NOT NULL,
          'file_visum',nullif(trim(file_visum),'') IS NOT NULL,
          'file_ktp',nullif(trim(file_ktp),'') IS NOT NULL,'file_kta',nullif(trim(file_kta),'') IS NOT NULL,
          'file_skb',nullif(trim(file_skb),'') IS NOT NULL)::text AS local_values,
        nullif(trim(file_visum),'') IS NOT NULL AS visum_link
        FROM user_rh LEFT JOIN ems2_forensic_medics_snapshots snap ON snap.local_id=user_rh.id
        WHERE lower(coalesce(unit_code,'roxwood'))=lower({unit})
          AND position IN ('trainee','paramedic','co_asst','general_practitioner','specialist')
          AND ({position}::text IS NULL OR position={position})
        ORDER BY is_active DESC,full_name ASC,id ASC"#).select().await?;
    rows.into_iter()
        .map(|r| -> laravel::Result<Medic> {
            let position: String = r.try_get("position")?;
            let status: String = r.try_get("status")?;
            let start: Option<String> = r.try_get("leave_start")?;
            let end: Option<String> = r.try_get("leave_end")?;
            let resigned: Option<String> = r.try_get("resigned")?;
            let status_detail = match status.as_str() {
                "Resigned" => format!("Resign {}", display_date(resigned.as_deref())),
                "Inactive" => "Tidak aktif".into(),
                "Scheduled Leave" => format!("Mulai {}", display_date(start.as_deref())),
                "On Leave" => format!("{} - {}", display_date(start.as_deref()), display_date(end.as_deref())),
                _ => "Aktif dan tersedia".into(),
            };
            let local: Value = serde_json::from_str(&r.try_get::<String>("local_values")?).unwrap_or_default();
            let source: Value = r
                .try_get::<Option<String>>("snapshot_source")?
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
            let baseline: Value = r
                .try_get::<Option<String>>("snapshot_local")?
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
            let field = |key: &str| {
                if baseline.get(key).is_some() && baseline.get(key) == local.get(key) {
                    source.get(key).or_else(|| local.get(key))
                } else {
                    local.get(key)
                }
            };
            let present = |key: &str| field(key).and_then(Value::as_bool).unwrap_or(false);
            let plastic = present("sertifikat_operasi_plastik");
            let minor = present("sertifikat_operasi_kecil");
            let major = present("sertifikat_operasi_besar");
            let paramedic = present("sertifikat_class_paramedic");
            let assistant = present("sertifikat_class_co_asst");
            let visum = present("file_visum");
            let visum_link = visum && r.try_get::<bool>("visum_link")?;
            let dates: &[&str] = match position.as_str() {
                "paramedic" => &["tanggal_naik_paramedic", "tanggal_masuk"],
                "co_asst" => &["tanggal_naik_co_asst", "tanggal_naik_paramedic", "tanggal_masuk"],
                "general_practitioner" => &["tanggal_naik_dokter", "tanggal_naik_co_asst", "tanggal_masuk"],
                "specialist" => &["tanggal_naik_dokter_spesialis", "tanggal_naik_dokter", "tanggal_masuk"],
                _ => &["tanggal_masuk"],
            };
            let promotion = dates
                .iter()
                .find_map(|key| field(key).and_then(Value::as_str))
                .and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
            let today = chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now())
                .with_timezone(&chrono::FixedOffset::east_opt(7 * 3600).unwrap())
                .date_naive();
            let tenure = promotion
                .map(|date| (today - date).num_days().max(0) as i32)
                .unwrap_or(0);
            let mut requirements = vec![
                ("KTP", present("file_ktp")),
                ("KTA", present("file_kta")),
                ("SKB", present("file_skb")),
            ];
            if position != "trainee" {
                requirements.push(("Class Paramedic", paramedic));
            }
            if matches!(position.as_str(), "co_asst" | "general_practitioner" | "specialist") {
                requirements.push(("Class Co. Asst", assistant));
            }
            if matches!(position.as_str(), "general_practitioner" | "specialist") {
                requirements.push(("Operasi Kecil", minor));
            }
            if position == "specialist" {
                requirements.extend([
                    ("Operasi Besar", major),
                    ("Operasi Plastik", plastic),
                    ("Sertifikasi Visum", visum),
                ]);
            }
            let missing: Vec<_> = requirements
                .iter()
                .filter(|(_, present)| !present)
                .map(|(label, _)| *label)
                .collect();
            let (certificates, certificate_detail) = if missing.is_empty() {
                ("Lengkap".into(), format!("{} syarat terpenuhi", requirements.len()))
            } else {
                ("Belum Lengkap".into(), format!("Kurang: {}", missing.join(", ")))
            };
            let class = match position.as_str() {
                "trainee" => "Not Required",
                "paramedic" if paramedic => "Completed",
                "paramedic" => "Not Yet",
                _ if assistant => "Completed",
                _ => "Not Yet",
            }
            .into();
            Ok(Medic {
                id: r.try_get("id")?,
                name: r.try_get("full_name")?,
                position,
                batch: r.try_get("batch")?,
                status,
                status_detail,
                promotion: promotion.map(|date| date.to_string()),
                tenure,
                plastic,
                minor,
                major,
                visum,
                visum_link,
                class,
                certificates,
                certificate_detail,
            })
        })
        .collect()
}

#[laravel::query]
pub struct UnitFilters {
    #[validate(one_of("trainee", "paramedic", "co_asst", "general_practitioner", "specialist"))]
    position: Option<String>,
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<UnitFilters>,
    session: Session,
) -> laravel::Result<Page> {
    let (unit, can_choose_unit) =
        crate::http::unit_scope::selected_in_session(&user, filters.unit.as_deref(), &session, true).await?;
    let medics = load_medics(&user, &unit, None).await?;
    let position = filters.position.unwrap_or_default();
    Ok(inertia::render(
        "ForensicMedics",
        props! {medics, unit, can_choose_unit, position},
    ))
}

#[laravel::query]
pub struct ExportFilters {
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
    position: Option<String>,
}

struct ExportMedic {
    name: String,
    position: String,
    status: String,
    promotion: Option<String>,
    tenure: Option<i32>,
    plastic: bool,
    minor: bool,
    major: bool,
    class: String,
    certificates: String,
}

pub async fn export(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<ExportFilters>,
    session: Session,
) -> laravel::Result<Download> {
    let position = filters
        .position
        .as_deref()
        .map(super::promotion_requests::normalize_position)
        .filter(|p| {
            matches!(
                p.as_str(),
                "trainee" | "paramedic" | "co_asst" | "general_practitioner" | "specialist"
            )
        });
    let (unit, _) =
        crate::http::unit_scope::selected_in_session(&user, filters.unit.as_deref(), &session, false).await?;
    let medics: Vec<_> = load_medics(&user, &unit, position.as_deref())
        .await?
        .into_iter()
        .map(|m| {
            let label = match m.position.as_str() {
                "trainee" => "Trainee",
                "paramedic" => "Paramedic",
                "co_asst" => "Co. Asst",
                "general_practitioner" => "Dokter Umum",
                _ => "Dokter Spesialis",
            };
            ExportMedic {
                name: m.name,
                position: label.into(),
                status: m.status,
                promotion: m.promotion,
                tenure: Some(m.tenure),
                plastic: m.plastic,
                minor: m.minor,
                major: m.major,
                class: m.class,
                certificates: if m.certificates == "Lengkap" {
                    m.certificates
                } else {
                    format!("{}: {}", m.certificates, m.certificate_detail)
                },
            }
        })
        .collect();
    let bytes = match forensic_workbook(&medics) {
        Ok(bytes) => bytes,
        Err(_) => {
            laravel::abort!(500);
        }
    };
    let now = chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now())
        .with_timezone(&chrono::FixedOffset::east_opt(7 * 3600).unwrap());
    let slug = position.as_deref().unwrap_or("semua");
    Ok(Download::new(
        format!("forensic_medis_{slug}_{}.xlsx", now.format("%Y-%m-%d_%H-%M-%S")),
        bytes,
    ))
}

pub async fn visum(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    Query(filters): Query<ExportFilters>,
    session: Session,
) -> laravel::Result<FileResponse> {
    if !permissions(&user).await?.can_view_forensic_medics {
        laravel::abort!(403);
    }
    let (unit, _) =
        crate::http::unit_scope::selected_in_session(&user, filters.unit.as_deref(), &session, false).await?;
    let row = db::query!("SELECT file_visum FROM user_rh WHERE id={id} AND lower(coalesce(unit_code,'roxwood'))=lower({unit}) AND position IN ('trainee','paramedic','co_asst','general_practitioner','specialist')")
        .select_one().await?.or_abort(404)?;
    let path: Option<String> = row.try_get("file_visum")?;
    let path = path
        .filter(|p| {
            p.starts_with("storage/")
                && !p.contains('\\')
                && !p.split('/').any(|part| part.is_empty() || part == "." || part == "..")
        })
        .or_abort(404)?;
    if !storage::exists(&path).await? {
        laravel::abort!(404);
    }
    storage::response(&path)
}

fn forensic_workbook(medics: &[ExportMedic]) -> Result<Vec<u8>, rust_xlsxwriter::XlsxError> {
    use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder};
    let mut workbook = rust_xlsxwriter::Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.set_name("Forensic Medics")?;
    let header = Format::new()
        .set_bold()
        .set_font_color(Color::White)
        .set_background_color(Color::RGB(0x0F766E))
        .set_align(FormatAlign::Center)
        .set_border(FormatBorder::Thin);
    let normal = Format::new().set_border(FormatBorder::Thin);
    let leave = normal
        .clone()
        .set_background_color(Color::RGB(0xFEF3C7))
        .set_font_color(Color::RGB(0x78350F));
    let resigned = normal
        .clone()
        .set_background_color(Color::RGB(0xFEE2E2))
        .set_font_color(Color::RGB(0x7F1D1D));
    for (col, title) in [
        "No",
        "Name",
        "Position",
        "Status",
        "Promotion Date",
        "Tenure (Days)",
        "Plastic Surgery",
        "Minor Surgery",
        "Major Surgery",
        "Medical Class",
        "Certificate Status",
    ]
    .iter()
    .enumerate()
    {
        sheet.write_string_with_format(0, col as u16, *title, &header)?;
    }
    for (i, medic) in medics.iter().enumerate() {
        let row = (i + 1) as u32;
        let format = match medic.status.as_str() {
            "Resigned" => &resigned,
            "On Leave" | "Scheduled Leave" => &leave,
            _ => &normal,
        };
        sheet.write_number_with_format(row, 0, (i + 1) as f64, format)?;
        for (col, value) in [
            (1, medic.name.as_str()),
            (2, medic.position.as_str()),
            (3, medic.status.as_str()),
            (4, &indonesian_short_date(medic.promotion.as_deref())),
            (6, if medic.plastic { "Completed" } else { "Not Yet" }),
            (7, if medic.minor { "Completed" } else { "Not Yet" }),
            (8, if medic.major { "Completed" } else { "Not Yet" }),
            (9, medic.class.as_str()),
            (10, medic.certificates.as_str()),
        ] {
            sheet.write_string_with_format(row, col, value, format)?;
        }
        if let Some(tenure) = medic.tenure {
            sheet.write_number_with_format(row, 5, tenure as f64, format)?;
        } else {
            sheet.write_number_with_format(row, 5, 0.0, format)?;
        }
    }
    sheet.set_freeze_panes(1, 0)?;
    sheet.autofit();
    workbook.save_to_buffer()
}

fn indonesian_short_date(value: Option<&str>) -> String {
    use chrono::{Datelike, NaiveDate};
    let Some(date) = value.and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()) else {
        return "-".into();
    };
    let months = [
        "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
    ];
    format!(
        "{:02} {} {:02}",
        date.day(),
        months[date.month0() as usize],
        date.year().rem_euclid(100)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Read};

    #[test]
    fn export_uses_certificate_status_and_source_columns() {
        let bytes = forensic_workbook(&[ExportMedic {
            name: "QA Medic".into(),
            position: "Trainee".into(),
            status: "Resigned".into(),
            promotion: Some("2026-04-03".into()),
            tenure: Some(42),
            plastic: false,
            minor: false,
            major: false,
            class: "Not Required".into(),
            certificates: "Belum Lengkap: KTP".into(),
        }])
        .unwrap();
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut strings = String::new();
        archive
            .by_name("xl/sharedStrings.xml")
            .unwrap()
            .read_to_string(&mut strings)
            .unwrap();
        for value in [
            "Certificate Status",
            "Not Required",
            "Belum Lengkap: KTP",
            "03 Apr 26",
            "Resigned",
        ] {
            assert!(strings.contains(value), "{value}");
        }
    }
}

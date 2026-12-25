use laravel::auth::Authenticated;
use laravel::db;
use laravel::http::Download;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{OrAbort, Params, Query, Redirect, Valid};
use laravel::validation::invalid;
use serde::Serialize;

use crate::models::UserRh;

#[derive(Serialize)]
struct MedicOperations {
    id: i32,
    name: String,
    position: Option<String>,
    dpjp_major: i64,
    dpjp_minor: i64,
    assistant_major: i64,
    assistant_minor: i64,
    records: i64,
}

#[laravel::query]
pub struct OperationsView {
    #[validate(one_of("local", "source"))]
    view: Option<String>,
    #[validate(max_length(200))]
    search: Option<String>,
}

#[derive(serde::Deserialize)]
struct OperationsSnapshot {
    summary: Vec<Vec<String>>,
    details: Vec<Vec<String>>,
    summary_ids: Vec<i32>,
    detail_user_ids: Vec<i32>,
    local_record_ids: Vec<Option<i32>>,
    captured_at: String,
}

async fn source_snapshot(unit: &str) -> laravel::Result<Option<OperationsSnapshot>> {
    let row = db::query!("SELECT summary_rows::text AS summary, detail_rows::text AS details, summary_ids::text AS summary_ids, detail_user_ids::text AS detail_user_ids, local_record_ids::text AS local_record_ids, captured_at::text AS captured_at FROM specialist_operation_snapshots WHERE lower(unit_code)=lower({unit})")
        .select_one().await?;
    let Some(row) = row else { return Ok(None) };
    let summary: String = row.try_get("summary")?;
    let details: String = row.try_get("details")?;
    let summary_ids: String = row.try_get("summary_ids")?;
    let detail_user_ids: String = row.try_get("detail_user_ids")?;
    let local_record_ids: String = row.try_get("local_record_ids")?;
    Ok(Some(OperationsSnapshot {
        summary: serde_json::from_str(&summary).unwrap_or_default(),
        details: serde_json::from_str(&details).unwrap_or_default(),
        summary_ids: serde_json::from_str(&summary_ids).unwrap_or_default(),
        detail_user_ids: serde_json::from_str(&detail_user_ids).unwrap_or_default(),
        local_record_ids: serde_json::from_str(&local_record_ids).unwrap_or_default(),
        captured_at: row.try_get("captured_at")?,
    }))
}

fn filter_snapshot(snapshot: OperationsSnapshot, search: Option<&str>) -> OperationsSnapshot {
    use std::collections::{HashMap, HashSet};
    let needle = search.unwrap_or_default().trim().to_lowercase();
    if needle.is_empty()
        || snapshot.detail_user_ids.len() != snapshot.details.len()
        || snapshot.summary_ids.len() != snapshot.summary.len()
    {
        return snapshot;
    }
    let mut details = Vec::new();
    let mut detail_user_ids = Vec::new();
    let mut local_record_ids = Vec::new();
    let mut counts: HashMap<i32, (Vec<i64>, HashSet<(String, String)>)> = HashMap::new();
    for (index, row) in snapshot.details.iter().enumerate() {
        if row.len() != 8
            || ![2, 3, 4, 5, 6, 7]
                .iter()
                .map(|&i| row[i].as_str())
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase()
                .contains(&needle)
        {
            continue;
        }
        let id = snapshot.detail_user_ids[index];
        let (buckets, keys) = counts.entry(id).or_insert_with(|| (vec![0; 4], HashSet::new()));
        let bucket = match (row[5].as_str(), row[6].as_str()) {
            ("DPJP", "Mayor") => 0,
            ("DPJP", _) => 1,
            (_, "Mayor") => 2,
            _ => 3,
        };
        buckets[bucket] += 1;
        keys.insert((row[2].clone(), row[5].clone()));
        let mut row = row.clone();
        row[0] = (details.len() + 1).to_string();
        details.push(row);
        detail_user_ids.push(id);
        local_record_ids.push(snapshot.local_record_ids.get(index).copied().flatten());
    }
    let mut summary: Vec<_> = snapshot
        .summary
        .iter()
        .zip(&snapshot.summary_ids)
        .filter_map(|(row, id)| {
            let (b, keys) = counts.get(id)?;
            if row.len() != 11 {
                return None;
            }
            Some((*id, row[1].clone(), row[2].clone(), b.clone(), keys.len()))
        })
        .collect();
    summary.sort_by(|a, b| {
        b.3.iter()
            .sum::<i64>()
            .cmp(&a.3.iter().sum::<i64>())
            .then_with(|| a.1.cmp(&b.1))
    });
    let mut summary_ids = Vec::new();
    let summary = summary
        .into_iter()
        .enumerate()
        .map(|(i, (id, name, position, b, records))| {
            summary_ids.push(id);
            vec![
                (i + 1).to_string(),
                name,
                position,
                b[0].to_string(),
                b[1].to_string(),
                b[2].to_string(),
                b[3].to_string(),
                (b[0] + b[1]).to_string(),
                (b[2] + b[3]).to_string(),
                b.iter().sum::<i64>().to_string(),
                records.to_string(),
            ]
        })
        .collect();
    OperationsSnapshot {
        summary,
        details,
        summary_ids,
        detail_user_ids,
        local_record_ids,
        captured_at: snapshot.captured_at,
    }
}

fn snapshot_medics(snapshot: &OperationsSnapshot) -> Vec<MedicOperations> {
    snapshot
        .summary
        .iter()
        .filter(|r| r.len() == 11)
        .enumerate()
        .map(|(i, r)| MedicOperations {
            id: snapshot.summary_ids.get(i).copied().unwrap_or((i + 1) as i32),
            name: r[1].clone(),
            position: Some(r[2].clone()),
            dpjp_major: r[3].parse().unwrap_or(0),
            dpjp_minor: r[4].parse().unwrap_or(0),
            assistant_major: r[5].parse().unwrap_or(0),
            assistant_minor: r[6].parse().unwrap_or(0),
            records: r[10].parse().unwrap_or(0),
        })
        .collect()
}

#[derive(Serialize)]
struct Finding {
    id: i64,
    record: i32,
    code: String,
    subject: Option<String>,
    source: String,
    severity: String,
    finding: String,
    recommendation: Option<String>,
    reference_title: Option<String>,
    reference_location: Option<String>,
    reference_url: Option<String>,
    status: String,
    created: String,
}
async fn can_validate(user: &UserRh) -> laravel::Result<bool> {
    if user.is_programmer_roxwood() {
        return Ok(true);
    }
    let id = user.id as i32;
    let division = db::query!("SELECT division FROM user_rh WHERE id={id}")
        .select_one()
        .await?
        .and_then(|r| r.try_get::<Option<String>>("division").ok().flatten())
        .unwrap_or_default();
    let division = crate::http::middleware::normalize_division(&division);
    Ok(crate::http::middleware::can_access(&division, "medical affair"))
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(view): Query<OperationsView>,
) -> laravel::Result<Page> {
    if !can_validate(&user).await? {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".to_owned());
    let source = view.view.as_deref() != Some("local");
    let search = view.search.clone().unwrap_or_default();
    let snapshot = source_snapshot(&unit)
        .await?
        .map(|s| filter_snapshot(s, view.search.as_deref()));
    let captured_at = snapshot.as_ref().map(|s| s.captured_at.clone());
    let medics = if source {
        snapshot.as_ref().map(snapshot_medics).unwrap_or_default()
    } else {
        load_medics(&unit).await?
    };
    let source_details = if source {
        snapshot.as_ref().map(|s| s.details.clone()).unwrap_or_default()
    } else {
        Vec::new()
    };
    let source_detail_user_ids = if source {
        snapshot.as_ref().map(|s| s.detail_user_ids.clone()).unwrap_or_default()
    } else {
        Vec::new()
    };
    let source_local_record_ids = if source {
        snapshot
            .as_ref()
            .map(|s| s.local_record_ids.clone())
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let counts = db::query!(
        r#"SELECT COUNT(DISTINCT record_id)::bigint AS records FROM (
        SELECT r.id AS record_id FROM medical_records r JOIN user_rh u ON u.id = r.doctor_id
        WHERE COALESCE(r.visibility_scope, 'standard') = 'standard'
          AND LOWER(COALESCE(u.unit_code, 'roxwood')) = LOWER({unit}) AND r.operasi_type IN ('major','minor')
        UNION ALL
        SELECT r.id FROM medical_records r JOIN user_rh u ON u.id=r.assistant_id
        WHERE COALESCE(r.visibility_scope, 'standard')='standard'
          AND LOWER(COALESCE(u.unit_code,'roxwood'))=LOWER({unit}) AND r.operasi_type IN ('major','minor')
          AND NOT EXISTS(SELECT 1 FROM medical_record_assistants a WHERE a.medical_record_id=r.id)
        UNION ALL
        SELECT r.id FROM medical_records r JOIN medical_record_assistants a ON a.medical_record_id = r.id
          JOIN user_rh u ON u.id = a.assistant_user_id
        WHERE COALESCE(r.visibility_scope, 'standard') = 'standard'
          AND LOWER(COALESCE(u.unit_code, 'roxwood')) = LOWER({unit}) AND r.operasi_type IN ('major','minor')
      ) related"#
    )
    .select_one()
    .await?;
    let local_records: i64 = match counts {
        Some(row) => row.try_get("records")?,
        None => 0,
    };
    let records = if source {
        source_details
            .iter()
            .filter_map(|r| r.get(2))
            .filter(|s| !s.is_empty())
            .collect::<std::collections::HashSet<_>>()
            .len() as i64
    } else {
        local_records
    };
    if can_validate(&user).await? {
        crate::actions::medical_record_validation::refresh(&unit).await?;
    }
    let can_validate = can_validate(&user).await?;
    let (ai_enabled, ai_clear_count) = if can_validate {
        let row = db::query!(
            r#"SELECT
            EXISTS(SELECT 1 FROM system_ai_settings WHERE is_enabled=1 AND
              ((provider='gemini' AND coalesce(gemini_api_key,'')<>'') OR
               (provider='openai_compatible' AND coalesce(custom_api_key,'')<>'')))
            AND coalesce((SELECT is_enabled FROM system_api_controls WHERE control_key='all_external_apis'),1)=1
            AND coalesce((SELECT is_enabled FROM system_api_controls WHERE control_key='ai_providers'),1)=1 AS enabled,
            (SELECT count(*) FROM medical_record_validation_findings f
              JOIN medical_records r ON r.id=f.medical_record_id
              LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by
              WHERE f.source='ai' AND f.rule_key='ai_v2_completed' AND f.status='resolved'
              AND coalesce(r.visibility_scope,'standard')='standard'
              AND lower(coalesce(d.unit_code,c.unit_code,'roxwood'))=lower({unit})
              AND r.created_at >= ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - 7)
              AND NOT EXISTS (SELECT 1 FROM medical_record_validation_findings x WHERE x.medical_record_id=r.id
                AND x.source='ai' AND x.rule_key LIKE 'ai_v2_%' AND x.status='pending')) AS cleared
        "#
        )
        .select_one()
        .await?
        .unwrap();
        (row.try_get::<bool>("enabled")?, row.try_get::<i64>("cleared")?)
    } else {
        (false, 0)
    };
    let findings = if !can_validate {
        Vec::new()
    } else {
        db::query!("SELECT f.id,f.medical_record_id,COALESCE(r.record_code,'MR-'||r.id::text) AS record_code,COALESCE(u.full_name,'Tenaga medis') AS full_name,f.source,f.severity,f.finding,f.recommendation,f.reference_title,f.reference_location,f.reference_url,f.status,f.created_at::text AS created FROM medical_record_validation_findings f JOIN medical_records r ON r.id=f.medical_record_id LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by LEFT JOIN user_rh u ON u.id=f.subject_user_id WHERE COALESCE(r.visibility_scope,'standard')='standard' AND lower(COALESCE(d.unit_code,c.unit_code,'roxwood'))=lower({unit}) AND f.status='pending' AND r.created_at >= ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - 7) ORDER BY f.created_at DESC LIMIT 500")
        .select().await?.into_iter().map(|r| -> laravel::Result<Finding> {
            Ok(Finding{id:r.try_get("id")?,record:r.try_get("medical_record_id")?,code:r.try_get("record_code")?,
                subject:r.try_get("full_name")?,source:r.try_get("source")?,severity:r.try_get("severity")?,
                finding:r.try_get("finding")?,recommendation:r.try_get("recommendation")?,reference_title:r.try_get("reference_title")?,reference_location:r.try_get("reference_location")?,reference_url:r.try_get("reference_url")?,status:r.try_get("status")?,created:r.try_get("created")?})
        }).collect::<laravel::Result<Vec<_>>>()?
    };
    Ok(inertia::render(
        "SpecialistOperations",
        props! { medics, records, findings, source, search, source_details, source_detail_user_ids, source_local_record_ids, captured_at, ai_enabled, ai_clear_count, can_validate },
    ))
}

async fn load_medics(unit: &str) -> laravel::Result<Vec<MedicOperations>> {
    let rows = db::query!(
        r#"WITH participation AS (
          SELECT id AS record_id, doctor_id AS user_id, operasi_type, 'dpjp' AS role
          FROM medical_records WHERE doctor_id IS NOT NULL AND COALESCE(visibility_scope, 'standard') = 'standard'
          UNION ALL
          SELECT r.id, a.assistant_user_id, r.operasi_type, 'assistant'
          FROM medical_record_assistants a JOIN medical_records r ON r.id = a.medical_record_id
          WHERE COALESCE(r.visibility_scope, 'standard') = 'standard'
          UNION ALL
          SELECT r.id,r.assistant_id,r.operasi_type,'assistant'
          FROM medical_records r WHERE r.assistant_id IS NOT NULL AND COALESCE(r.visibility_scope,'standard')='standard'
            AND NOT EXISTS(SELECT 1 FROM medical_record_assistants a WHERE a.medical_record_id=r.id)
        )
        SELECT u.id, u.full_name, u.position,
          COUNT(*) FILTER (WHERE p.role = 'dpjp' AND p.operasi_type = 'major')::bigint AS dpjp_major,
          COUNT(*) FILTER (WHERE p.role = 'dpjp' AND p.operasi_type = 'minor')::bigint AS dpjp_minor,
          COUNT(*) FILTER (WHERE p.role = 'assistant' AND p.operasi_type = 'major')::bigint AS assistant_major,
          COUNT(*) FILTER (WHERE p.role = 'assistant' AND p.operasi_type = 'minor')::bigint AS assistant_minor,
          COUNT(DISTINCT p.record_id)::bigint AS records
        FROM participation p JOIN user_rh u ON u.id = p.user_id
        WHERE LOWER(COALESCE(u.unit_code, 'roxwood')) = LOWER({unit})
          AND p.operasi_type IN ('major', 'minor')
        GROUP BY u.id, u.full_name, u.position ORDER BY u.full_name"#
    )
    .select()
    .await?;
    let medics = rows
        .into_iter()
        .map(|r| -> laravel::Result<MedicOperations> {
            Ok(MedicOperations {
                id: r.try_get("id")?,
                name: r.try_get("full_name")?,
                position: r.try_get("position")?,
                dpjp_major: r.try_get("dpjp_major")?,
                dpjp_minor: r.try_get("dpjp_minor")?,
                assistant_major: r.try_get("assistant_major")?,
                assistant_minor: r.try_get("assistant_minor")?,
                records: r.try_get("records")?,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;
    Ok(medics)
}

pub async fn export(
    Authenticated(user): Authenticated<UserRh>,
    Query(view): Query<OperationsView>,
) -> laravel::Result<Download> {
    export_operations(&user, view).await
}

pub async fn legacy_export(
    Authenticated(user): Authenticated<UserRh>,
    Query(mut view): Query<OperationsView>,
) -> laravel::Result<Download> {
    view.view = Some("source".into());
    export_operations(&user, view).await
}

async fn export_operations(user: &UserRh, view: OperationsView) -> laravel::Result<Download> {
    if !can_validate(user).await? {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    if view.view.as_deref() != Some("local") {
        let Some(snapshot) = source_snapshot(&unit).await? else {
            laravel::abort!(404);
        };
        let snapshot = filter_snapshot(snapshot, view.search.as_deref());
        let bytes = source_workbook(&snapshot, view.search.as_deref());
        let Ok(bytes) = bytes else {
            laravel::abort!(500);
        };
        let now = chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now())
            .with_timezone(&chrono::FixedOffset::east_opt(7 * 3600).unwrap());
        return Ok(Download::new(
            format!("rekap_operasi_medis_{}.xlsx", now.format("%Y-%m-%d_%H-%M-%S")),
            bytes,
        ));
    }
    let medics = load_medics(&unit).await?;
    let details = db::query!(r#"WITH participation AS (
      SELECT id AS record_id,doctor_id AS user_id,'DPJP' AS role FROM medical_records WHERE doctor_id IS NOT NULL
      UNION ALL SELECT medical_record_id,assistant_user_id,'Asisten' FROM medical_record_assistants
      UNION ALL SELECT id,assistant_id,'Asisten' FROM medical_records r WHERE assistant_id IS NOT NULL
        AND NOT EXISTS(SELECT 1 FROM medical_record_assistants a WHERE a.medical_record_id=r.id)
    ) SELECT u.full_name,p.role,r.record_code,r.patient_name,r.operasi_type,r.jenis_operasi,r.created_at::text AS created
      FROM participation p JOIN medical_records r ON r.id=p.record_id JOIN user_rh u ON u.id=p.user_id
      WHERE coalesce(r.visibility_scope,'standard')='standard' AND lower(coalesce(u.unit_code,'roxwood'))=lower({unit})
      AND r.operasi_type IN ('major','minor') ORDER BY u.full_name,r.created_at DESC,r.id DESC"#).select().await?;
    let mut detail_rows = Vec::new();
    for r in details {
        detail_rows.push((
            r.try_get::<String>("full_name")?,
            r.try_get::<String>("role")?,
            r.try_get::<Option<String>>("record_code")?,
            r.try_get::<Option<String>>("patient_name")?,
            r.try_get::<Option<String>>("operasi_type")?,
            r.try_get::<Option<String>>("jenis_operasi")?,
            r.try_get::<Option<String>>("created")?,
        ));
    }
    let result = (|| -> Result<Vec<u8>, rust_xlsxwriter::XlsxError> {
        let mut workbook = rust_xlsxwriter::Workbook::new();
        let sheet = workbook.add_worksheet();
        sheet.set_name("Rekap Operasi")?;
        sheet.write_string(0, 0, "Rekap Operasi Medis")?;
        for (col, title) in [
            "No",
            "Tenaga Medis",
            "Jabatan",
            "DPJP Mayor",
            "DPJP Minor",
            "Asisten Mayor",
            "Asisten Minor",
            "Total DPJP",
            "Total Asisten",
            "Total Operasi",
            "Rekam Medis",
        ]
        .iter()
        .enumerate()
        {
            sheet.write_string(3, col as u16, *title)?;
        }
        for (i, m) in medics.iter().enumerate() {
            let row = (i + 4) as u32;
            sheet.write_number(row, 0, (i + 1) as f64)?;
            sheet.write_string(row, 1, &m.name)?;
            sheet.write_string(row, 2, m.position.as_deref().unwrap_or(""))?;
            for (col, n) in [
                (3, m.dpjp_major),
                (4, m.dpjp_minor),
                (5, m.assistant_major),
                (6, m.assistant_minor),
                (7, m.dpjp_major + m.dpjp_minor),
                (8, m.assistant_major + m.assistant_minor),
                (9, m.dpjp_major + m.dpjp_minor + m.assistant_major + m.assistant_minor),
                (10, m.records),
            ] {
                sheet.write_number(row, col, n as f64)?;
            }
        }
        sheet.set_freeze_panes(4, 0)?;
        sheet.autofit();
        let sheet = workbook.add_worksheet();
        sheet.set_name("Detail Rekam Medis")?;
        for (col, title) in [
            "Tenaga Medis",
            "Peran",
            "No. Rekam Medis",
            "Pasien",
            "Jenis",
            "Operasi",
            "Tanggal",
        ]
        .iter()
        .enumerate()
        {
            sheet.write_string(0, col as u16, *title)?;
        }
        for (i, (name, role, code, patient, kind, operation, created)) in detail_rows.iter().enumerate() {
            for (col, value) in [
                (0, name.as_str()),
                (1, role.as_str()),
                (2, code.as_deref().unwrap_or("")),
                (3, patient.as_deref().unwrap_or("")),
                (4, kind.as_deref().unwrap_or("")),
                (5, operation.as_deref().unwrap_or("")),
                (6, created.as_deref().unwrap_or("")),
            ] {
                sheet.write_string((i + 1) as u32, col, value)?;
            }
        }
        sheet.set_freeze_panes(1, 0)?;
        sheet.autofit();
        workbook.save_to_buffer()
    })();
    let Ok(bytes) = result else {
        laravel::abort!(500);
    };
    Ok(Download::new("rekap-operasi-medis.xlsx", bytes))
}

fn source_workbook(snapshot: &OperationsSnapshot, search: Option<&str>) -> Result<Vec<u8>, rust_xlsxwriter::XlsxError> {
    use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder};
    let mut workbook = rust_xlsxwriter::Workbook::new();
    let title_format = Format::new()
        .set_bold()
        .set_font_size(16)
        .set_font_color(Color::RGB(0x0F766E))
        .set_align(FormatAlign::Center);
    let subtitle = Format::new()
        .set_font_color(Color::RGB(0x64748B))
        .set_align(FormatAlign::Center);
    let header_format = Format::new()
        .set_bold()
        .set_font_color(Color::White)
        .set_background_color(Color::RGB(0x0D9488))
        .set_border(FormatBorder::Thin)
        .set_border_color(Color::RGB(0x0F766E))
        .set_align(FormatAlign::Center);
    let normal = Format::new()
        .set_border(FormatBorder::Thin)
        .set_border_color(Color::RGB(0xE2E8F0));
    let centered = normal.clone().set_align(FormatAlign::Center);
    let total = centered
        .clone()
        .set_bold()
        .set_font_color(Color::RGB(0x075985))
        .set_background_color(Color::RGB(0xE0F2FE));
    let major = centered
        .clone()
        .set_bold()
        .set_font_color(Color::RGB(0x7F1D1D))
        .set_background_color(Color::RGB(0xFEE2E2));
    let minor = centered
        .clone()
        .set_bold()
        .set_font_color(Color::RGB(0x78350F))
        .set_background_color(Color::RGB(0xFEF3C7));
    for (name, title, description, headers, rows) in [
        (
            "Rekap Operasi",
            "REKAP OPERASI MEDIS",
            "Medical Affair",
            vec![
                "No",
                "Tenaga Medis",
                "Jabatan",
                "DPJP Mayor",
                "DPJP Minor",
                "Asisten Mayor",
                "Asisten Minor",
                "Total DPJP",
                "Total Asisten",
                "Total Operasi",
                "Rekam Medis",
            ],
            &snapshot.summary,
        ),
        (
            "Detail Rekam Medis",
            "DETAIL PENUGASAN OPERASI MEDIS",
            "Setiap baris menunjukkan satu peran tenaga medis pada satu rekam medis operasi.",
            vec![
                "No",
                "Tanggal Operasi",
                "No. Rekam Medis",
                "Tenaga Medis",
                "Jabatan",
                "Peran",
                "Jenis Operasi",
                "Pasien / Pekerjaan",
            ],
            &snapshot.details,
        ),
    ] {
        let sheet = workbook.add_worksheet();
        sheet.set_name(name)?;
        let last_col = headers.len() as u16 - 1;
        sheet.merge_range(0, 0, 0, last_col, title, &title_format)?;
        let description = if name == "Rekap Operasi" && search.is_some_and(|s| !s.trim().is_empty()) {
            format!("{description} | Pencarian: {}", search.unwrap_or_default().trim())
        } else {
            description.to_owned()
        };
        sheet.merge_range(1, 0, 1, last_col, &description, &subtitle)?;
        sheet.set_row_height(0, 28)?;
        sheet.set_row_height(1, 20)?;
        sheet.set_row_height(2, 8)?;
        sheet.set_row_height(3, 28)?;
        sheet.set_zoom(85);
        for (col, header) in headers.iter().enumerate() {
            sheet.write_string_with_format(3, col as u16, *header, &header_format)?;
        }
        for (i, row) in rows.iter().enumerate() {
            for (col, value) in row.iter().enumerate() {
                let format = if name == "Rekap Operasi" && col == 9 && value != "0" {
                    &total
                } else if name == "Detail Rekam Medis" && col == 6 {
                    if value == "Mayor" { &major } else { &minor }
                } else if col == 0
                    || (name == "Rekap Operasi" && col >= 3)
                    || (name == "Detail Rekam Medis" && matches!(col, 1 | 2 | 5))
                {
                    &centered
                } else {
                    &normal
                };
                if col == 0 || (name == "Rekap Operasi" && col >= 3) {
                    if let Ok(number) = value.parse::<f64>() {
                        sheet.write_number_with_format((i + 4) as u32, col as u16, number, format)?;
                        continue;
                    }
                }
                sheet.write_string_with_format((i + 4) as u32, col as u16, value, format)?;
            }
        }
        sheet.set_freeze_panes(4, 0)?;
        sheet.autofilter(3, 0, (rows.len() + 3) as u32, last_col)?;
        let widths: &[f64] = if name == "Rekap Operasi" {
            &[6., 30., 22., 14., 14., 16., 16., 13., 15., 15., 14.]
        } else {
            &[6., 18., 18., 30., 22., 12., 14., 36.]
        };
        for (col, width) in widths.iter().enumerate() {
            sheet.set_column_width(col as u16, *width)?;
        }
        if name == "Rekap Operasi" {
            let major_count = snapshot
                .details
                .iter()
                .filter(|r| r.get(6).is_some_and(|v| v == "Mayor"))
                .count();
            let minor_count = snapshot
                .details
                .iter()
                .filter(|r| r.get(6).is_some_and(|v| v == "Minor"))
                .count();
            let linked = snapshot
                .details
                .iter()
                .filter_map(|r| r.get(2))
                .collect::<std::collections::HashSet<_>>()
                .len();
            let summary_row = (rows.len() + 5) as u32;
            sheet.write_string_with_format(summary_row, 0, "RINGKASAN", &title_format)?;
            for (i, (label, count)) in [
                ("Tenaga Medis", rows.len()),
                ("Rekam Medis Terkait", linked),
                ("Operasi Mayor", major_count),
                ("Operasi Minor", minor_count),
                ("Total Penugasan Peran", snapshot.details.len()),
            ]
            .into_iter()
            .enumerate()
            {
                let row = summary_row + 1 + i as u32;
                sheet.write_string_with_format(row, 0, label, &normal)?;
                sheet.write_string_with_format(row, 1, ":", &centered)?;
                sheet.write_number_with_format(row, 2, count as f64, &centered)?;
            }
        }
    }
    workbook.save_to_buffer()
}

#[cfg(test)]
mod export_tests {
    use super::{OperationsSnapshot, source_workbook};
    use std::io::{Cursor, Read};

    #[test]
    fn workbook_contains_search_summary_and_operation_styles() {
        let snapshot = OperationsSnapshot {
            summary: vec![
                ["1", "QA Medic", "Paramedic", "1", "0", "0", "0", "1", "0", "1", "1"]
                    .map(str::to_owned)
                    .to_vec(),
            ],
            details: vec![
                [
                    "1",
                    "01 Dec 2026",
                    "MR-QA",
                    "QA Medic",
                    "Paramedic",
                    "DPJP",
                    "Mayor",
                    "QA Patient",
                ]
                .map(str::to_owned)
                .to_vec(),
            ],
            summary_ids: vec![1],
            detail_user_ids: vec![1],
            local_record_ids: vec![None],
            captured_at: String::new(),
        };
        let bytes = source_workbook(&snapshot, Some("QA")).unwrap();
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut strings = String::new();
        archive
            .by_name("xl/sharedStrings.xml")
            .unwrap()
            .read_to_string(&mut strings)
            .unwrap();
        for expected in [
            "Medical Affair | Pencarian: QA",
            "RINGKASAN",
            "Rekam Medis Terkait",
            "Total Penugasan Peran",
        ] {
            assert!(strings.contains(expected), "missing {expected}");
        }
        let mut styles = String::new();
        archive
            .by_name("xl/styles.xml")
            .unwrap()
            .read_to_string(&mut styles)
            .unwrap();
        assert!(styles.contains("FFFEE2E2"));
        let mut sheet = String::new();
        archive
            .by_name("xl/worksheets/sheet2.xml")
            .unwrap()
            .read_to_string(&mut sheet)
            .unwrap();
        assert!(sheet.contains("autoFilter"));
        assert!(sheet.contains("ySplit=\"4\""));
    }
}

#[laravel::input]
#[validate(authenticated)]
pub struct ReportInput {
    #[validate(required, min_length(3), max_length(2000))]
    reason: String,
}
pub async fn report(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i64>,
    Valid(form): Valid<ReportInput>,
) -> laravel::Result<Redirect> {
    report_finding(&user, id, &form.reason).await
}

async fn report_finding(user: &UserRh, id: i64, reason: &str) -> laravel::Result<Redirect> {
    let reason = reason.trim();
    if reason.is_empty() || reason.chars().count() > 2000 {
        invalid!(reason => "Alasan pelapor wajib diisi dan maksimal 2.000 karakter.");
    }
    if !can_validate(user).await? {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let result=db::transaction(async |tx| {
        let row=db::query!(tx,"SELECT f.subject_user_id,f.finding,f.recommendation,r.id AS record_id,r.created_at::date::text AS record_date FROM medical_record_validation_findings f JOIN medical_records r ON r.id=f.medical_record_id LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by LEFT JOIN user_rh u ON u.id=f.subject_user_id WHERE f.id={id} AND f.subject_user_id IS NOT NULL AND f.status='pending' AND r.created_at >= ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - 7) AND COALESCE(r.visibility_scope,'standard')='standard' AND lower(COALESCE(d.unit_code,c.unit_code,'roxwood'))=lower({unit}) FOR UPDATE OF f")
            .select_one().await?;
        let Some(row)=row else {return Ok(false);};
        let subject:i32=row.try_get("subject_user_id")?;
        let finding:String=row.try_get("finding")?;
        let record: i32 = row.try_get("record_id")?;
        let date: String = row.try_get("record_date")?;
        let recommendation = row.try_get::<Option<String>>("recommendation")?.unwrap_or_else(|| "-".into());
        let summary = format!("Temuan otomatis rekam medis #{record}:\n{finding}\nTindak lanjut yang disarankan: {recommendation}\n\nAlasan pelapor:\n{reason}\n\nKeputusan pasal, poin, dan tindak lanjut diserahkan kepada Komdis. Temuan otomatis ini bukan kesimpulan pelanggaran.");
        let name = format!("Tinjauan rekam medis #{record}");
        let case=db::query!(tx,"INSERT INTO disciplinary_cases (case_code,subject_user_id,case_name,case_date,summary,total_points,tolerance_summary,letter_status,created_by) VALUES ('MR-'||to_char(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta','YYYYMMDD')||'-'||upper(substr(replace(gen_random_uuid()::text,'-',''),1,6)),{subject},{name},CAST({date} AS date),{summary},0,'tolerable','not_needed',{user.id}::bigint) RETURNING id")
            .select_one().await?.unwrap().try_get::<i64>("id")?;
        db::query!(tx,"UPDATE medical_record_validation_findings SET status='reported',disciplinary_case_id={case} WHERE id={id}").statement().await?;
        Ok(true)
    }).await?;
    if !result {
        invalid!(reason => "Temuan tidak tersedia atau sudah diproses.");
    }
    Ok(Redirect::to("/dashboard/specialist-operations").with("status", "Temuan dikirim untuk peninjauan Komdis."))
}

#[laravel::query]
pub struct RecordSearch {
    #[validate(max_length(200))]
    search: Option<String>,
}

#[derive(Serialize)]
struct OperationRecord {
    id: Option<i32>,
    code: String,
    title: Option<String>,
    patient: Option<String>,
    gender: Option<String>,
    citizen: Option<String>,
    occupation: Option<String>,
    created: String,
    role: String,
    doctor: Option<String>,
    doctor_position: Option<String>,
    assistants: Option<String>,
    kind: Option<String>,
}

pub async fn records(
    Authenticated(user): Authenticated<UserRh>,
    Params(medic): Params<i32>,
    Query(filters): Query<RecordSearch>,
) -> laravel::Result<Page> {
    let actor = user.id as i32;
    let account = db::query!("SELECT division,cuti_status='active' AND (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date BETWEEN cuti_start_date AND cuti_end_date AS on_leave FROM user_rh WHERE id={actor}")
        .select_one()
        .await?
        .or_abort(403)?;
    if account.try_get::<Option<bool>>("on_leave")?.unwrap_or(false) {
        laravel::abort!(403);
    }
    let division = account.try_get::<Option<String>>("division")?.unwrap_or_default();
    let division = division.trim().to_ascii_lowercase();
    let name = user.full_name.trim().to_ascii_lowercase();
    let programmer = matches!(name.as_str(), "programmer roxwood" | "dr. programmer roxwood");
    let allowed = programmer
        || matches!(
            division.as_str(),
            "medical affair"
                | "division medical affair"
                | "divisi medical affair"
                | "devisi medical affair"
                | "specialist medical authority"
                | "division specialist medical authority"
                | "forensic"
                | "forensik"
                | "division forensic"
                | "executive"
                | "secretary"
                | "division executive"
                | "division secretary"
        );
    if !allowed {
        laravel::abort!(403);
    }
    let unit = user.unit_code.as_deref().unwrap_or("roxwood");
    let medic_row = db::query!("SELECT id,full_name,position,division FROM user_rh WHERE id={medic} AND lower(coalesce(unit_code,'roxwood'))=lower({unit})")
        .select_one().await?.or_abort(404)?;
    let medic_name: String = medic_row.try_get("full_name")?;
    let position: Option<String> = medic_row.try_get("position")?;
    if !matches!(
        super::promotion_requests::normalize_position(position.as_deref().unwrap_or_default()).as_str(),
        "general_practitioner" | "specialist" | "paramedic" | "co_asst" | "trainee"
    ) {
        laravel::abort!(404);
    }
    let division: Option<String> = medic_row.try_get("division")?;
    let search = filters.search.unwrap_or_default();
    let pattern = format!("%{}%", search.trim());
    let rows = db::query!(r#"WITH records AS (
      SELECT r.id,coalesce(nullif(r.record_code,''),'MR-'||lpad(r.id::text,6,'0')) AS code,
        CASE WHEN lower(coalesce(r.operasi_type,''))='major' THEN 'Operasi Mayor' ELSE 'Operasi Minor' END AS title,
        r.patient_name AS patient,r.patient_gender AS gender,r.patient_citizen_id AS citizen,
        r.patient_occupation AS occupation,r.created_at::text AS created,r.operasi_type AS kind,
        d.full_name AS doctor,d.position AS doctor_position, coalesce(a.names,legacy.full_name) AS assistants,
        CASE WHEN r.doctor_id={medic} AND (EXISTS(SELECT 1 FROM medical_record_assistants x WHERE x.medical_record_id=r.id AND x.assistant_user_id={medic})
          OR (r.assistant_id={medic} AND NOT EXISTS(SELECT 1 FROM medical_record_assistants x WHERE x.medical_record_id=r.id)))
          THEN 'DPJP, Asisten' WHEN r.doctor_id={medic} THEN 'DPJP' ELSE 'Asisten' END AS role
      FROM medical_records r LEFT JOIN user_rh d ON d.id=r.doctor_id
      LEFT JOIN LATERAL (SELECT string_agg(u.full_name,', ' ORDER BY ma.sort_order,u.full_name) AS names
        FROM medical_record_assistants ma JOIN user_rh u ON u.id=ma.assistant_user_id WHERE ma.medical_record_id=r.id) a ON true
      LEFT JOIN user_rh legacy ON legacy.id=r.assistant_id
      WHERE coalesce(r.visibility_scope,'standard')='standard'
        AND (r.doctor_id={medic} OR EXISTS(SELECT 1 FROM medical_record_assistants x WHERE x.medical_record_id=r.id AND x.assistant_user_id={medic})
          OR (r.assistant_id={medic} AND NOT EXISTS(SELECT 1 FROM medical_record_assistants x WHERE x.medical_record_id=r.id)))
    ) SELECT * FROM records WHERE concat_ws(' ',code,title,patient,citizen,occupation,doctor,assistants,role) ILIKE {pattern}
      ORDER BY created DESC,id DESC"#).select().await?
      .into_iter().map(|r| -> laravel::Result<OperationRecord> {
        Ok(OperationRecord {id:Some(r.try_get("id")?),code:r.try_get("code")?,title:r.try_get("title")?,
          patient:r.try_get("patient")?,gender:r.try_get("gender")?,citizen:r.try_get("citizen")?,occupation:r.try_get("occupation")?,
          created:r.try_get("created")?,role:r.try_get("role")?,doctor:r.try_get("doctor")?,
          doctor_position:r.try_get("doctor_position")?,assistants:r.try_get("assistants")?,kind:r.try_get("kind")?})
      }).collect::<laravel::Result<Vec<_>>>()?;
    Ok(inertia::render(
        "SpecialistOperationRecords",
        props! { medic, medic_name, position, division, search, rows, source => false },
    ))
}

pub async fn source_records(
    Authenticated(user): Authenticated<UserRh>,
    Params(medic): Params<i32>,
    Query(filters): Query<RecordSearch>,
) -> laravel::Result<Page> {
    if !can_validate(&user).await? {
        laravel::abort!(403);
    }
    let unit = user.unit_code.as_deref().unwrap_or("roxwood");
    let Some(snapshot) = source_snapshot(unit).await? else {
        laravel::abort!(404);
    };
    let Some(index) = snapshot.summary_ids.iter().position(|id| *id == medic) else {
        laravel::abort!(404);
    };
    let Some(summary) = snapshot.summary.get(index).filter(|r| r.len() == 11) else {
        laravel::abort!(404);
    };
    let medic_name = summary[1].clone();
    let position = Some(summary[2].clone());
    let search = filters.search.clone().unwrap_or_default();
    let snapshot = filter_snapshot(snapshot, filters.search.as_deref());
    let rows = snapshot
        .details
        .iter()
        .enumerate()
        .filter_map(|(i, row)| {
            if row.len() != 8 || snapshot.detail_user_ids.get(i) != Some(&medic) {
                return None;
            }
            Some(OperationRecord {
                id: snapshot.local_record_ids.get(i).copied().flatten(),
                code: row[2].clone(),
                title: None,
                patient: Some(row[7].clone()),
                gender: None,
                citizen: None,
                occupation: None,
                created: row[1].clone(),
                role: row[5].clone(),
                doctor: None,
                doctor_position: None,
                assistants: None,
                kind: Some(if row[6] == "Mayor" { "major" } else { "minor" }.to_owned()),
            })
        })
        .collect::<Vec<_>>();
    Ok(inertia::render(
        "SpecialistOperationRecords",
        props! { medic, medic_name, position, division => Option::<String>::None, search, rows, source => true },
    ))
}

#[laravel::query]
pub struct LegacyRecordQuery {
    user_id: i32,
    search: Option<String>,
}

pub async fn legacy_records(Query(query): Query<LegacyRecordQuery>) -> laravel::Result<Redirect> {
    if query.user_id <= 0 {
        laravel::abort!(404);
    }
    let mut target = format!("/dashboard/specialist-operations/source-medics/{}", query.user_id);
    if let Some(search) = query.search.filter(|s| !s.is_empty() && s.len() <= 200) {
        let mut encoded = url::form_urlencoded::Serializer::new(String::new());
        encoded.append_pair("search", &search);
        target.push('?');
        target.push_str(&encoded.finish());
    }
    Ok(Redirect::to(&target))
}

#[laravel::input]
#[validate(authenticated)]
pub struct FindingActionInput {
    #[validate(one_of("notice", "ignore"))]
    action: String,
}

pub async fn resolve_finding(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i64>,
    Valid(form): Valid<FindingActionInput>,
) -> laravel::Result<Redirect> {
    resolve_action(&user, id, &form.action).await
}

async fn resolve_action(user: &UserRh, id: i64, action: &str) -> laravel::Result<Redirect> {
    if !can_validate(user).await? {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let found = db::transaction(async |tx| {
        let row = db::query!(tx, r#"SELECT f.subject_user_id,f.medical_record_id,f.finding,f.recommendation
            FROM medical_record_validation_findings f JOIN medical_records r ON r.id=f.medical_record_id
            LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by
            WHERE f.id={id} AND f.status='pending' AND coalesce(r.visibility_scope,'standard')='standard'
            AND lower(coalesce(d.unit_code,c.unit_code,'roxwood'))=lower({unit})
            AND r.created_at >= ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - 7)
            FOR UPDATE OF f"#).select_one().await?;
        let Some(row) = row else { return Ok(false); };
        let status = if action == "notice" {
            let Some(subject) = row.try_get::<Option<i32>>("subject_user_id")? else { return Ok(false); };
            let record: i32 = row.try_get("medical_record_id")?;
            let finding: String = row.try_get("finding")?;
            let recommendation = row.try_get::<Option<String>>("recommendation")?.unwrap_or_default();
            let message = format!("Mohon periksa rekam medis #{record}: {finding} Tindak lanjut: {recommendation}");
            db::query!(tx, "INSERT INTO user_inbox (user_id,title,message,type,is_read) VALUES ({subject},'Mohon periksa data rekam medis',{message},'medical_record_validation',0)").statement().await?;
            "notice_sent"
        } else { "ignored" };
        db::query!(tx, "UPDATE medical_record_validation_findings SET status={status} WHERE id={id}").statement().await?;
        Ok(true)
    }).await?;
    if found {
        Ok(Redirect::to("/dashboard/specialist-operations").with("status", "Tindak lanjut temuan disimpan."))
    } else {
        laravel::abort!(404);
    }
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyFindingAction {
    #[validate(required)]
    finding_id: i64,
    #[validate(one_of("ignore", "notice", "report"))]
    action: String,
    #[validate(max_length(2000))]
    reporter_reason: Option<String>,
}

pub async fn legacy_action(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyFindingAction>,
) -> laravel::Result<Redirect> {
    if form.finding_id <= 0 {
        invalid!(finding_id => "Temuan tidak valid.");
    }
    if form.action == "report" {
        report_finding(
            &user,
            form.finding_id,
            form.reporter_reason.as_deref().unwrap_or_default(),
        )
        .await
    } else {
        resolve_action(&user, form.finding_id, &form.action).await
    }
}

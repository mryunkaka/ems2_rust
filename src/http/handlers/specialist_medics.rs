use laravel::auth::Authenticated;
use laravel::db;
use laravel::http::Download;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Json, OrAbort, Params, Query};
use laravel::session::Session;
use laravel::storage::{self, FileResponse};
use serde::{Deserialize, Serialize};

use crate::models::UserRh;

#[derive(Serialize)]
struct Medic {
    id: i32,
    name: String,
    registration: Option<String>,
    citizen_id: Option<String>,
    phone: Option<String>,
    gender: Option<String>,
    position: String,
    batch: Option<i32>,
    status: String,
    joined: Option<String>,
    tenure: Option<i32>,
    documents: Vec<String>,
    document_labels: Vec<DocumentLabel>,
    requirements: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    export_cells: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct DocumentReference {
    label: String,
    path: String,
}

#[derive(Serialize)]
struct DocumentLabel {
    label: String,
    key: String,
}

#[laravel::query]
pub struct DocumentUnit {
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
    key: Option<String>,
    #[validate(one_of("local", "source"))]
    view: Option<String>,
}

pub async fn document_preview(
    Authenticated(user): Authenticated<UserRh>,
    Params((row, index)): Params<(i32, i32)>,
    Query(query): Query<DocumentUnit>,
    session: Session,
) -> laravel::Result<Json<super::secretary_records::AttachmentPreview>> {
    let key = query.key.as_deref().or_abort(404)?;
    let (path, title, unit) = document_reference(&user, row, index, &query, key, &session).await?;
    let kind = super::secretary_records::preview_kind(&path, true).or_abort(415)?;
    let content = if kind == "doc" {
        super::secretary_records::preview_content(&path, None).await
    } else {
        None
    };
    Ok(Json(super::secretary_records::AttachmentPreview {
        success: true,
        kind: kind.to_owned(),
        title,
        src: format!(
            "/dashboard/specialist-medics/documents/{row}/{index}/file?unit={unit}&key={key}&view={}",
            query.view.as_deref().unwrap_or("source")
        ),
        content,
    }))
}

pub async fn document_file(
    Authenticated(user): Authenticated<UserRh>,
    Params((row, index)): Params<(i32, i32)>,
    Query(query): Query<DocumentUnit>,
    session: Session,
) -> laravel::Result<FileResponse> {
    let key = query.key.as_deref().or_abort(404)?;
    let (path, _, _) = document_reference(&user, row, index, &query, key, &session).await?;
    storage::response(&path)
}

async fn document_reference(
    user: &UserRh,
    row: i32,
    index: i32,
    query: &DocumentUnit,
    key: &str,
    session: &Session,
) -> laravel::Result<(String, String, String)> {
    ensure_access(user).await?;
    let (unit, _) = crate::http::unit_scope::selected_in_session(user, query.unit.as_deref(), session, false).await?;
    if query.view.as_deref() == Some("local") {
        return local_document_reference(row, index, &unit, key).await;
    }
    let snapshot = db::query!("SELECT full_name,citizen_id,document_references::text AS refs FROM specialist_medic_snapshots WHERE unit_code={unit} AND source_row={row}")
        .select_one().await?.or_abort(404)?;
    let refs: String = snapshot.try_get("refs")?;
    let references: Vec<DocumentReference> = serde_json::from_str(&refs).unwrap_or_default();
    let reference = usize::try_from(index)
        .ok()
        .and_then(|i| references.into_iter().nth(i))
        .or_abort(404)?;
    let name: String = snapshot.try_get("full_name")?;
    let citizen: Option<String> = snapshot.try_get("citizen_id")?;
    if document_key(&name, citizen.as_deref(), &reference) != key {
        laravel::abort!(404);
    }
    let mut path = None;
    if let Some(citizen) = citizen.filter(|value| !value.trim().is_empty()) {
        let matches = db::query!("SELECT id FROM user_rh WHERE lower(coalesce(unit_code,'roxwood'))={unit} AND lower(trim(full_name))=lower(trim({name})) AND upper(trim(citizen_id))=upper(trim({citizen})) LIMIT 2")
            .select().await?;
        if matches.len() == 1 {
            let id = matches[0].try_get::<i32>("id")? as u64;
            let recoveries = super::account_settings::document_recoveries(id).await?;
            path = super::account_settings::available_document_path(id, &reference.path, &recoveries).await?;
        }
    }
    if path.is_none()
        && reference.path.starts_with("storage/user_docs/")
        && !reference.path.contains("..")
        && !reference.path.contains('\\')
        && storage::exists(&reference.path).await?
    {
        path = Some(reference.path);
    }
    Ok((path.or_abort(404)?, reference.label, unit))
}

const DOCUMENT_FIELDS: &[(&str, &str)] = &[
    ("KTP", "file_ktp"),
    ("SKB", "file_skb"),
    ("SIM", "file_sim"),
    ("KTA", "file_kta"),
    ("HELI", "sertifikat_heli"),
    ("Operasi", "sertifikat_operasi"),
    ("Sertifikat Pelatihan", "sertifikat_pelatihan"),
    ("Sertifikat Visum", "file_visum"),
    ("Operasi Plastik", "sertifikat_operasi_plastik"),
    ("Operasi Kecil", "sertifikat_operasi_kecil"),
    ("Operasi Besar", "sertifikat_operasi_besar"),
    ("Class Paramedic", "sertifikat_class_paramedic"),
    ("Class Co. Asst", "sertifikat_class_co_asst"),
];

fn local_documents(fields: &serde_json::Value, other: Option<&str>) -> Vec<DocumentReference> {
    let mut references: Vec<_> = DOCUMENT_FIELDS
        .iter()
        .filter_map(|(label, field)| {
            let path = fields.get(field)?.as_str()?.trim();
            (!path.is_empty()).then(|| DocumentReference {
                label: (*label).into(),
                path: path.into(),
            })
        })
        .collect();
    references.extend(
        super::user_management::other_documents(other)
            .into_iter()
            .filter(|doc| !doc.path.trim().is_empty())
            .map(|doc| DocumentReference {
                label: doc.label,
                path: doc.path,
            }),
    );
    references
}

async fn local_document_reference(
    id: i32,
    index: i32,
    unit: &str,
    key: &str,
) -> laravel::Result<(String, String, String)> {
    let row = db::query!("SELECT full_name,citizen_id,to_jsonb(user_rh)::text AS fields,dokumen_lainnya FROM user_rh WHERE id={id} AND lower(coalesce(unit_code,'roxwood'))={unit} AND position IN ('trainee','paramedic','co_asst','general_practitioner','specialist')")
        .select_one().await?.or_abort(404)?;
    let name: String = row.try_get("full_name")?;
    let citizen: Option<String> = row.try_get("citizen_id")?;
    let fields: String = row.try_get("fields")?;
    let other: Option<String> = row.try_get("dokumen_lainnya")?;
    let fields = serde_json::from_str(&fields).unwrap_or_default();
    let reference = usize::try_from(index)
        .ok()
        .and_then(|i| local_documents(&fields, other.as_deref()).into_iter().nth(i))
        .or_abort(404)?;
    if document_key(&name, citizen.as_deref(), &reference) != key {
        laravel::abort!(404);
    }
    let recoveries = super::account_settings::document_recoveries(id as u64).await?;
    let path = super::account_settings::available_document_path(id as u64, &reference.path, &recoveries)
        .await?
        .or_abort(404)?;
    Ok((path, reference.label, unit.to_owned()))
}

fn document_key(name: &str, citizen: Option<&str>, reference: &DocumentReference) -> String {
    let identity = serde_json::json!([name, citizen, reference.label, reference.path]).to_string();
    super::user_management::reference_hash(&identity)
}

#[laravel::query]
pub struct MedicView {
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
    #[validate(one_of("local", "source"))]
    view: Option<String>,
    #[validate(one_of("trainee", "paramedic", "co_asst", "general_practitioner", "specialist"))]
    position: Option<String>,
    #[validate(max_length(100))]
    search: Option<String>,
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(view): Query<MedicView>,
    session: laravel::session::Session,
) -> laravel::Result<Page> {
    ensure_access(&user).await?;
    let (unit, can_choose_unit) =
        crate::http::unit_scope::selected_in_session(&user, view.unit.as_deref(), &session, true).await?;
    let source = view.view.as_deref() != Some("local");
    let snapshot = db::query!("SELECT count(*) AS total,max(captured_at)::text AS captured_at FROM specialist_medic_snapshots WHERE lower(unit_code)=lower({unit})")
        .select_one().await?.unwrap();
    let source_count: i64 = snapshot.try_get("total")?;
    let captured_at: Option<String> = snapshot.try_get("captured_at")?;
    let medics = if source {
        source_medics(&unit).await?
    } else {
        local_medics(&unit).await?
    };
    let position = view.position.unwrap_or_default();
    let search = view.search.unwrap_or_default();
    Ok(inertia::render(
        "SpecialistMedics",
        props! { medics, unit, can_choose_unit, source, source_count, captured_at, position, search },
    ))
}

async fn ensure_access(user: &UserRh) -> laravel::Result<()> {
    if user.is_programmer_roxwood() {
        return Ok(());
    }
    let id = user.id as i32;
    let account = db::query!("SELECT division FROM user_rh WHERE id={id}")
        .select_one()
        .await?
        .or_abort(403)?;
    let division: Option<String> = account.try_get("division")?;
    let division = crate::http::middleware::normalize_division(division.as_deref().unwrap_or_default());
    if !crate::http::middleware::can_access(&division, "medical affair") {
        laravel::abort!(403);
    }
    Ok(())
}

async fn source_medics(unit: &str) -> laravel::Result<Vec<Medic>> {
    db::query!("SELECT source_row,full_name,citizen_id,phone,gender,position,batch,status,joined::text AS joined,tenure,documents,export_cells::text AS export_cells,document_references::text AS refs FROM specialist_medic_snapshots WHERE lower(unit_code)=lower({unit}) ORDER BY source_row")
        .select().await?.into_iter().map(|r| -> laravel::Result<Medic> {
            let documents: String = r.try_get("documents")?;
            let cells: Option<String> = r.try_get("export_cells")?;
            let refs: String = r.try_get("refs")?;
            let name: String = r.try_get("full_name")?;
            let citizen_id: Option<String> = r.try_get("citizen_id")?;
            let document_labels = serde_json::from_str::<Vec<DocumentReference>>(&refs)
                .unwrap_or_default().into_iter().map(|reference| DocumentLabel {
                    key: document_key(&name, citizen_id.as_deref(), &reference),
                    label: reference.label,
                }).collect();
            let export_cells = cells.and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok());
            Ok(Medic {
                id: r.try_get("source_row")?,
                name,
                registration: export_cells.as_ref().and_then(|v| v.get(2)).filter(|v| !v.is_empty() && *v != "-").cloned(),
                citizen_id,
                phone: r.try_get("phone")?,
                gender: r.try_get("gender")?,
                position: r.try_get("position")?,
                batch: r.try_get("batch")?,
                status: r.try_get("status")?,
                joined: r.try_get("joined")?,
                tenure: r.try_get("tenure")?,
                documents: if documents.is_empty() { Vec::new() } else { vec![documents] },
                document_labels,
                requirements: export_cells.as_ref().and_then(|v| v.get(11)).cloned().unwrap_or_default(),
                export_cells,
            })
        }).collect()
}

async fn local_medics(unit: &str) -> laravel::Result<Vec<Medic>> {
    let rows = db::query!(r#"SELECT id, full_name, kode_nomor_induk_rs, citizen_id, no_hp_ic, jenis_kelamin, position, batch,
        promotion.date::text AS joined,
        CASE WHEN promotion.date IS NOT NULL THEN GREATEST((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - promotion.date, 0) END AS tenure,
        CASE WHEN is_active <> 1 AND (resigned_at IS NOT NULL OR NULLIF(BTRIM(resign_reason), '') IS NOT NULL) THEN 'Resign'
             WHEN is_active <> 1 THEN 'Tidak Aktif'
             WHEN cuti_status = 'active' AND cuti_start_date<=cuti_end_date
               AND (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date < cuti_start_date THEN 'Scheduled Leave'
             WHEN cuti_status = 'active' AND (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date BETWEEN cuti_start_date AND cuti_end_date THEN 'On Leave'
             ELSE 'Available' END AS status,
        concat_ws('|',
          CASE WHEN NULLIF(BTRIM(file_ktp),'') IS NOT NULL THEN 'KTP' END,
          CASE WHEN NULLIF(BTRIM(file_skb),'') IS NOT NULL THEN 'SKB' END,
          CASE WHEN NULLIF(BTRIM(file_sim),'') IS NOT NULL THEN 'SIM' END,
          CASE WHEN NULLIF(BTRIM(file_kta),'') IS NOT NULL THEN 'KTA' END,
          CASE WHEN NULLIF(BTRIM(sertifikat_heli),'') IS NOT NULL THEN 'HELI' END,
          CASE WHEN NULLIF(BTRIM(sertifikat_operasi),'') IS NOT NULL THEN 'Operasi' END,
          CASE WHEN NULLIF(BTRIM(sertifikat_pelatihan),'') IS NOT NULL THEN 'Sertifikat Pelatihan' END,
          CASE WHEN NULLIF(BTRIM(file_visum),'') IS NOT NULL THEN 'Sertifikat Visum' END,
          CASE WHEN NULLIF(BTRIM(sertifikat_operasi_plastik),'') IS NOT NULL THEN 'Operasi Plastik' END,
          CASE WHEN NULLIF(BTRIM(sertifikat_operasi_kecil),'') IS NOT NULL THEN 'Operasi Kecil' END,
          CASE WHEN NULLIF(BTRIM(sertifikat_operasi_besar),'') IS NOT NULL THEN 'Operasi Besar' END,
          CASE WHEN NULLIF(BTRIM(sertifikat_class_paramedic),'') IS NOT NULL THEN 'Class Paramedic' END,
          CASE WHEN NULLIF(BTRIM(sertifikat_class_co_asst),'') IS NOT NULL THEN 'Class Co. Asst' END
        ) AS documents, dokumen_lainnya,
        jsonb_build_object('file_ktp',file_ktp,'file_skb',file_skb,'file_sim',file_sim,'file_kta',file_kta,
          'sertifikat_heli',sertifikat_heli,'sertifikat_operasi',sertifikat_operasi,
          'sertifikat_pelatihan',sertifikat_pelatihan,'file_visum',file_visum,
          'sertifikat_operasi_plastik',sertifikat_operasi_plastik,'sertifikat_operasi_kecil',sertifikat_operasi_kecil,
          'sertifikat_operasi_besar',sertifikat_operasi_besar,'sertifikat_class_paramedic',sertifikat_class_paramedic,
          'sertifikat_class_co_asst',sertifikat_class_co_asst)::text AS document_fields
        FROM user_rh CROSS JOIN LATERAL (SELECT CASE position
          WHEN 'paramedic' THEN coalesce(tanggal_naik_paramedic,tanggal_masuk)
          WHEN 'co_asst' THEN coalesce(tanggal_naik_co_asst,tanggal_naik_paramedic,tanggal_masuk)
          WHEN 'general_practitioner' THEN coalesce(tanggal_naik_dokter,tanggal_naik_co_asst,tanggal_masuk)
          WHEN 'specialist' THEN coalesce(tanggal_naik_dokter_spesialis,tanggal_naik_dokter,tanggal_masuk)
          ELSE tanggal_masuk END AS date) promotion
        WHERE LOWER(COALESCE(unit_code, 'roxwood')) = LOWER({unit})
        AND position IN ('trainee', 'paramedic', 'co_asst', 'general_practitioner', 'specialist')
        ORDER BY is_active DESC,full_name,id"#).select().await?;
    rows.into_iter()
        .map(|r| -> laravel::Result<Medic> {
            let raw_documents: String = r.try_get("documents")?;
            let mut documents: Vec<String> = raw_documents
                .split('|')
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect();
            let position: String = r.try_get("position")?;
            let requirements = requirements(&position, &documents);
            let other: Option<String> = r.try_get("dokumen_lainnya")?;
            let name: String = r.try_get("full_name")?;
            let citizen_id: Option<String> = r.try_get("citizen_id")?;
            let fields: String = r.try_get("document_fields")?;
            let fields = serde_json::from_str(&fields).unwrap_or_default();
            let document_labels = local_documents(&fields, other.as_deref())
                .into_iter()
                .map(|reference| DocumentLabel {
                    key: document_key(&name, citizen_id.as_deref(), &reference),
                    label: reference.label,
                })
                .collect();
            documents.extend(
                super::user_management::other_documents(other.as_deref())
                    .into_iter()
                    .map(|doc| doc.label),
            );
            Ok(Medic {
                id: r.try_get("id")?,
                name,
                registration: r.try_get("kode_nomor_induk_rs")?,
                citizen_id,
                phone: r.try_get("no_hp_ic")?,
                gender: r.try_get("jenis_kelamin")?,
                position,
                batch: r.try_get("batch")?,
                status: r.try_get("status")?,
                joined: r.try_get("joined")?,
                tenure: r.try_get("tenure")?,
                documents,
                document_labels,
                requirements,
                export_cells: None,
            })
        })
        .collect()
}

fn requirements(position: &str, documents: &[String]) -> String {
    let mut required = vec!["KTP", "KTA", "SKB"];
    if matches!(
        position,
        "paramedic" | "co_asst" | "general_practitioner" | "specialist"
    ) {
        required.push("Class Paramedic");
    }
    if matches!(position, "co_asst" | "general_practitioner" | "specialist") {
        required.push("Class Co. Asst");
    }
    if matches!(position, "general_practitioner" | "specialist") {
        required.push("Operasi Kecil");
    }
    if position == "specialist" {
        required.extend(["Operasi Besar", "Operasi Plastik", "Sertifikat Visum"]);
    }
    let missing: Vec<_> = required
        .into_iter()
        .filter(|name| !documents.iter().any(|d| d == name))
        .collect();
    if missing.is_empty() {
        "Lengkap".into()
    } else {
        format!("Belum Lengkap: {}", missing.join(", "))
    }
}

fn position_label(position: &str) -> &str {
    match position {
        "trainee" => "Trainee",
        "paramedic" => "Paramedic",
        "co_asst" => "Co. Asst",
        "general_practitioner" => "Dokter Umum",
        "specialist" => "Dokter Spesialis",
        _ => position,
    }
}

fn export_row(medic: &Medic, number: usize, source: bool) -> Vec<String> {
    if source {
        if let Some(cells) = &medic.export_cells {
            if cells.len() == 13 {
                let mut cells = cells.clone();
                cells[0] = number.to_string();
                return cells;
            }
        }
    }
    let joined = medic
        .joined
        .as_deref()
        .and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
        .map(|d| {
            use chrono::Datelike;
            let months = [
                "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
            ];
            format!("{:02} {} {:02}", d.day(), months[d.month0() as usize], d.year() % 100)
        })
        .unwrap_or_else(|| "-".into());
    let status = match medic.status.as_str() {
        "Resign" => "Resigned",
        "Tidak Aktif" => "Inactive",
        other => other,
    };
    vec![
        number.to_string(),
        medic.name.clone(),
        medic.registration.clone().unwrap_or_else(|| "-".into()),
        medic.citizen_id.clone().unwrap_or_else(|| "-".into()),
        medic.phone.clone().unwrap_or_else(|| "-".into()),
        medic.gender.clone().unwrap_or_else(|| "-".into()),
        position_label(&medic.position).into(),
        medic
            .batch
            .filter(|b| *b != 0)
            .map(|b| format!("Batch {b}"))
            .unwrap_or_else(|| "Tanpa Batch".into()),
        status.into(),
        joined,
        medic.tenure.unwrap_or(0).to_string(),
        medic.requirements.clone(),
        if medic.documents.is_empty() {
            "-".into()
        } else {
            medic.documents.join(", ")
        },
    ]
}

pub async fn export(
    Authenticated(user): Authenticated<UserRh>,
    Query(mut filters): Query<MedicView>,
    session: laravel::session::Session,
) -> laravel::Result<Download> {
    let (unit, _) =
        crate::http::unit_scope::selected_in_session(&user, filters.unit.as_deref(), &session, false).await?;
    filters.unit = Some(unit);
    export_medics(&user, filters).await
}

#[laravel::query]
pub struct LegacyExportFilters {
    unit: Option<String>,
    position: Option<String>,
}

pub async fn legacy_export(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<LegacyExportFilters>,
    session: laravel::session::Session,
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
    export_medics(
        &user,
        MedicView {
            unit: Some(unit),
            view: Some("local".into()),
            position,
            search: None,
        },
    )
    .await
}

async fn export_medics(user: &UserRh, filters: MedicView) -> laravel::Result<Download> {
    ensure_access(user).await?;
    let (unit, _) = crate::http::unit_scope::selected_account_unit(user, filters.unit.as_deref()).await?;
    let source = filters.view.as_deref() != Some("local");
    let medics = if source {
        source_medics(&unit).await?
    } else {
        local_medics(&unit).await?
    };
    let search = filters.search.unwrap_or_default().trim().to_lowercase();
    let medics: Vec<_> = medics
        .into_iter()
        .filter(|m| {
            filters.position.as_deref().is_none_or(|p| p == m.position)
                && (search.is_empty()
                    || [
                        &m.name,
                        m.citizen_id.as_ref().unwrap_or(&String::new()),
                        m.phone.as_ref().unwrap_or(&String::new()),
                    ]
                    .iter()
                    .any(|s| s.to_lowercase().contains(&search)))
        })
        .collect();
    let rows: Vec<_> = medics
        .iter()
        .enumerate()
        .map(|(i, m)| export_row(m, i + 1, source))
        .collect();
    let result = (|| -> Result<Vec<u8>, rust_xlsxwriter::XlsxError> {
        use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder};
        let mut workbook = rust_xlsxwriter::Workbook::new();
        let sheet = workbook.add_worksheet();
        sheet.set_name("Specialist Medics")?;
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
            .set_align(FormatAlign::Center);
        let normal = Format::new()
            .set_border(FormatBorder::Thin)
            .set_border_color(Color::RGB(0xE2E8F0));
        let danger = normal
            .clone()
            .set_background_color(Color::RGB(0xFEE2E2))
            .set_font_color(Color::RGB(0x7F1D1D));
        let warning = normal
            .clone()
            .set_background_color(Color::RGB(0xFEF3C7))
            .set_font_color(Color::RGB(0x78350F));
        let info = normal
            .clone()
            .set_background_color(Color::RGB(0xE0F2FE))
            .set_font_color(Color::RGB(0x075985));
        let incomplete = normal
            .clone()
            .set_background_color(Color::RGB(0xFFEDD5))
            .set_font_color(Color::RGB(0x9A3412));
        sheet.merge_range(0, 0, 0, 12, "DAFTAR MEDIS SPECIALIST MEDICAL AUTHORITY", &title)?;
        let unit_label = if unit.eq_ignore_ascii_case("roxwood") {
            "Roxwood"
        } else if unit.eq_ignore_ascii_case("alta") {
            "Alta"
        } else {
            &unit
        };
        let position_label = filters.position.as_deref().map(position_label).unwrap_or("Semua");
        sheet.merge_range(
            1,
            0,
            1,
            12,
            &format!("Unit: {unit_label} | Filter Jabatan: {position_label}"),
            &subtitle,
        )?;
        sheet.set_row_height(0, 28)?;
        sheet.set_row_height(1, 20)?;
        sheet.set_row_height(2, 8)?;
        sheet.set_row_height(3, 28)?;
        for (col, title) in [
            "No",
            "Nama",
            "Nomor Induk RS",
            "NIK",
            "No. HP",
            "Jenis Kelamin",
            "Jabatan",
            "Batch",
            "Status",
            "Tanggal Masuk/Naik",
            "Tenure (Hari)",
            "Kelengkapan Syarat",
            "Dokumen Tersedia",
        ]
        .iter()
        .enumerate()
        {
            sheet.write_string_with_format(3, col as u16, *title, &header)?;
        }
        for (i, row) in rows.iter().enumerate() {
            let row_number = (i + 4) as u32;
            let format = match row[8].as_str() {
                "Resigned" | "Inactive" | "Resign" | "Tidak Aktif" => &danger,
                "On Leave" | "Cuti" => &warning,
                "Scheduled Leave" => &info,
                _ => &normal,
            };
            for (col, value) in row.iter().enumerate() {
                let format = if col == 11 && value != "Lengkap" {
                    &incomplete
                } else {
                    format
                };
                if col == 0 || col == 10 {
                    if let Ok(number) = value.parse::<f64>() {
                        sheet.write_number_with_format(row_number, col as u16, number, format)?;
                        continue;
                    }
                }
                sheet.write_string_with_format(row_number, col as u16, value, format)?;
            }
        }
        let summary = (rows.len() + 5) as u32;
        sheet.write_string(summary, 0, "RINGKASAN")?;
        let available = rows.iter().filter(|r| r[8] == "Available").count();
        let leave = rows
            .iter()
            .filter(|r| matches!(r[8].as_str(), "Cuti" | "On Leave" | "Scheduled Leave"))
            .count();
        let complete = rows.iter().filter(|r| r[11] == "Lengkap").count();
        for (i, (label, count)) in [
            ("Total Medis", rows.len()),
            ("Available", available),
            ("Cuti / Scheduled Leave", leave),
            ("Inactive / Resigned", rows.len() - available - leave),
            ("Syarat Lengkap", complete),
        ]
        .iter()
        .enumerate()
        {
            sheet.write_string(summary + 1 + i as u32, 0, *label)?;
            sheet.write_string(summary + 1 + i as u32, 1, ":")?;
            sheet.write_number(summary + 1 + i as u32, 2, *count as f64)?;
        }
        sheet.set_freeze_panes(4, 0)?;
        sheet.autofilter(3, 0, (rows.len() + 3) as u32, 12)?;
        for (col, width) in [6, 28, 18, 20, 18, 16, 22, 14, 18, 18, 13, 34, 42].iter().enumerate() {
            sheet.set_column_width(col as u16, *width)?;
        }
        workbook.save_to_buffer()
    })();
    let Ok(bytes) = result else {
        laravel::abort!(500);
    };
    let now = chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now())
        .with_timezone(&chrono::FixedOffset::east_opt(7 * 3600).unwrap());
    let slug = filters.position.as_deref().unwrap_or("semua");
    Ok(Download::new(
        format!("specialist_medis_{slug}_{}.xlsx", now.format("%Y-%m-%d_%H-%M-%S")),
        bytes,
    ))
}

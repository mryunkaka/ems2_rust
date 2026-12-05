use std::path::{Component, Path, PathBuf};
use std::{fs::File as FsFile, io::Read};

use laravel::db;
use laravel::http::File;
use laravel::prelude::*;

use crate::models::User;

#[laravel::query]
pub struct SecureFileQuery {
    path: Option<String>,
}

#[derive(laravel::db::FromRow)]
struct FileScope {
    division_scope: Option<String>,
}

#[derive(laravel::db::FromRow)]
struct AvailableColumn {
    column_name: String,
}

#[derive(laravel::db::FromRow)]
struct MedicalRecordFile {
    visibility_scope: Option<String>,
    created_by: Option<i64>,
}

#[derive(laravel::db::FromRow)]
struct ForensicGrant {
    can_view_all: i64,
    can_view_own: i64,
    can_create: i64,
    can_edit: i64,
    can_delete: i64,
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<SecureFileQuery>,
) -> laravel::Result<Response> {
    let Some(path) = query.path.map(|path| path.trim().replace('\\', "/")) else {
        return Ok(laravel::abort(400).into_response());
    };
    let relative = path.trim_start_matches('/');
    if relative.is_empty() || !relative.starts_with("storage/") {
        return Ok(laravel::abort(400).into_response());
    }
    if Path::new(relative)
        .components()
        .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Ok(laravel::abort(403).into_response());
    }

    // Match the legacy endpoint's path-resolution order: missing files return 404,
    // while existing files outside storage (including symlink escapes) return 403.
    let base_path = std::env::var_os("APP_BASE_PATH")
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok());
    let Some(base_path) = base_path else {
        return Ok(laravel::abort(404).into_response());
    };
    let Ok(storage_root) = base_path.join("storage").canonicalize() else {
        return Ok(laravel::abort(404).into_response());
    };
    let Ok(file_path) = base_path.join(relative).canonicalize() else {
        return Ok(laravel::abort(404).into_response());
    };
    if !file_path.is_file() {
        return Ok(laravel::abort(404).into_response());
    }
    if !file_path.starts_with(&storage_root) {
        return Ok(laravel::abort(403).into_response());
    }

    let division = normalize_division(user.division.as_deref().unwrap_or_default());
    let staff = user.role.trim().eq_ignore_ascii_case("staff");
    let allowed = if relative.starts_with("storage/work_anniversary/") {
        valid_work_anniversary_path(relative)
    } else if relative.starts_with("storage/identity/") {
        true
    } else if relative.starts_with("storage/reimbursements/") {
        table_exists("reimbursements").await?
            && db::query!("SELECT COUNT(*) AS total FROM reimbursements WHERE receipt_file = {relative}")
                .scalar::<i64>()
                .await?
                .unwrap_or_default()
                > 0
    } else if relative.starts_with("storage/disciplinary/cases/") {
        disciplinary_attachment_allowed(relative, user.id, &division, DisciplinaryAttachment::Case).await?
    } else if relative.starts_with("storage/disciplinary/warning_letters/") {
        disciplinary_attachment_allowed(relative, user.id, &division, DisciplinaryAttachment::WarningLetter).await?
    } else if relative.starts_with("storage/medical_records/") {
        medical_record_file_allowed(relative, &user, &division).await?
    } else if relative.starts_with("storage/user_docs/") {
        user_document_allowed(relative, user.id, staff).await?
    } else if relative.starts_with("storage/applicants/") {
        !staff
            && table_exists("applicant_documents").await?
            && db::query!("SELECT COUNT(*) AS total FROM applicant_documents WHERE file_path = {relative}")
                .scalar::<i64>()
                .await?
                .unwrap_or_default()
                > 0
    } else if relative.starts_with("storage/restaurant_ktp/") {
        table_exists("restaurant_consumptions").await?
            && db::query!("SELECT COUNT(*) AS total FROM restaurant_consumptions WHERE ktp_file = {relative} AND (recipient_user_id = {user.id} OR created_by = {user.id} OR {staff} = 0)")
                .scalar::<i64>().await?.unwrap_or_default() > 0
    } else if relative.starts_with("storage/police_badges/") {
        table_exists("police_partnership_records").await?
            && db::query!("SELECT COUNT(*) AS total FROM police_partnership_records WHERE badge_file_path = {relative}")
                .scalar::<i64>()
                .await?
                .unwrap_or_default()
                > 0
    } else if relative.starts_with("storage/documents/") {
        table_exists("document_files").await?
            && db::query!("SELECT COUNT(*) AS total FROM document_files WHERE file_path = {relative}")
                .scalar::<i64>()
                .await?
                .unwrap_or_default()
                > 0
    } else if relative.starts_with("storage/general_affair/cooperation_inputs/") {
        matches!(division.as_str(), "General Affair" | "Executive" | "Secretary")
    } else if relative.starts_with("storage/secretary/file_records/") {
        secretary_attachment_allowed(relative, &division, SecretaryAttachment::FileRecord).await?
    } else if relative.starts_with("storage/secretary/visit_agendas/") {
        secretary_attachment_allowed(relative, &division, SecretaryAttachment::VisitAgenda).await?
    } else if relative.starts_with("storage/secretary/internal_coordinations/") {
        secretary_attachment_allowed(relative, &division, SecretaryAttachment::InternalCoordination).await?
    } else if relative.starts_with("storage/secretary/confidential_letters/") {
        secretary_attachment_allowed(relative, &division, SecretaryAttachment::ConfidentialLetter).await?
    } else if relative.starts_with("storage/letters/") {
        if !valid_division(&division) {
            false
        } else {
            let mut scopes = Vec::new();
            if table_exists("incoming_letter_attachments").await? && table_exists("incoming_letters").await? {
                scopes.extend(db::query!("SELECT l.division_scope FROM incoming_letter_attachments a INNER JOIN incoming_letters l ON l.id = a.incoming_letter_id WHERE a.file_path = {relative}")
                    .select_as::<FileScope>().await?);
            }
            if table_exists("outgoing_letter_attachments").await? && table_exists("outgoing_letters").await? {
                scopes.extend(db::query!("SELECT l.division_scope FROM outgoing_letter_attachments a INNER JOIN outgoing_letters l ON l.id = a.outgoing_letter_id WHERE a.file_path = {relative}")
                    .select_as::<FileScope>().await?);
            }
            if table_exists("meeting_minutes_attachments").await? && table_exists("meeting_minutes").await? {
                scopes.extend(db::query!("SELECT m.division_scope FROM meeting_minutes_attachments a INNER JOIN meeting_minutes m ON m.id = a.meeting_minutes_id WHERE a.file_path = {relative}")
                    .select_as::<FileScope>().await?);
            }
            scopes
                .iter()
                .any(|scope| normalize_scope(scope.division_scope.as_deref()) == division)
        }
    } else {
        false
    };
    if !allowed {
        return Ok(laravel::abort(403).into_response());
    }

    let file_name = file_path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let content_type = detect_content_type(&file_path);
    Ok(File::new(file_path.to_string_lossy().into_owned())
        .name(file_name)
        .content_type(content_type)
        .into_response()
        .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
        .with_header("pragma", "no-cache")
        .with_header("x-content-type-options", "nosniff"))
}

fn detect_content_type(path: &Path) -> String {
    let Ok(mut file) = FsFile::open(path) else {
        return "application/octet-stream".to_owned();
    };
    let mut sample = [0_u8; 8192];
    let read = file
        .by_ref()
        .take(sample.len() as u64)
        .read(&mut sample)
        .unwrap_or_default();
    let sample = &sample[..read];
    if sample.is_empty() {
        return "application/x-empty".to_owned();
    }
    if let Some(kind) = infer::get(sample) {
        return kind.mime_type().to_owned();
    }
    let Ok(text) = std::str::from_utf8(sample) else {
        return "application/octet-stream".to_owned();
    };
    let text = text.trim_start_matches('\u{feff}').trim_start();
    if (text.starts_with('{') || text.starts_with('[')) && serde_json::from_str::<serde_json::Value>(text).is_ok() {
        return "application/json".to_owned();
    }
    if text.starts_with("<!DOCTYPE html") || text.starts_with("<html") {
        return "text/html".to_owned();
    }
    if text.starts_with("<?xml") {
        return "text/xml".to_owned();
    }
    if text
        .chars()
        .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t' | '\u{000c}'))
    {
        return "application/octet-stream".to_owned();
    }
    "text/plain".to_owned()
}

fn valid_work_anniversary_path(path: &str) -> bool {
    let Some(file_name) = path.strip_prefix("storage/work_anniversary/") else {
        return false;
    };
    let Some((stem, extension)) = file_name.rsplit_once('.') else {
        return false;
    };
    if !matches!(extension, "png" | "jpg") {
        return false;
    }
    let Some((user_id, year)) = stem.split_once('_') else {
        return false;
    };
    !user_id.is_empty()
        && user_id.bytes().all(|byte| byte.is_ascii_digit())
        && year.len() == 4
        && year.bytes().all(|byte| byte.is_ascii_digit())
}

async fn table_exists(table: &str) -> laravel::Result<bool> {
    let count: i64 = db::query!("SELECT COUNT(*) AS total FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name = {table}")
        .scalar().await?.unwrap_or_default();
    Ok(count > 0)
}

async fn column_exists(table: &str, column: &str) -> laravel::Result<bool> {
    let count: i64 = db::query!("SELECT COUNT(*) AS total FROM information_schema.columns WHERE table_schema = DATABASE() AND table_name = {table} AND column_name = {column}")
        .scalar().await?.unwrap_or_default();
    Ok(count > 0)
}

async fn medical_record_file_allowed(path: &str, user: &User, division: &str) -> laravel::Result<bool> {
    if !table_exists("medical_records").await? {
        return Ok(false);
    }
    let has_scope = column_exists("medical_records", "visibility_scope").await?;
    let has_visum = column_exists("medical_records", "visum_letter_file_path").await?;
    let direct_record: Option<MedicalRecordFile> = match (has_scope, has_visum) {
        (true, true) => db::query!("SELECT COALESCE(visibility_scope, 'standard') AS visibility_scope, created_by FROM medical_records WHERE ktp_file_path = {path} OR mri_file_path = {path} OR visum_letter_file_path = {path} LIMIT 1")
            .select_one_as().await?,
        (true, false) => db::query!("SELECT COALESCE(visibility_scope, 'standard') AS visibility_scope, created_by FROM medical_records WHERE ktp_file_path = {path} OR mri_file_path = {path} LIMIT 1")
            .select_one_as().await?,
        (false, true) => db::query!("SELECT 'standard' AS visibility_scope, created_by FROM medical_records WHERE ktp_file_path = {path} OR mri_file_path = {path} OR visum_letter_file_path = {path} LIMIT 1")
            .select_one_as().await?,
        (false, false) => db::query!("SELECT 'standard' AS visibility_scope, created_by FROM medical_records WHERE ktp_file_path = {path} OR mri_file_path = {path} LIMIT 1")
            .select_one_as().await?,
    };
    if let Some(record) = direct_record {
        return medical_record_row_allowed(record, user, division).await;
    }
    if !table_exists("medical_record_supporting_images").await? {
        return Ok(false);
    }
    let supporting_record: Option<MedicalRecordFile> = if has_scope {
        db::query!("SELECT COALESCE(m.visibility_scope, 'standard') AS visibility_scope, m.created_by FROM medical_record_supporting_images s INNER JOIN medical_records m ON m.id = s.medical_record_id WHERE s.file_path = {path} LIMIT 1")
            .select_one_as().await?
    } else {
        db::query!("SELECT 'standard' AS visibility_scope, m.created_by FROM medical_record_supporting_images s INNER JOIN medical_records m ON m.id = s.medical_record_id WHERE s.file_path = {path} LIMIT 1")
            .select_one_as().await?
    };
    match supporting_record {
        Some(record) => medical_record_row_allowed(record, user, division).await,
        None => Ok(false),
    }
}

async fn medical_record_row_allowed(record: MedicalRecordFile, user: &User, division: &str) -> laravel::Result<bool> {
    match record.visibility_scope.as_deref().unwrap_or("standard") {
        "standard" => Ok(true),
        "forensic_private" => {
            if native_forensic_access(user, division) {
                return Ok(true);
            }
            if !table_exists("forensic_private_access_grants").await? {
                return Ok(false);
            }
            let available: Vec<AvailableColumn> = db::query!("SELECT column_name AS column_name FROM information_schema.columns WHERE table_schema = DATABASE() AND table_name = 'forensic_private_access_grants' AND column_name IN ('can_view_all', 'can_view_own', 'can_create', 'can_edit', 'can_delete')")
                .select_as().await?;
            let available: Vec<&str> = available.iter().map(|column| column.column_name.as_str()).collect();
            if available.len() == 5 {
                let grant: Option<ForensicGrant> = db::query!("SELECT can_view_all, can_view_own, can_create, can_edit, can_delete FROM forensic_private_access_grants WHERE medic_user_id = {user.id} LIMIT 1")
                    .select_one_as().await?;
                return Ok(grant.is_some_and(|grant| {
                    grant.can_view_all != 0
                        || ((grant.can_view_own != 0
                            || grant.can_create != 0
                            || grant.can_edit != 0
                            || grant.can_delete != 0)
                            && record.created_by == Some(user.id))
                }));
            }
            let mut can_view_all = false;
            let mut can_view_own = false;
            for column in ["can_view_all", "can_view_own", "can_create", "can_edit", "can_delete"] {
                if !available.contains(&column) {
                    continue;
                }
                let granted = match column {
                    "can_view_all" => db::query!("SELECT can_view_all FROM forensic_private_access_grants WHERE medic_user_id = {user.id} LIMIT 1").scalar::<i64>().await?.unwrap_or_default() != 0,
                    "can_view_own" => db::query!("SELECT can_view_own FROM forensic_private_access_grants WHERE medic_user_id = {user.id} LIMIT 1").scalar::<i64>().await?.unwrap_or_default() != 0,
                    "can_create" => db::query!("SELECT can_create FROM forensic_private_access_grants WHERE medic_user_id = {user.id} LIMIT 1").scalar::<i64>().await?.unwrap_or_default() != 0,
                    "can_edit" => db::query!("SELECT can_edit FROM forensic_private_access_grants WHERE medic_user_id = {user.id} LIMIT 1").scalar::<i64>().await?.unwrap_or_default() != 0,
                    "can_delete" => db::query!("SELECT can_delete FROM forensic_private_access_grants WHERE medic_user_id = {user.id} LIMIT 1").scalar::<i64>().await?.unwrap_or_default() != 0,
                    _ => false,
                };
                if column == "can_view_all" {
                    can_view_all = granted;
                } else {
                    can_view_own |= granted;
                }
            }
            Ok(can_view_all || (can_view_own && record.created_by == Some(user.id)))
        }
        _ => Ok(false),
    }
}

fn native_forensic_access(user: &User, division: &str) -> bool {
    let role = user
        .role
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    matches!(division, "Executive" | "Secretary" | "Forensic")
        || matches!(role.as_str(), "director" | "vice director")
        || (division == "Forensic" && role == "head manager")
        || (crate::authorization::is_programmer_roxwood(Some(&user.full_name)) && !division.is_empty())
}

async fn user_document_allowed(path: &str, user_id: i64, staff: bool) -> laravel::Result<bool> {
    if !table_exists("user_rh").await? {
        return Ok(false);
    }
    let document_columns = [
        "file_ktp",
        "file_sim",
        "file_kta",
        "file_skb",
        "file_kontrak_kerja",
        "sertifikat_heli",
        "sertifikat_operasi",
        "sertifikat_operasi_plastik",
        "sertifikat_operasi_kecil",
        "sertifikat_operasi_besar",
        "sertifikat_class_co_asst",
        "sertifikat_class_paramedic",
    ];
    let available_columns: Vec<AvailableColumn> = db::query!("SELECT column_name AS column_name FROM information_schema.columns WHERE table_schema = DATABASE() AND table_name = 'user_rh' AND column_name IN ('file_ktp', 'file_sim', 'file_kta', 'file_skb', 'file_kontrak_kerja', 'sertifikat_heli', 'sertifikat_operasi', 'sertifikat_operasi_plastik', 'sertifikat_operasi_kecil', 'sertifikat_operasi_besar', 'sertifikat_class_co_asst', 'sertifikat_class_paramedic', 'dokumen_lainnya')")
        .select_as().await?;
    let available_columns: Vec<String> = available_columns.into_iter().map(|column| column.column_name).collect();
    let mut owner_id: Option<i64> = None;
    for column in document_columns {
        if !available_columns.iter().any(|available| available == column) {
            continue;
        }
        owner_id = match column {
            "file_ktp" => {
                db::query!("SELECT id FROM user_rh WHERE file_ktp = {path} LIMIT 1")
                    .scalar()
                    .await?
            }
            "file_sim" => {
                db::query!("SELECT id FROM user_rh WHERE file_sim = {path} LIMIT 1")
                    .scalar()
                    .await?
            }
            "file_kta" => {
                db::query!("SELECT id FROM user_rh WHERE file_kta = {path} LIMIT 1")
                    .scalar()
                    .await?
            }
            "file_skb" => {
                db::query!("SELECT id FROM user_rh WHERE file_skb = {path} LIMIT 1")
                    .scalar()
                    .await?
            }
            "file_kontrak_kerja" => {
                db::query!("SELECT id FROM user_rh WHERE file_kontrak_kerja = {path} LIMIT 1")
                    .scalar()
                    .await?
            }
            "sertifikat_heli" => {
                db::query!("SELECT id FROM user_rh WHERE sertifikat_heli = {path} LIMIT 1")
                    .scalar()
                    .await?
            }
            "sertifikat_operasi" => {
                db::query!("SELECT id FROM user_rh WHERE sertifikat_operasi = {path} LIMIT 1")
                    .scalar()
                    .await?
            }
            "sertifikat_operasi_plastik" => {
                db::query!("SELECT id FROM user_rh WHERE sertifikat_operasi_plastik = {path} LIMIT 1")
                    .scalar()
                    .await?
            }
            "sertifikat_operasi_kecil" => {
                db::query!("SELECT id FROM user_rh WHERE sertifikat_operasi_kecil = {path} LIMIT 1")
                    .scalar()
                    .await?
            }
            "sertifikat_operasi_besar" => {
                db::query!("SELECT id FROM user_rh WHERE sertifikat_operasi_besar = {path} LIMIT 1")
                    .scalar()
                    .await?
            }
            "sertifikat_class_co_asst" => {
                db::query!("SELECT id FROM user_rh WHERE sertifikat_class_co_asst = {path} LIMIT 1")
                    .scalar()
                    .await?
            }
            "sertifikat_class_paramedic" => {
                db::query!("SELECT id FROM user_rh WHERE sertifikat_class_paramedic = {path} LIMIT 1")
                    .scalar()
                    .await?
            }
            _ => None,
        };
        if owner_id.is_some() {
            break;
        }
    }
    if owner_id.is_none() && available_columns.iter().any(|available| available == "dokumen_lainnya") {
        let search = format!("%{path}%");
        owner_id = db::query!("SELECT id FROM user_rh WHERE COALESCE(dokumen_lainnya, '') LIKE {search} LIMIT 1")
            .scalar()
            .await?;
    }
    Ok(owner_id.is_some_and(|owner_id| owner_id > 0 && (!staff || owner_id == user_id)))
}

#[derive(Clone, Copy)]
enum SecretaryAttachment {
    FileRecord,
    VisitAgenda,
    InternalCoordination,
    ConfidentialLetter,
}

async fn secretary_attachment_allowed(
    relative_path: &str,
    division: &str,
    attachment: SecretaryAttachment,
) -> laravel::Result<bool> {
    if !valid_division(division) {
        return Ok(false);
    }

    let scope: Option<FileScope> = match attachment {
        SecretaryAttachment::FileRecord => {
            if !table_exists("secretary_file_record_attachments").await?
                || !table_exists("secretary_file_records").await?
            {
                return Ok(false);
            }
            db::query!("SELECT r.owner_division AS division_scope FROM secretary_file_record_attachments a INNER JOIN secretary_file_records r ON r.id = a.record_id WHERE a.file_path = {relative_path} LIMIT 1")
                .select_one_as().await?
        }
        SecretaryAttachment::VisitAgenda => {
            if !table_exists("secretary_visit_agenda_attachments").await?
                || !table_exists("secretary_visit_agendas").await?
            {
                return Ok(false);
            }
            db::query!("SELECT r.owner_division AS division_scope FROM secretary_visit_agenda_attachments a INNER JOIN secretary_visit_agendas r ON r.id = a.agenda_id WHERE a.file_path = {relative_path} LIMIT 1")
                .select_one_as().await?
        }
        SecretaryAttachment::InternalCoordination => {
            if !table_exists("secretary_internal_coordination_attachments").await?
                || !table_exists("secretary_internal_coordinations").await?
            {
                return Ok(false);
            }
            db::query!("SELECT r.owner_division AS division_scope FROM secretary_internal_coordination_attachments a INNER JOIN secretary_internal_coordinations r ON r.id = a.coordination_id WHERE a.file_path = {relative_path} LIMIT 1")
                .select_one_as().await?
        }
        SecretaryAttachment::ConfidentialLetter => {
            if !table_exists("secretary_confidential_letter_attachments").await?
                || !table_exists("secretary_confidential_letters").await?
            {
                return Ok(false);
            }
            db::query!("SELECT r.owner_division AS division_scope FROM secretary_confidential_letter_attachments a INNER JOIN secretary_confidential_letters r ON r.id = a.letter_id WHERE a.file_path = {relative_path} LIMIT 1")
                .select_one_as().await?
        }
    };
    Ok(scope.is_some_and(|scope| normalize_division(scope.division_scope.as_deref().unwrap_or_default()) == division))
}

#[derive(Clone, Copy)]
enum DisciplinaryAttachment {
    Case,
    WarningLetter,
}

async fn disciplinary_attachment_allowed(
    relative_path: &str,
    user_id: i64,
    division: &str,
    attachment: DisciplinaryAttachment,
) -> laravel::Result<bool> {
    let can_view_all = division == "Disciplinary Committee";
    let permitted: Option<i64> = match attachment {
        DisciplinaryAttachment::Case => {
            if !table_exists("disciplinary_case_attachments").await? || !table_exists("disciplinary_cases").await? {
                return Ok(false);
            }
            db::query!("SELECT 1 FROM disciplinary_case_attachments a INNER JOIN disciplinary_cases c ON c.id = a.case_id WHERE a.file_path = {relative_path} AND ({can_view_all} = 1 OR c.subject_user_id = {user_id}) LIMIT 1")
                .scalar().await?
        }
        DisciplinaryAttachment::WarningLetter => {
            if !table_exists("disciplinary_warning_letter_attachments").await?
                || !table_exists("disciplinary_warning_letters").await?
            {
                return Ok(false);
            }
            db::query!("SELECT 1 FROM disciplinary_warning_letter_attachments a INNER JOIN disciplinary_warning_letters w ON w.id = a.warning_letter_id WHERE a.file_path = {relative_path} AND ({can_view_all} = 1 OR w.subject_user_id = {user_id}) LIMIT 1")
                .scalar().await?
        }
    };
    Ok(permitted.is_some())
}

fn normalize_division(value: &str) -> String {
    let raw = value.split_whitespace().collect::<Vec<_>>().join(" ");
    match raw.to_ascii_lowercase().as_str() {
        "medis" | "medical" | "devisi medis" | "divisi medis" | "division medis" => "Medis".to_owned(),
        "executive" | "devisi executive" | "divisi executive" | "division executive" => "Executive".to_owned(),
        "secretary" | "sekertaris" | "sekretaris" | "devisi sekertaris" | "divisi sekertaris"
        | "division secretary" => "Secretary".to_owned(),
        "human capital" | "devisi human capital" | "divisi human capital" | "division human capital" => {
            "Human Capital".to_owned()
        }
        "human resource" | "devisi human resource" | "divisi human resource" | "division human resource" => {
            "Human Resource".to_owned()
        }
        "disciplinary committee"
        | "discipline committee"
        | "disiplin committee"
        | "disiplin committe"
        | "deivisi disiplin committe"
        | "devisi disiplin committe"
        | "divisi disiplin committe"
        | "division disciplinary committee" => "Disciplinary Committee".to_owned(),
        "general affair" | "devisi general affair" | "divisi general affair" | "division general affair" => {
            "General Affair".to_owned()
        }
        "medical affair"
        | "devisi medical affair"
        | "divisi medical affair"
        | "division medical affair"
        | "specialist medical authority"
        | "devisi specialist medical authority"
        | "divisi specialist medical authority"
        | "division specialist medical authority" => "Medical Affair".to_owned(),
        "forensic" | "forensik" | "devisi forensic" | "divisi forensic" | "division forensic" => "Forensic".to_owned(),
        _ => raw,
    }
}

fn valid_division(value: &str) -> bool {
    matches!(
        value,
        "Medis"
            | "Executive"
            | "Secretary"
            | "Human Capital"
            | "Disciplinary Committee"
            | "Human Resource"
            | "General Affair"
            | "Medical Affair"
            | "Forensic"
    )
}

fn normalize_scope(value: Option<&str>) -> String {
    let raw = value
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    match raw.to_ascii_lowercase().as_str() {
        "" | "all" | "all division" | "all divisi" | "semua" | "semua divisi" => "All Divisi".to_owned(),
        "all divisi manajemen" | "all division management" | "semua divisi manajemen" => {
            "All Divisi Manajemen".to_owned()
        }
        _ => {
            let division = normalize_division(&raw);
            if valid_division(&division) {
                division
            } else {
                String::new()
            }
        }
    }
}

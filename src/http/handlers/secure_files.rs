use laravel::auth::Authenticated;
use laravel::db;
use laravel::prelude::{OrAbort, Query};
use laravel::storage::{self, FileResponse};

use super::attachment_previews::{PreviewQuery, path_from_query};
use crate::http::middleware::{normalize_division, normalize_role};
use crate::models::UserRh;

pub async fn show(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<PreviewQuery>,
) -> laravel::Result<FileResponse> {
    let path = path_from_query(&query)?;
    if !path.starts_with("storage/") {
        laravel::abort!(400);
    }
    let division: String =
        db::query!("SELECT coalesce(division,'') AS division FROM user_rh WHERE id={user.id}::bigint")
            .select_one()
            .await?
            .or_abort(403)?
            .try_get("division")?;
    let division = normalize_division(&division);
    let staff = normalize_role(&user.role) == "staff";
    let id = user.id as i32;
    let allowed = if let Some(name) = path.strip_prefix("storage/work_anniversary/") {
        let identifiers = name
            .strip_suffix(".png")
            .or_else(|| name.strip_suffix(".jpg"))
            .and_then(|stem| stem.split_once('_'))
            .filter(|(person, year)| {
                !person.is_empty()
                    && person.bytes().all(|c| c.is_ascii_digit())
                    && year.len() == 4
                    && year.bytes().all(|c| c.is_ascii_digit())
            })
            .and_then(|(person, year)| Some((person.parse::<i32>().ok()?, year.parse::<i16>().ok()?)));
        if let Some((person, year)) = identifiers {
            let unit = user.unit_code.as_deref().unwrap_or("roxwood");
            db::query!("SELECT 1 AS found FROM work_anniversary_greetings g JOIN user_rh u ON u.id=g.user_id WHERE g.user_id={person} AND g.anniversary_year={year} AND LOWER(coalesce(u.unit_code,'roxwood'))=LOWER({unit}) LIMIT 1")
                .select_one().await?.is_some()
        } else {
            false
        }
    } else if path.starts_with("storage/identity/") {
        true
    } else if path.starts_with("storage/reimbursements/") {
        db::query!("SELECT 1 AS found FROM reimbursements WHERE receipt_file={path} LIMIT 1")
            .select_one()
            .await?
            .is_some()
    } else if path.starts_with("storage/disciplinary/cases/") {
        let committee = division == "disciplinary committee";
        db::query!("SELECT 1 AS found FROM disciplinary_case_attachments a JOIN disciplinary_cases c ON c.id=a.case_id WHERE a.file_path={path} AND ({committee} OR c.subject_user_id={id}) LIMIT 1")
            .select_one().await?.is_some()
    } else if path.starts_with("storage/disciplinary/warning_letters/") {
        let committee = division == "disciplinary committee";
        db::query!("SELECT 1 AS found FROM disciplinary_warning_letter_attachments a JOIN disciplinary_warning_letters l ON l.id=a.warning_letter_id WHERE a.file_path={path} AND ({committee} OR l.subject_user_id={id}) LIMIT 1")
            .select_one().await?.is_some()
    } else if path.starts_with("storage/secretary/") {
        let rows = db::query!("SELECT r.owner_division FROM secretary_file_record_attachments a JOIN secretary_file_records r ON r.id=a.record_id WHERE a.file_path={path} UNION ALL SELECT r.owner_division FROM secretary_visit_agenda_attachments a JOIN secretary_visit_agendas r ON r.id=a.agenda_id WHERE a.file_path={path} UNION ALL SELECT r.owner_division FROM secretary_internal_coordination_attachments a JOIN secretary_internal_coordinations r ON r.id=a.coordination_id WHERE a.file_path={path} UNION ALL SELECT r.owner_division FROM secretary_confidential_letter_attachments a JOIN secretary_confidential_letters r ON r.id=a.letter_id WHERE a.file_path={path}")
            .select().await?;
        rows.iter().any(|row| {
            row.try_get::<String>("owner_division")
                .is_ok_and(|owner| normalize_division(&owner) == division)
        })
    } else if path.starts_with("storage/user_docs/") {
        let owner = db::query!("SELECT id FROM user_rh WHERE {path} IN (file_ktp,file_sim,file_kta,file_skb,file_kontrak_kerja,sertifikat_heli,sertifikat_operasi,sertifikat_operasi_plastik,sertifikat_operasi_kecil,sertifikat_operasi_besar,sertifikat_class_co_asst,sertifikat_class_paramedic) OR strpos(coalesce(dokumen_lainnya,''),{path})>0 LIMIT 1")
            .select_one().await?;
        owner.is_some_and(|row| row.try_get::<i32>("id").is_ok_and(|owner_id| owner_id == id || !staff))
    } else if path.starts_with("storage/applicants/") {
        !staff
            && db::query!("SELECT 1 AS found FROM applicant_documents WHERE file_path={path} LIMIT 1")
                .select_one()
                .await?
                .is_some()
    } else if path.starts_with("storage/restaurant_ktp/") {
        db::query!("SELECT 1 AS found FROM restaurant_consumptions WHERE ktp_file={path} AND (recipient_user_id={id} OR created_by={id} OR NOT {staff}) LIMIT 1")
            .select_one().await?.is_some()
    } else if path.starts_with("storage/letters/") {
        let rows = db::query!("SELECT r.division_scope FROM incoming_letter_attachments a JOIN incoming_letters r ON r.id=a.incoming_letter_id WHERE a.file_path={path} UNION ALL SELECT r.division_scope FROM outgoing_letter_attachments a JOIN outgoing_letters r ON r.id=a.outgoing_letter_id WHERE a.file_path={path} UNION ALL SELECT r.division_scope FROM meeting_minutes_attachments a JOIN meeting_minutes r ON r.id=a.meeting_minutes_id WHERE a.file_path={path}")
            .select().await?;
        !division.is_empty()
            && rows.iter().any(|row| {
                row.try_get::<String>("division_scope")
                    .is_ok_and(|scope| normalize_division(&scope) == division)
            })
    } else if path.starts_with("storage/general_affair/cooperation_inputs/") {
        matches!(division.as_str(), "general affair" | "executive" | "secretary")
    } else if path.starts_with("storage/police_badges/") {
        db::query!("SELECT 1 AS found FROM police_partnership_records WHERE badge_file_path={path} LIMIT 1")
            .select_one()
            .await?
            .is_some()
    } else if path.starts_with("storage/documents/") {
        db::query!("SELECT 1 AS found FROM document_files WHERE file_path={path} LIMIT 1")
            .select_one()
            .await?
            .is_some()
    } else if path.starts_with("storage/medical_records/") {
        let row = db::query!("SELECT id,visibility_scope FROM medical_records WHERE ktp_file_path={path} OR mri_file_path={path} OR visum_letter_file_path={path} UNION ALL SELECT r.id,r.visibility_scope FROM medical_record_supporting_images a JOIN medical_records r ON r.id=a.medical_record_id WHERE a.file_path={path} LIMIT 1")
            .select_one().await?;
        if let Some(row) = row {
            let record: i32 = row.try_get("id")?;
            let scope: String = row.try_get("visibility_scope")?;
            if scope == "forensic_private" {
                super::medical_records::ensure_private_record_access(&user, record).await?;
            } else {
                super::medical_records::ensure_record_access(&user, record).await?;
            }
            true
        } else {
            false
        }
    } else {
        false
    };
    if !allowed {
        laravel::abort!(403);
    }
    if !storage::exists(path).await? {
        laravel::abort!(404);
    }
    storage::response(path)
}

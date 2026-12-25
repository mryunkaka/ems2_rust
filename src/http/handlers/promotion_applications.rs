use laravel::OrAbort;
use laravel::auth::Authenticated;
use laravel::db;
use laravel::prelude::{Redirect, Valid};
use laravel::validation::invalid;
use serde::Serialize;

use crate::models::UserRh;

#[derive(Serialize)]
pub struct Eligibility {
    pub from: Option<String>,
    pub to: Option<String>,
    pub batch: Option<i32>,
    pub joined: Option<String>,
    pub days: Option<i32>,
    pub min_days: Option<i32>,
    pub notes: Option<String>,
    pub certificates: Vec<Certificate>,
    pub operations: Vec<Candidate>,
    pub minor: i32,
    pub major: i32,
    pub dpjp_minor: i32,
    pub dpjp_major: i32,
    pub min_minor: Option<i32>,
    pub min_major: Option<i32>,
    pub min_operations: Option<i32>,
    pub require_dpjp_minor: bool,
    pub require_dpjp_major: bool,
    pub blocked: Option<String>,
    pub pending: bool,
}

#[derive(Serialize)]
pub struct Certificate {
    pub label: String,
    pub available: bool,
}

#[derive(Serialize)]
pub struct Candidate {
    pub key: String,
    pub id: i32,
    pub patient: String,
    pub procedure: String,
    pub dpjp: String,
    pub role: String,
    pub level: String,
    pub has_ktp: bool,
    pub has_mri: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApplicationInput {
    #[validate(required, max_length(64))]
    to_position: String,
    #[serde(default)]
    operations: Vec<String>,
    #[validate(max_length(255))]
    case_title: Option<String>,
    #[validate(max_length(5000))]
    case_subject: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyApplicationInput {
    #[validate(required, max_length(64))]
    to_position: String,
    #[serde(default)]
    ops_medical_record_id: Vec<String>,
    #[serde(default)]
    ops_role: Vec<String>,
    #[serde(default)]
    ops_level: Vec<String>,
    #[serde(default)]
    ops_patient_name: Vec<String>,
    #[serde(default)]
    ops_procedure_name: Vec<String>,
    #[serde(default)]
    ops_dpjp: Vec<String>,
    #[validate(max_length(255))]
    case_title: Option<String>,
    #[validate(max_length(5000))]
    case_subject: Option<String>,
}

pub async fn legacy_store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyApplicationInput>,
) -> laravel::Result<Redirect> {
    if form.ops_medical_record_id.len() != form.ops_role.len() || form.ops_role.len() != form.ops_level.len() {
        invalid!(ops_role => "Format riwayat operasi tidak valid.");
    }
    let details = [&form.ops_patient_name, &form.ops_procedure_name, &form.ops_dpjp];
    if details.iter().any(|values| !values.is_empty())
        && details
            .iter()
            .any(|values| values.len() != form.ops_role.len() || values.iter().any(|v| v.trim().is_empty()))
    {
        invalid!(ops_role => "Lengkapi nama pasien, tindakan dan DPJP untuk setiap operasi.");
    }
    let eligible = eligibility(&user).await?;
    let mut operations = Vec::new();
    for ((id, role), level) in form
        .ops_medical_record_id
        .iter()
        .zip(&form.ops_role)
        .zip(&form.ops_level)
    {
        let id = id.parse::<i32>().ok().filter(|id| *id > 0);
        let Some(id) = id else {
            invalid!(ops_role => "Pilih rekam medis yang tersedia.");
        };
        let key = format!("{id}:{role}");
        if !eligible
            .operations
            .iter()
            .any(|candidate| candidate.key == key && candidate.level == *level)
        {
            invalid!(ops_role => "Peran atau tingkat operasi tidak sesuai rekam medis.");
        }
        operations.push(key);
    }
    save_application(
        &user,
        ApplicationInput {
            to_position: super::promotion_requests::normalize_position(&form.to_position),
            operations,
            case_title: form.case_title,
            case_subject: form.case_subject,
        },
        eligible,
    )
    .await
}

pub async fn eligibility(user: &UserRh) -> laravel::Result<Eligibility> {
    let id = user.id as i32;
    let row = db::query!(
        r#"SELECT position,batch,tanggal_masuk::text AS joined,
        ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date-tanggal_masuk)::integer AS days,
        sertifikat_class_paramedic,sertifikat_class_co_asst,sertifikat_operasi_kecil,sertifikat_operasi_plastik
        FROM user_rh WHERE id={id}"#
    )
    .select_one()
    .await?
    .or_abort(404)?;
    let from = row
        .try_get::<Option<String>>("position")?
        .map(|position| super::promotion_requests::normalize_position(&position));
    let to = match from.as_deref() {
        Some("trainee") => Some("paramedic"),
        Some("paramedic") => Some("co_asst"),
        Some("co_asst") => Some("general_practitioner"),
        _ => None,
    }
    .map(str::to_owned);
    let mut result = Eligibility {
        from: from.clone(),
        to: to.clone(),
        batch: row.try_get("batch")?,
        joined: row.try_get("joined")?,
        days: row.try_get("days")?,
        min_days: None,
        notes: None,
        certificates: vec![],
        operations: vec![],
        minor: 0,
        major: 0,
        dpjp_minor: 0,
        dpjp_major: 0,
        min_minor: None,
        min_major: None,
        min_operations: None,
        require_dpjp_minor: false,
        require_dpjp_major: false,
        blocked: None,
        pending: false,
    };
    let (Some(from), Some(to)) = (from, to) else {
        result.blocked = Some("Jalur kenaikan jabatan belum tersedia.".into());
        return Ok(result);
    };
    let pending = db::query!(
        r#"SELECT id FROM position_promotion_requests WHERE user_id={id}
        AND from_position={from} AND to_position={to} AND status='pending' LIMIT 1"#
    )
    .select_one()
    .await?;
    result.pending = pending.is_some();
    let req = db::query!(
        r#"SELECT min_days_since_join,min_operations,min_operations_minor,min_operations_major,
        dpjp_minor,dpjp_major,required_documents,notes,operation_type FROM position_promotion_requirements
        WHERE from_position={from} AND to_position={to} AND is_active=1"#
    )
    .select_one()
    .await?;
    let Some(req) = req else {
        result.blocked = Some("Syarat jalur belum diatur. Hubungi manager.".into());
        return Ok(result);
    };
    result.min_days = req.try_get("min_days_since_join")?;
    result.min_operations = req.try_get("min_operations")?;
    result.min_minor = req.try_get("min_operations_minor")?;
    result.min_major = req.try_get("min_operations_major")?;
    result.require_dpjp_minor = req.try_get::<Option<i16>>("dpjp_minor")?.unwrap_or(0) != 0;
    result.require_dpjp_major = req.try_get::<Option<i16>>("dpjp_major")?.unwrap_or(0) != 0;
    result.notes = req.try_get("notes")?;
    let operation_type: Option<String> = req.try_get("operation_type")?;
    if matches!(from.as_str(), "paramedic" | "co_asst") {
        let docs: Option<String> = req.try_get("required_documents")?;
        for doc in docs.unwrap_or_default().split(',').map(str::trim) {
            let (label, column) = match doc {
                "sertifikat_medical_class" if from == "co_asst" => {
                    ("Medical Class Co. Asst", "sertifikat_class_co_asst")
                }
                "sertifikat_medical_class" => ("Medical Class Paramedic", "sertifikat_class_paramedic"),
                "sertifikat_operasi_minor" => ("Sertifikat Operasi Minor", "sertifikat_operasi_kecil"),
                "sertifikat_operasi_plastik_basic" => {
                    ("Sertifikat Operasi Plastik Basic", "sertifikat_operasi_plastik")
                }
                _ => continue,
            };
            let value: Option<String> = row.try_get(column)?;
            result.certificates.push(Certificate {
                label: label.into(),
                available: value.is_some_and(|v| !v.trim().is_empty()),
            });
        }
        if result.certificates.is_empty() {
            let value: Option<String> = row.try_get("sertifikat_class_paramedic")?;
            result.certificates.push(Certificate {
                label: "Medical Class Paramedic".into(),
                available: value.is_some_and(|v| !v.trim().is_empty()),
            });
        }
        let unit = user.unit_code.as_deref().unwrap_or("roxwood");
        let can_choose_unit = super::medical_records::standard_record_manager(user).await?
            || matches!(user.role.as_str(), "Director" | "Vice Director");
        let rows = db::query!(r#"WITH participation AS (
            SELECT r.id,r.patient_name,r.jenis_operasi,r.operasi_type,r.created_at,d.full_name AS dpjp,'dpjp'::text AS role
            FROM medical_records r LEFT JOIN user_rh d ON d.id=r.doctor_id WHERE r.doctor_id={id} AND COALESCE(r.visibility_scope,'standard')='standard'
            UNION ALL
            SELECT r.id,r.patient_name,r.jenis_operasi,r.operasi_type,r.created_at,d.full_name,'assistant'
            FROM medical_records r LEFT JOIN user_rh d ON d.id=r.doctor_id
            WHERE COALESCE(r.visibility_scope,'standard')='standard' AND EXISTS (SELECT 1 FROM effective_medical_record_assistants a WHERE a.medical_record_id=r.id AND a.assistant_user_id={id})
        ) SELECT p.id,p.patient_name,p.jenis_operasi,p.operasi_type,p.dpjp,p.role,
          NULLIF(r.ktp_file_path,'') IS NOT NULL AS has_ktp,
          NULLIF(r.mri_file_path,'') IS NOT NULL AS has_mri
          FROM participation p JOIN medical_records r ON r.id=p.id
          LEFT JOIN user_rh doctor ON doctor.id=r.doctor_id
          LEFT JOIN user_rh creator ON creator.id=r.created_by
          WHERE ({can_choose_unit} OR lower(coalesce(doctor.unit_code,creator.unit_code,'roxwood'))=lower({unit}))
          AND NOT EXISTS (SELECT 1 FROM position_promotion_request_operations o
            JOIN position_promotion_requests q ON q.id=o.request_id WHERE q.user_id={id} AND q.status='approved'
              AND (o.medical_record_id=p.id OR (o.medical_record_id IS NULL AND o.patient_name=p.patient_name
                AND o.operation_role=p.role)))
          ORDER BY p.created_at DESC,p.id DESC"#).select().await?;
        for row in rows {
            let id: i32 = row.try_get("id")?;
            let role: String = row.try_get("role")?;
            let level: String = row.try_get("operasi_type")?;
            match (role.as_str(), level.as_str()) {
                ("assistant", "minor") => result.minor += 1,
                ("assistant", "major") => result.major += 1,
                ("dpjp", "minor") => result.dpjp_minor += 1,
                ("dpjp", "major") => result.dpjp_major += 1,
                _ => continue,
            }
            let usable = if from == "paramedic" {
                let matches_type = match operation_type.as_deref() {
                    Some("minor") if result.min_major.is_none() => level == "minor",
                    Some("major") if result.min_minor.is_none() => level == "major",
                    _ => true,
                };
                role == "assistant" && matches_type
            } else {
                (role == "dpjp" && level == "minor") || (role == "assistant" && level == "major")
            };
            if usable {
                result.operations.push(Candidate {
                    key: format!("{id}:{role}"),
                    id,
                    patient: row.try_get("patient_name")?,
                    procedure: row
                        .try_get::<Option<String>>("jenis_operasi")?
                        .unwrap_or_else(|| format!("Operasi {level}")),
                    dpjp: row.try_get::<Option<String>>("dpjp")?.unwrap_or_else(|| "—".into()),
                    role,
                    level,
                    has_ktp: row.try_get("has_ktp")?,
                    has_mri: row.try_get("has_mri")?,
                });
            }
        }
    }
    if result.pending {
        result.blocked = Some("Masih ada pengajuan yang menunggu review.".into());
    } else if result.min_days.is_some_and(|n| result.days.is_none_or(|d| d < n)) {
        result.blocked = Some("Masa kerja belum memenuhi syarat.".into());
    } else if result.certificates.iter().any(|c| !c.available) {
        result.blocked = Some("Sertifikat wajib belum lengkap.".into());
    } else if matches!(from.as_str(), "paramedic" | "co_asst") {
        let minor = if result.require_dpjp_minor {
            result.dpjp_minor
        } else {
            result.minor
        };
        let major = if result.require_dpjp_major {
            result.dpjp_major
        } else {
            result.major + result.dpjp_major
        };
        if result.min_minor.is_some_and(|n| minor < n)
            || result.min_major.is_some_and(|n| major < n)
            || (result.min_minor.is_none()
                && result.min_major.is_none()
                && result
                    .min_operations
                    .is_some_and(|n| result.operations.len() < n as usize))
        {
            result.blocked = Some("Riwayat operasi belum memenuhi syarat.".into());
        }
    }
    Ok(result)
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<ApplicationInput>,
) -> laravel::Result<Redirect> {
    let eligible = eligibility(&user).await?;
    save_application(&user, form, eligible).await
}

async fn save_application(user: &UserRh, form: ApplicationInput, eligible: Eligibility) -> laravel::Result<Redirect> {
    if let Some(message) = &eligible.blocked {
        invalid!(to_position => message.clone());
    }
    let (Some(from), Some(to)) = (eligible.from.as_ref(), eligible.to.as_ref()) else {
        invalid!(to_position => "Jalur kenaikan tidak tersedia.");
    };
    if to != &form.to_position {
        invalid!(to_position => "Tujuan kenaikan tidak valid.");
    }
    if from == "co_asst"
        && (form.case_title.as_deref().unwrap_or("").trim().is_empty()
            || form.case_subject.as_deref().unwrap_or("").trim().is_empty())
    {
        invalid!(case_title => "Judul dan isi laporan kasus wajib diisi.");
    }
    let mut selected = Vec::new();
    let mut keys = std::collections::HashSet::new();
    for key in &form.operations {
        if !keys.insert(key) {
            invalid!(operations => "Riwayat operasi ganda.");
        }
        let Some(candidate) = eligible.operations.iter().find(|c| &c.key == key) else {
            invalid!(operations => "Riwayat operasi tidak tersedia.");
        };
        selected.push(candidate);
    }
    if matches!(from.as_str(), "paramedic" | "co_asst") {
        // The legacy submission checks assistant counts for optional minor requirements.
        if !eligible.require_dpjp_minor && eligible.min_minor.is_some_and(|minimum| eligible.minor < minimum) {
            invalid!(operations => "Jumlah operasi minor sebagai asisten belum memenuhi syarat validasi pengajuan.");
        }
        if eligible.min_minor.is_none()
            && eligible.min_major.is_none()
            && eligible.min_operations.is_some_and(|n| (selected.len() as i32) < n)
        {
            invalid!(operations => "Pilih riwayat operasi yang memenuhi persyaratan.");
        }
    }
    let actor = user.id as i32;
    db::transaction(async |tx| {
        let current = db::query!(tx, "SELECT position FROM user_rh WHERE id={actor} FOR UPDATE")
            .select_one().await?.or_abort(404)?.try_get::<Option<String>>("position")?;
        if current.as_deref().map(super::promotion_requests::normalize_position).as_deref() != Some(from.as_str()) {
            invalid!(to_position => "Jabatan telah berubah.");
        }
        let pending = db::query!(tx, "SELECT id FROM position_promotion_requests WHERE user_id={actor} AND from_position={from} AND to_position={to} AND status='pending'")
            .select_one().await?;
        if pending.is_some() { invalid!(to_position => "Pengajuan masih menunggu review."); }
        let request = db::query!(tx, r#"INSERT INTO position_promotion_requests
            (user_id,from_position,to_position,status,requirement_notes_snapshot,min_days_since_join_snapshot,
             min_operations_snapshot,join_date_snapshot,batch_snapshot,duty_note_snapshot,case_title,case_subject,submitted_at)
            SELECT id,{from},{to},'pending',{eligible.notes},{eligible.min_days},{eligible.min_operations},tanggal_masuk,batch,
             CASE WHEN {from}='trainee' THEN {eligible.notes}::text ELSE NULL END,{form.case_title},{form.case_subject},
             CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' FROM user_rh WHERE id={actor} RETURNING id"#)
            .select_one().await?.or_abort(500)?.try_get::<i64>("id")?;
        for (index, candidate) in selected.iter().enumerate() {
            let order = (index + 1) as i32;
            let procedure = if candidate.level == "major" { "Operasi Mayor" } else { "Operasi Minor" };
            db::query!(tx, r#"INSERT INTO position_promotion_request_operations
                (request_id,sort_order,patient_name,procedure_name,dpjp,operation_role,operation_level,medical_record_id)
                VALUES ({request},{order},{candidate.patient},{procedure},{candidate.dpjp},{candidate.role},{candidate.level},{candidate.id})"#)
                .statement().await?;
        }
        Ok(())
    }).await?;
    Ok(Redirect::to("/dashboard/promotion-requests").with("status", "Pengajuan berhasil dikirim."))
}

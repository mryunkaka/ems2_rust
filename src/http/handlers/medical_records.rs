use laravel::auth::Authenticated;
use laravel::db;
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde::Serialize;

use crate::models::UserRh;

const MEDICAL_RECORD_TEMPLATE: &str = include_str!("../../../resources/medical-record-template.html");

#[derive(Serialize)]
struct RecordRow {
    id: i32,
    source_id: Option<i32>,
    record_code: String,
    created_at: Option<String>,
    patient_name: String,
    patient_occupation: Option<String>,
    patient_citizen_id: Option<String>,
    patient_gender: Option<String>,
    doctor_name: Option<String>,
    assistant_names: Option<String>,
    creator_name: Option<String>,
    operasi_type: String,
    jenis_operasi: Option<String>,
    can_modify: bool,
}

#[derive(Clone, Serialize)]
struct StaffOption {
    id: i32,
    full_name: String,
    position: String,
}

#[derive(Serialize)]
struct FormOptions {
    doctors: Vec<StaffOption>,
    assistants: Vec<StaffOption>,
}

#[derive(Serialize)]
struct EditRecord {
    id: i32,
    patient_name: String,
    patient_citizen_id: Option<String>,
    patient_occupation: Option<String>,
    patient_dob: Option<String>,
    patient_phone: Option<String>,
    patient_gender: Option<String>,
    patient_address: Option<String>,
    patient_status: Option<String>,
    ktp_exists: bool,
    medical_result_html: String,
    doctor_id: Option<i32>,
    operasi_type: String,
    jenis_operasi: Option<String>,
    assistant_ids: Vec<i32>,
    historical_assistants: Vec<String>,
}

#[laravel::query]
pub struct RecordFilters {
    #[validate(max_length(100))]
    search: Option<String>,
    from: Option<String>,
    to: Option<String>,
    #[validate(min_value(1), max_value(100000))]
    page: Option<i64>,
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreMedicalRecord {
    #[validate(one_of("standard", "forensic_private"))]
    visibility_scope: Option<String>,
    redirect_to: Option<String>,
    #[validate(image, max_kilobytes(5120))]
    mri_file: Option<UploadedFile>,
    #[validate(required, max_length(100))]
    patient_name: String,
    #[validate(required, max_length(50))]
    patient_citizen_id: String,
    #[validate(required, max_length(50))]
    patient_occupation: String,
    #[validate(required, date)]
    patient_dob: String,
    #[validate(max_length(20))]
    patient_phone: Option<String>,
    #[validate(required, one_of("Laki-laki", "Perempuan"))]
    patient_gender: String,
    #[validate(max_length(255))]
    patient_address: Option<String>,
    #[validate(max_length(50))]
    patient_status: Option<String>,
    #[validate(required, image, max_kilobytes(5120))]
    ktp_file: UploadedFile,
    #[serde(default)]
    #[validate(image, max_kilobytes(5120), max_items(10))]
    supporting_image_files: Vec<UploadedFile>,
    #[validate(image, max_kilobytes(5120))]
    visum_letter_file: Option<UploadedFile>,
    #[validate(required, max_length(100000))]
    medical_result_html: String,
    #[validate(required, min_value(1))]
    doctor_id: i32,
    #[validate(required, one_of("minor", "major"))]
    operasi_type: String,
    #[validate(max_length(255))]
    jenis_operasi: Option<String>,
    #[validate(required, min_items(1), max_items(10), distinct)]
    assistant_ids: Vec<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateMedicalRecord {
    #[validate(min_value(1))]
    id: Option<i32>,
    #[validate(one_of("standard", "forensic_private"))]
    visibility_scope: Option<String>,
    redirect_to: Option<String>,
    #[validate(image, max_kilobytes(5120))]
    mri_file: Option<UploadedFile>,
    #[validate(required, max_length(100))]
    patient_name: String,
    #[validate(required, max_length(50))]
    patient_citizen_id: String,
    #[validate(required, max_length(50))]
    patient_occupation: String,
    #[validate(required, date)]
    patient_dob: String,
    #[validate(max_length(20))]
    patient_phone: Option<String>,
    #[validate(required, one_of("Laki-laki", "Perempuan"))]
    patient_gender: String,
    #[validate(max_length(255))]
    patient_address: Option<String>,
    #[validate(max_length(50))]
    patient_status: Option<String>,
    #[validate(image, max_kilobytes(5120))]
    ktp_file: Option<UploadedFile>,
    #[validate(image, max_kilobytes(5120))]
    visum_letter_file: Option<UploadedFile>,
    #[serde(default)]
    #[validate(image, max_kilobytes(5120), max_items(10))]
    supporting_image_files: Vec<UploadedFile>,
    #[validate(required, max_length(100000))]
    medical_result_html: String,
    #[validate(required, min_value(1))]
    doctor_id: i32,
    #[validate(required, one_of("minor", "major"))]
    operasi_type: String,
    #[validate(max_length(255))]
    jenis_operasi: Option<String>,
    #[serde(default)]
    #[validate(max_items(10), distinct)]
    assistant_ids: Vec<i32>,
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<RecordFilters>,
    request: Request,
) -> laravel::Result<Page> {
    let search = filters.search.unwrap_or_default();
    let privileged = standard_record_manager(&user).await?;
    let (unit, can_choose_unit) = record_unit(&user, filters.unit.as_deref()).await?;
    let pattern = format!("%{}%", search.trim());
    let date_range_submitted = url::form_urlencoded::parse(request.uri().query().unwrap_or_default().as_bytes())
        .any(|(key, _)| key == "from" || key == "to");
    let valid_date = |value: Option<String>| {
        value
            .filter(|s| {
                chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
                    .is_ok_and(|date| date.format("%Y-%m-%d").to_string() == *s)
            })
            .unwrap_or_default()
    };
    let mut from = valid_date(filters.from);
    let mut to = valid_date(filters.to);
    if !from.is_empty() && !to.is_empty() && from > to {
        std::mem::swap(&mut from, &mut to);
    }
    let page = filters.page.unwrap_or(1);
    let offset = (page - 1) * 500;
    let default_period = search.trim().is_empty() && !date_range_submitted;
    let rows = db::query!(
        r#"WITH listed AS ( SELECT records.id, NULL::integer AS source_id, records.created_at AS sort_at,
                  COALESCE(NULLIF(BTRIM(records.record_code), ''), 'MR-' || LPAD(records.id::text, 6, '0')) AS record_code,
                  TO_CHAR(records.created_at, 'DD Mon YYYY HH24:MI') AS created_at,
                  records.patient_name, records.patient_occupation, records.patient_citizen_id,
                  records.patient_gender, coalesce(source_physician.physician_name,doctor.full_name) AS doctor_name,
                  (SELECT STRING_AGG(a.name, ', ' ORDER BY a.sort_order) FROM (
                    SELECT coalesce(team_name.full_name,staff.full_name) AS name, mra.sort_order FROM effective_medical_record_assistants mra
                    JOIN user_rh staff ON staff.id=mra.assistant_user_id
                    LEFT JOIN ems2_standard_record_team_names team_name ON team_name.medical_record_id=records.id
                      AND team_name.team_role='Asisten Operasi' AND team_name.citizen_id=lower(btrim(staff.citizen_id))
                    WHERE mra.medical_record_id=records.id
                    UNION ALL SELECT full_name || ' (riwayat sumber)', sort_order FROM medical_record_unlinked_assistants
                    WHERE medical_record_id=records.id AND resolved_user_id IS NULL
                  ) a) AS assistant_names,
                  coalesce(creator_name.full_name,creator.full_name) AS creator_name, records.operasi_type, records.jenis_operasi,
                  coalesce(records.source_provider,'') <> 'medical_center'
                    AND ({privileged} OR coalesce(records.created_by={user.id}::bigint,false)) AS can_modify
           FROM medical_records records
           LEFT JOIN user_rh doctor ON doctor.id = records.doctor_id
           LEFT JOIN ems2_standard_record_physician_names source_physician ON source_physician.medical_record_id=records.id
           LEFT JOIN user_rh creator ON creator.id = records.created_by
           LEFT JOIN ems2_standard_record_team_names creator_name ON creator_name.medical_record_id=records.id
             AND creator_name.team_role='Diinput Oleh' AND creator_name.citizen_id=lower(btrim(creator.citizen_id))
           WHERE COALESCE(records.visibility_scope, 'standard') = 'standard'
             AND LOWER(COALESCE(doctor.unit_code, creator.unit_code, 'roxwood')) = LOWER({unit})
             AND ({pattern} = '%%' OR CONCAT_WS(' ', records.patient_name, records.patient_occupation,
                  records.patient_citizen_id, records.jenis_operasi, records.record_code,
                  coalesce(source_physician.physician_name,doctor.full_name), coalesce(creator_name.full_name,creator.full_name),
                  (SELECT STRING_AGG(a.name, ' ') FROM (
                    SELECT coalesce(team_name.full_name,staff.full_name) AS name FROM effective_medical_record_assistants mra
                    JOIN user_rh staff ON staff.id=mra.assistant_user_id
                    LEFT JOIN ems2_standard_record_team_names team_name ON team_name.medical_record_id=records.id
                      AND team_name.team_role='Asisten Operasi' AND team_name.citizen_id=lower(btrim(staff.citizen_id))
                    WHERE mra.medical_record_id=records.id
                    UNION ALL SELECT full_name FROM medical_record_unlinked_assistants WHERE medical_record_id=records.id AND resolved_user_id IS NULL
                  ) a)) ILIKE {pattern})
             AND ({from} = '' OR records.created_at >= {from}::date)
             AND ({to} = '' OR records.created_at < ({to}::date + INTERVAL '1 day'))
             AND (NOT {default_period} OR records.created_at >=
                  ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - 6))
             AND (NOT {default_period} OR records.created_at <
                  ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date + 1))
           UNION ALL
           SELECT -s.source_id AS id, s.source_id, s.source_created_at AS sort_at,
                  s.record_code, to_char(s.source_created_at, 'DD Mon YYYY HH24:MI') AS created_at,
                  s.data->'cells'->>2 AS patient_name, s.data->'cells'->>3 AS patient_occupation,
                  s.data->'cells'->>4 AS patient_citizen_id, s.data->'cells'->>5 AS patient_gender,
                  s.data->'cells'->>6 AS doctor_name, s.data->'cells'->>7 AS assistant_names,
                  regexp_replace(s.data->'cells'->>8, ' Input dokumen$', '') AS creator_name,
                  CASE WHEN s.data->'cells'->>9 ILIKE 'Mayor%' THEN 'major'
                       WHEN s.data->'cells'->>9 ILIKE 'Minor%' THEN 'minor' ELSE 'unknown' END AS operasi_type,
                  nullif(regexp_replace(s.data->'cells'->>9, '^(Mayor|Minor) *[·:–-]? *', '', 'i'),'') AS jenis_operasi,
                  false AS can_modify
           FROM medical_record_source_snapshots s
           WHERE NOT s.identity_conflict AND lower(s.unit_code)=lower({unit})
             AND jsonb_array_length(coalesce(s.data->'cells','[]'::jsonb))>=5
             AND NOT EXISTS (
               SELECT 1 FROM medical_records r
               LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by
               WHERE r.record_code=s.record_code AND r.patient_name=s.data->'cells'->>2
                 AND coalesce(nullif(nullif(nullif(btrim(r.patient_citizen_id), '-'), '—'), ''), '')=coalesce(nullif(nullif(nullif(btrim(s.data->'cells'->>4), '-'), '—'), ''), '')
                 AND coalesce(r.visibility_scope,'standard')='standard'
                 AND lower(coalesce(d.unit_code,c.unit_code,'roxwood'))=lower({unit})
             )
             AND ({pattern}='%%' OR (s.data->'cells')::text ILIKE {pattern} OR s.record_code ILIKE {pattern})
             AND ({from}='' OR s.source_created_at >= {from}::date)
             AND ({to}='' OR s.source_created_at < ({to}::date + interval '1 day'))
             AND (NOT {default_period} OR s.source_created_at >= ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - 6))
             AND (NOT {default_period} OR s.source_created_at < ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date + 1))
           ) SELECT id,source_id,record_code,created_at,patient_name,patient_occupation,patient_citizen_id,
                    patient_gender,doctor_name,assistant_names,creator_name,operasi_type,jenis_operasi,can_modify
             FROM listed ORDER BY sort_at DESC NULLS LAST, id DESC
             LIMIT 501 OFFSET {offset}"#
    )
    .select()
    .await?;
    let has_next = rows.len() > 500;
    let rows = rows
        .into_iter()
        .take(500)
        .map(|row| {
            Ok(RecordRow {
                id: row.try_get("id")?,
                source_id: row.try_get("source_id")?,
                record_code: row.try_get("record_code")?,
                created_at: row.try_get("created_at")?,
                patient_name: row.try_get("patient_name")?,
                patient_occupation: row.try_get("patient_occupation")?,
                patient_citizen_id: row.try_get("patient_citizen_id")?,
                patient_gender: row.try_get("patient_gender")?,
                doctor_name: row.try_get("doctor_name")?,
                assistant_names: row.try_get("assistant_names")?,
                creator_name: row.try_get("creator_name")?,
                operasi_type: row.try_get("operasi_type")?,
                jenis_operasi: row.try_get("jenis_operasi")?,
                can_modify: row.try_get("can_modify")?,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;

    Ok(inertia::render(
        "MedicalRecords",
        props! { records => rows, search => search, from => from, to => to, page, has_next, default_period, unit, can_choose_unit },
    ))
}

pub async fn create(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    let options = staff_options(&user).await?;
    Ok(inertia::render(
        "MedicalRecordCreate",
        props! { options => options, template_html => MEDICAL_RECORD_TEMPLATE, draft_scope => user.id },
    ))
}

pub async fn edit(Authenticated(user): Authenticated<UserRh>, Params(record_id): Params<i32>) -> laravel::Result<Page> {
    ensure_standard_write_access(&user, record_id).await?;
    edit_record(&user, record_id, false).await
}

pub async fn edit_private(
    Authenticated(user): Authenticated<UserRh>,
    Params(record_id): Params<i32>,
) -> laravel::Result<Page> {
    ensure_private_write_access(&user, record_id, false).await?;
    edit_record(&user, record_id, true).await
}

async fn edit_record(user: &UserRh, record_id: i32, private: bool) -> laravel::Result<Page> {
    let scope = if private { "forensic_private" } else { "standard" };
    let row = db::query!(
        r#"SELECT id, patient_name, patient_citizen_id, patient_occupation,
                  TO_CHAR(patient_dob, 'YYYY-MM-DD') AS patient_dob, patient_phone,
                  patient_gender, patient_address, patient_status,
                  ktp_file_path IS NOT NULL AS ktp_exists, medical_result_html,
                  doctor_id, operasi_type, jenis_operasi
           FROM medical_records
           WHERE id = {record_id} AND COALESCE(visibility_scope, 'standard') = {scope}"#
    )
    .select_one()
    .await?
    .or_abort(404)?;
    let assistants = db::query!(
        r#"SELECT assistant_user_id FROM effective_medical_record_assistants
           WHERE medical_record_id = {record_id} ORDER BY sort_order, assistant_user_id"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| row.try_get("assistant_user_id"))
    .collect::<laravel::Result<Vec<i32>>>()?;
    let historical_assistants = db::query!(
        "SELECT full_name FROM medical_record_unlinked_assistants WHERE medical_record_id={record_id} AND resolved_user_id IS NULL ORDER BY sort_order,id"
    ).select().await?.into_iter().map(|row| row.try_get("full_name"))
        .collect::<laravel::Result<Vec<String>>>()?;
    let record = EditRecord {
        id: row.try_get("id")?,
        patient_name: row.try_get("patient_name")?,
        patient_citizen_id: row.try_get("patient_citizen_id")?,
        patient_occupation: row.try_get("patient_occupation")?,
        patient_dob: row.try_get("patient_dob")?,
        patient_phone: row.try_get("patient_phone")?,
        patient_gender: row.try_get("patient_gender")?,
        patient_address: row.try_get("patient_address")?,
        patient_status: row.try_get("patient_status")?,
        ktp_exists: row.try_get("ktp_exists")?,
        medical_result_html: row.try_get("medical_result_html")?,
        doctor_id: row.try_get("doctor_id")?,
        operasi_type: row.try_get("operasi_type")?,
        jenis_operasi: row.try_get("jenis_operasi")?,
        assistant_ids: assistants,
        historical_assistants,
    };
    let options = staff_options(user).await?;
    Ok(inertia::render(
        "MedicalRecordCreate",
        props! { options => options, template_html => MEDICAL_RECORD_TEMPLATE, record => Some(record), private => private },
    ))
}

async fn staff_options(user: &UserRh) -> laravel::Result<FormOptions> {
    let unit = user.unit_code.as_deref().unwrap_or("roxwood");
    let staff = db::query!(
        r#"SELECT id, full_name, position FROM user_rh
           WHERE is_active = 1 AND LOWER(COALESCE(unit_code, 'roxwood')) = LOWER({unit})
             AND position IN ('general_practitioner', 'specialist', 'paramedic', 'co_asst')
           ORDER BY full_name"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| {
        Ok(StaffOption {
            id: row.try_get("id")?,
            full_name: row.try_get("full_name")?,
            position: row.try_get("position")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let doctors = staff
        .iter()
        .filter(|person| {
            matches!(
                person.position.as_str(),
                "co_asst" | "general_practitioner" | "specialist"
            )
        })
        .cloned()
        .collect();
    Ok(FormOptions {
        doctors,
        assistants: staff,
    })
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<StoreMedicalRecord>,
) -> laravel::Result<Redirect> {
    store_record(user, form, false).await
}

pub async fn legacy_store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(mut form): Valid<StoreMedicalRecord>,
) -> laravel::Result<Redirect> {
    let private = form.visibility_scope.as_deref() == Some("forensic_private");
    if private {
        let permissions = crate::http::handlers::forensic_access::permissions(&user).await?;
        if !permissions.can_create || !(permissions.can_view_all || permissions.can_view_own) {
            laravel::abort!(403);
        }
    }
    if form.supporting_image_files.is_empty() {
        if let Some(file) = form.mri_file.take() {
            form.supporting_image_files.push(file);
        }
    }
    let redirect = legacy_record_redirect(form.redirect_to.as_deref(), private);
    let _ = store_record(user, form, private).await?;
    Ok(Redirect::to(redirect).with("status", "Rekam medis berhasil disimpan."))
}

fn legacy_record_redirect(target: Option<&str>, private: bool) -> &'static str {
    match target.map(str::trim) {
        Some("rekam_medis.php") => "/dashboard/medical-records/create",
        Some("forensic_medical_records.php") => "/dashboard/forensic/medical-create",
        Some("rekam_medis_list.php") => "/dashboard/medical-records",
        Some("forensic_medical_records_list.php") => "/dashboard/forensic/medical",
        _ if private => "/dashboard/forensic/medical",
        _ => "/dashboard/medical-records",
    }
}

pub async fn legacy_update(
    Authenticated(user): Authenticated<UserRh>,
    Valid(mut form): Valid<UpdateMedicalRecord>,
) -> laravel::Result<Redirect> {
    let Some(record_id) = form.id else {
        invalid!(id => "ID rekam medis wajib diisi.");
    };
    let record =
        db::query!("SELECT COALESCE(visibility_scope,'standard') AS scope FROM medical_records WHERE id={record_id}")
            .select_one()
            .await?
            .or_abort(404)?;
    let scope: String = record.try_get("scope")?;
    if !matches!(scope.as_str(), "standard" | "forensic_private") {
        laravel::abort!(404);
    }
    if form
        .visibility_scope
        .as_deref()
        .is_some_and(|requested| requested != scope)
    {
        laravel::abort!(403);
    }
    let private = scope == "forensic_private";
    if private {
        ensure_private_write_access(&user, record_id, false).await?;
    } else {
        ensure_standard_write_access(&user, record_id).await?;
    }
    if form.supporting_image_files.is_empty() {
        if let Some(file) = form.mri_file.take() {
            form.supporting_image_files.push(file);
        }
    }
    let redirect = legacy_record_redirect(form.redirect_to.as_deref(), private);
    let _ = update_record(&user, record_id, form, private).await?;
    Ok(Redirect::to(redirect).with("status", "Rekam medis berhasil diupdate."))
}

pub async fn legacy_private_create(Authenticated(_): Authenticated<UserRh>) -> Redirect {
    Redirect::to("/dashboard/forensic/medical-create")
}

pub async fn create_private(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    let p = crate::http::handlers::forensic_access::permissions(&user).await?;
    if !p.can_create || !(p.can_view_all || p.can_view_own) {
        laravel::abort!(403);
    }
    let options = staff_options(&user).await?;
    Ok(inertia::render(
        "MedicalRecordCreate",
        props! {options => options,template_html => MEDICAL_RECORD_TEMPLATE,private => true,draft_scope => user.id},
    ))
}

pub async fn store_private(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<StoreMedicalRecord>,
) -> laravel::Result<Redirect> {
    let p = crate::http::handlers::forensic_access::permissions(&user).await?;
    if !p.can_create || !(p.can_view_all || p.can_view_own) {
        laravel::abort!(403);
    }
    store_record(user, form, true).await
}

fn requires_major_operation(name: Option<&str>) -> bool {
    let name = name.unwrap_or_default().to_ascii_lowercase();
    name.contains("orif") || name.contains("open reduction internal fixation")
}

async fn validate_patient_dob(value: &str) -> laravel::Result<()> {
    let parsed = chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").ok();
    let Some(date) = parsed.filter(|date| date.format("%Y-%m-%d").to_string() == value) else {
        invalid!(patient_dob => "Tanggal lahir tidak valid.");
    };
    let today = db::query!("SELECT (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date::text AS today")
        .select_one()
        .await?
        .or_abort(500)?;
    let today: String = today.try_get("today")?;
    if value < "1900-01-01" || date.format("%Y-%m-%d").to_string() > today {
        invalid!(patient_dob => "Tanggal lahir harus antara 1 Januari 1900 dan hari ini.");
    }
    Ok(())
}

async fn store_record(user: UserRh, mut form: StoreMedicalRecord, private: bool) -> laravel::Result<Redirect> {
    validate_patient_dob(&form.patient_dob).await?;
    if requires_major_operation(form.jenis_operasi.as_deref()) {
        form.operasi_type = "major".to_owned();
    }
    if private && form.supporting_image_files.is_empty() {
        invalid!(supporting_image_files => "Foto pendukung rekam medis private wajib minimal satu file.");
    }
    validate_medical_team(&user, form.doctor_id, &form.operasi_type, &form.assistant_ids).await?;

    let visibility = if private { "forensic_private" } else { "standard" };
    let visum_path = if private {
        match form.visum_letter_file {
            Some(file) => Some(file.store("medical_records/visum").await?),
            None => None,
        }
    } else {
        None
    };
    let ktp_path = form.ktp_file.store("medical_records/ktp").await?;
    let mut supporting_paths = Vec::new();
    for file in form.supporting_image_files {
        supporting_paths.push(file.store("medical_records/mri").await?);
    }
    let mri_path = if supporting_paths.is_empty() {
        None
    } else {
        Some(supporting_paths.remove(0))
    };
    let code = db::query!(r#"SELECT 'MR-' || TO_CHAR(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta', 'YYYYMMDD-HH24MISS') || '-' || UPPER(LPAD(TO_HEX(FLOOR(RANDOM() * 65536)::integer), 4, '0')) AS code"#)
        .select_one().await?.or_abort(500)?;
    let record_code: String = code.try_get("code")?;
    let assistant_id = form.assistant_ids[0];
    let result_html = sanitize_medical_result(&form.medical_result_html);
    if !has_medical_result_text(&result_html) {
        invalid!(medical_result_html => "Hasil rekam medis wajib diisi.");
    }
    let creator_id = user.id as i32;
    let patient_address = form.patient_address.unwrap_or_else(|| "INDONESIA".to_owned());
    let record_id = db::transaction(async |tx| {
        let record = db::query!(
            tx,
            r#"INSERT INTO medical_records
               (record_code, patient_name, patient_citizen_id, patient_occupation, patient_dob, patient_phone,
                patient_gender, patient_address, patient_status, ktp_file_path, mri_file_path, medical_result_html, visum_letter_file_path,
                doctor_id, assistant_id, operasi_type, jenis_operasi, visibility_scope, created_by, created_at, updated_at)
               VALUES ({record_code}, {form.patient_name}, {form.patient_citizen_id}, {form.patient_occupation},
                {form.patient_dob}::date, {form.patient_phone}, {form.patient_gender}, {patient_address},
                {form.patient_status}, {ktp_path}, {mri_path}, {result_html}, {visum_path}, {form.doctor_id}, {assistant_id},
                {form.operasi_type}, {form.jenis_operasi}, {visibility}, {creator_id},
                CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta', CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')
               RETURNING id"#
        )
        .select_one()
        .await?
        .or_abort(500)?;
        let record_id: i32 = record.try_get("id")?;
        for (index, assistant_user_id) in form.assistant_ids.iter().enumerate() {
            let sort_order = (index + 1) as i32;
            db::query!(
                tx,
                r#"INSERT INTO medical_record_assistants (medical_record_id, assistant_user_id, sort_order)
                   VALUES ({record_id}, {assistant_user_id}, {sort_order})"#
            )
            .statement()
            .await?;
        }
        for (index, file_path) in supporting_paths.iter().enumerate() {
            let sort_order = (index + 1) as i32;
            db::query!(
                tx,
                r#"INSERT INTO medical_record_supporting_images (medical_record_id, file_path, sort_order)
                   VALUES ({record_id}, {file_path}, {sort_order})"#
            )
            .statement()
            .await?;
        }
        if private {
            db::query!(tx, "INSERT INTO forensic_resource_audits (actor_id,resource_type,resource_id,action) VALUES ({user.id}::bigint,'medical',{record_id},'create')").statement().await?;
            db::query!(tx, "INSERT INTO forensic_private_record_logs (medical_record_id,resource_type,action,actor_user_id,actor_name_snapshot) VALUES ({record_id},'rekam_medis_private','created',{user.id}::bigint,{user.full_name})").statement().await?;
        }
        if !private {
            let tier = if form.operasi_type == "major" { "Mayor" } else { "Minor" };
            let operation = form.jenis_operasi.as_deref().filter(|s| !s.trim().is_empty()).unwrap_or(tier);
            let message = format!("Pasien: {}\nNo. Rekam Medis: {record_code}\nJenis Operasi: {operation}\nKategori: {tier}\nDiinput oleh: {}", form.patient_name, user.full_name);
            let mut recipients = form.assistant_ids.clone();
            recipients.push(form.doctor_id);
            recipients.sort_unstable();
            recipients.dedup();
            for recipient in recipients {
                db::query!(tx, "INSERT INTO user_inbox (user_id,title,message,type,is_read)
                    VALUES ({recipient},'Kontak Masuk Rekam Medis',{message},'medical_record',0)")
                    .statement().await?;
            }
            crate::actions::medical_reductions::sync_requests(
                tx,
                record_id,
                form.doctor_id,
                &form.assistant_ids,
                &form.operasi_type,
                creator_id,
            )
            .await?;
        }
        Ok(record_id)
    })
    .await?;
    if !private {
        if let Err(error) =
            crate::actions::medical_record_validation::enqueue_validation(Some(record_id), Some(creator_id)).await
        {
            eprintln!("Medical record validation enqueue failed: {error}");
        }
    }
    Ok(Redirect::to(if private {
        "/dashboard/forensic/medical"
    } else {
        "/dashboard/medical-records"
    }))
}

pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Params(record_id): Params<i32>,
    Valid(form): Valid<UpdateMedicalRecord>,
) -> laravel::Result<Redirect> {
    ensure_standard_write_access(&user, record_id).await?;
    update_record(&user, record_id, form, false).await
}

pub async fn update_private(
    Authenticated(user): Authenticated<UserRh>,
    Params(record_id): Params<i32>,
    Valid(form): Valid<UpdateMedicalRecord>,
) -> laravel::Result<Redirect> {
    ensure_private_write_access(&user, record_id, false).await?;
    update_record(&user, record_id, form, true).await
}

async fn update_record(
    user: &UserRh,
    record_id: i32,
    mut form: UpdateMedicalRecord,
    private: bool,
) -> laravel::Result<Redirect> {
    validate_patient_dob(&form.patient_dob).await?;
    if requires_major_operation(form.jenis_operasi.as_deref()) {
        form.operasi_type = "major".to_owned();
    }
    let scope = if private { "forensic_private" } else { "standard" };
    let _record = db::query!(
        r#"SELECT id FROM medical_records
           WHERE id = {record_id} AND COALESCE(visibility_scope, 'standard') = {scope}"#
    )
    .select_one()
    .await?
    .or_abort(404)?;

    if form.assistant_ids.is_empty() {
        let history =
            db::query!("SELECT id FROM medical_record_unlinked_assistants WHERE medical_record_id={record_id} AND resolved_user_id IS NULL LIMIT 1")
                .select_one()
                .await?;
        if history.is_none() {
            invalid!(assistant_ids => "Pilih minimal satu asisten medis.");
        }
    }

    validate_medical_team(user, form.doctor_id, &form.operasi_type, &form.assistant_ids).await?;
    let visum_path = if private {
        match form.visum_letter_file {
            Some(file) => Some(file.store("medical_records/visum").await?),
            None => None,
        }
    } else {
        None
    };
    let ktp_path = match form.ktp_file {
        Some(file) => Some(file.store("medical_records/ktp").await?),
        None => None,
    };
    let mut supporting_paths = Vec::new();
    for file in form.supporting_image_files {
        supporting_paths.push(file.store("medical_records/mri").await?);
    }
    let result_html = sanitize_medical_result(&form.medical_result_html);
    if !has_medical_result_text(&result_html) {
        invalid!(medical_result_html => "Hasil rekam medis wajib diisi.");
    }
    let assistant_id = form.assistant_ids.first().copied();
    let patient_address = form.patient_address.unwrap_or_else(|| "INDONESIA".to_owned());

    db::transaction(async |tx| {
        let current = db::query!(tx, "SELECT mri_file_path FROM medical_records WHERE id={record_id} AND COALESCE(visibility_scope,'standard')={scope} FOR UPDATE")
            .select_one().await?.or_abort(404)?;
        let current_mri: Option<String> = current.try_get("mri_file_path")?;
        let mut new_images = supporting_paths.iter();
        let primary_image = if current_mri.as_deref().is_none_or(|path| path.trim().is_empty()) {
            new_images.next()
        } else {
            None
        };
        db::query!(
            tx,
            r#"UPDATE medical_records SET
                 patient_name = {form.patient_name}, patient_citizen_id = {form.patient_citizen_id},
                 patient_occupation = {form.patient_occupation}, patient_dob = {form.patient_dob}::date,
                 patient_phone = {form.patient_phone}, patient_gender = {form.patient_gender},
                 patient_address = {patient_address}, patient_status = {form.patient_status},
                 ktp_file_path = COALESCE({ktp_path}, ktp_file_path),
                 visum_letter_file_path = COALESCE({visum_path}, visum_letter_file_path),
                 mri_file_path = COALESCE(NULLIF(mri_file_path, ''), {primary_image}),
                 medical_result_html = {result_html}, doctor_id = {form.doctor_id},
                 assistant_id = {assistant_id}, operasi_type = {form.operasi_type},
                 jenis_operasi = {form.jenis_operasi}, updated_at = CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
               WHERE id = {record_id} AND COALESCE(visibility_scope, 'standard') = {scope}"#
        )
        .statement()
        .await?;
        db::query!(
            tx,
            "DELETE FROM medical_record_assistants WHERE medical_record_id = {record_id}"
        )
        .statement()
        .await?;
        for (index, assistant_user_id) in form.assistant_ids.iter().enumerate() {
            let sort_order = (index + 1) as i32;
            db::query!(
                tx,
                r#"INSERT INTO medical_record_assistants (medical_record_id, assistant_user_id, sort_order)
                   VALUES ({record_id}, {assistant_user_id}, {sort_order})"#
            )
            .statement()
            .await?;
        }
        if private {
            db::query!(tx, "INSERT INTO forensic_resource_audits (actor_id,resource_type,resource_id,action) VALUES ({user.id}::bigint,'medical',{record_id},'edit')")
                .statement().await?;
            db::query!(tx, "INSERT INTO forensic_private_record_logs (medical_record_id,resource_type,action,actor_user_id,actor_name_snapshot) VALUES ({record_id},'rekam_medis_private','edited',{user.id}::bigint,{user.full_name})")
                .statement().await?;
        } else { crate::actions::medical_reductions::sync_requests(
            tx,
            record_id,
            form.doctor_id,
            &form.assistant_ids,
            &form.operasi_type,
            user.id as i32,
        )
        .await?; }
        if !supporting_paths.is_empty() {
            let last = db::query!(tx, "SELECT COALESCE(MAX(sort_order),0)::int AS last_order FROM medical_record_supporting_images WHERE medical_record_id={record_id}")
                .select_one().await?.or_abort(500)?;
            let mut sort_order: i32 = last.try_get("last_order")?;
            for file_path in new_images {
                sort_order += 1;
                db::query!(
                    tx,
                    r#"INSERT INTO medical_record_supporting_images (medical_record_id, file_path, sort_order)
                       VALUES ({record_id}, {file_path}, {sort_order})"#
                )
                .statement()
                .await?;
            }
        }
        Ok(())
    })
    .await?;

    Ok(Redirect::to(&if private {
        format!("/dashboard/forensic/medical/{record_id}")
    } else {
        format!("/dashboard/medical-records/{record_id}")
    }))
}

pub async fn destroy(
    Authenticated(user): Authenticated<UserRh>,
    Params(record_id): Params<i32>,
) -> laravel::Result<Redirect> {
    ensure_standard_write_access(&user, record_id).await?;
    let paths = db::transaction(async |tx| {
        let row = db::query!(
            tx,
            "SELECT ktp_file_path,mri_file_path,visum_letter_file_path FROM medical_records WHERE id = {record_id}
            AND COALESCE(visibility_scope, 'standard') = 'standard' FOR UPDATE"
        )
        .select_one()
        .await?;
        let Some(row) = row else {
            laravel::abort!(404);
        };
        let mut paths = vec![
            row.try_get::<Option<String>>("ktp_file_path")?,
            row.try_get("mri_file_path")?,
            row.try_get("visum_letter_file_path")?,
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
        for image in db::query!(
            tx,
            "SELECT file_path FROM medical_record_supporting_images WHERE medical_record_id={record_id}"
        )
        .select()
        .await?
        {
            paths.push(image.try_get("file_path")?);
        }
        crate::actions::medical_reductions::cancel_pending(tx, record_id, user.id as i32).await?;
        db::query!(tx, "DELETE FROM medical_records WHERE id = {record_id}")
            .statement()
            .await?;
        Ok(paths)
    })
    .await?;
    let disk = laravel::storage::disk("local")?;
    for path in paths
        .into_iter()
        .filter(|path| path.starts_with("medical_records/") && !path.contains(".."))
    {
        let referenced: bool = db::query!(
            r#"SELECT EXISTS(SELECT 1 FROM medical_records WHERE ktp_file_path={path} OR mri_file_path={path}
                OR visum_letter_file_path={path} UNION ALL
                SELECT 1 FROM medical_record_supporting_images WHERE file_path={path}) AS referenced"#
        )
        .select_one()
        .await?
        .expect("attachment reference")
        .try_get("referenced")?;
        if !referenced {
            let _ = disk.delete(&path).await;
        }
    }
    Ok(Redirect::to("/dashboard/medical-records"))
}

pub(crate) async fn record_unit(user: &UserRh, requested: Option<&str>) -> laravel::Result<(String, bool)> {
    crate::http::unit_scope::selected_account_unit(user, requested).await
}

pub(crate) async fn standard_record_manager(user: &UserRh) -> laravel::Result<bool> {
    if user.is_programmer_roxwood() {
        return Ok(true);
    }
    let row = db::query!(
        "SELECT lower(coalesce(division,'')) LIKE '%executive%' AS privileged FROM user_rh WHERE id={user.id}::bigint"
    )
    .select_one()
    .await?;
    Ok(row
        .map(|r| r.try_get::<bool>("privileged"))
        .transpose()?
        .unwrap_or(false))
}

pub(crate) async fn can_modify_standard_record(user: &UserRh, record_id: i32) -> laravel::Result<bool> {
    let privileged = standard_record_manager(user).await?;
    let row = db::query!(
        "SELECT coalesce(source_provider,'') <> 'medical_center'
           AND ({privileged} OR coalesce(created_by={user.id}::bigint,false)) AS allowed
         FROM medical_records WHERE id={record_id} AND coalesce(visibility_scope,'standard')='standard'"
    )
    .select_one()
    .await?;
    Ok(row.map(|r| r.try_get::<bool>("allowed")).transpose()?.unwrap_or(false))
}

async fn ensure_standard_write_access(user: &UserRh, record_id: i32) -> laravel::Result<()> {
    ensure_record_access(user, record_id).await?;
    if !can_modify_standard_record(user, record_id).await? {
        laravel::abort!(403);
    }
    Ok(())
}

pub(crate) async fn ensure_record_access(user: &UserRh, record_id: i32) -> laravel::Result<()> {
    let unit = user.unit_code.as_deref().unwrap_or("roxwood");
    let (_, can_choose_unit) = record_unit(user, None).await?;
    let record = db::query!(
        r#"SELECT r.id FROM medical_records r
        LEFT JOIN user_rh doctor ON doctor.id = r.doctor_id
        LEFT JOIN user_rh creator ON creator.id = r.created_by
        WHERE r.id = {record_id} AND COALESCE(r.visibility_scope, 'standard') = 'standard'
        AND ({can_choose_unit} OR LOWER(COALESCE(doctor.unit_code, creator.unit_code, 'roxwood')) = LOWER({unit}))"#
    )
    .select_one()
    .await?;
    if record.is_none() {
        laravel::abort!(404);
    }
    Ok(())
}

pub(crate) async fn ensure_private_record_access(user: &UserRh, record_id: i32) -> laravel::Result<()> {
    let permissions = crate::http::handlers::forensic_access::permissions(user).await?;
    if !permissions.can_view_all && !permissions.can_view_own {
        laravel::abort!(403);
    }
    let row = db::query!(
        r#"SELECT id FROM medical_records WHERE id={record_id}
        AND visibility_scope='forensic_private'
        AND ({permissions.can_view_all} OR ({permissions.can_view_own} AND created_by={user.id}::bigint))"#
    )
    .select_one()
    .await?;
    if row.is_none() {
        laravel::abort!(404);
    }
    Ok(())
}

async fn ensure_private_write_access(user: &UserRh, record_id: i32, delete: bool) -> laravel::Result<()> {
    let permissions = crate::http::handlers::forensic_access::permissions(user).await?;
    if (delete && !permissions.can_delete) || (!delete && !permissions.can_edit) {
        laravel::abort!(403);
    }
    ensure_private_record_access(user, record_id).await
}

pub async fn destroy_private(
    Authenticated(user): Authenticated<UserRh>,
    Params(record_id): Params<i32>,
) -> laravel::Result<Redirect> {
    ensure_private_write_access(&user, record_id, true).await?;
    let paths = db::transaction(async |tx| {
        let row = db::query!(tx, "SELECT ktp_file_path,mri_file_path,visum_letter_file_path FROM medical_records WHERE id={record_id} AND visibility_scope='forensic_private' FOR UPDATE")
            .select_one().await?.or_abort(404)?;
        let linked = db::query!(tx, "SELECT id FROM forensic_private_patients WHERE medical_record_id={record_id} LIMIT 1")
            .select_one().await?;
        if linked.is_some() {
            laravel::abort!(409);
        }
        let mut paths = vec![row.try_get::<Option<String>>("ktp_file_path")?, row.try_get("mri_file_path")?, row.try_get("visum_letter_file_path")?]
            .into_iter().flatten().collect::<Vec<_>>();
        for image in db::query!(tx, "SELECT file_path FROM medical_record_supporting_images WHERE medical_record_id={record_id}").select().await? {
            paths.push(image.try_get("file_path")?);
        }
        db::query!(tx, "INSERT INTO forensic_resource_audits (actor_id,resource_type,resource_id,action) VALUES ({user.id}::bigint,'medical',{record_id},'delete')").statement().await?;
        db::query!(tx, "INSERT INTO forensic_private_record_logs (medical_record_id,resource_type,action,actor_user_id,actor_name_snapshot) VALUES ({record_id},'rekam_medis_private','deleted',{user.id}::bigint,{user.full_name})").statement().await?;
        db::query!(tx, "DELETE FROM medical_records WHERE id={record_id} AND visibility_scope='forensic_private'").statement().await?;
        Ok(paths)
    }).await?;
    let disk = laravel::storage::disk("local")?;
    for path in paths
        .into_iter()
        .filter(|path| path.starts_with("medical_records/") && !path.contains(".."))
    {
        let _ = disk.delete(&path).await;
    }
    Ok(Redirect::to("/dashboard/forensic/medical"))
}

async fn validate_medical_team(
    user: &UserRh,
    doctor_id: i32,
    operasi_type: &str,
    assistant_ids: &[i32],
) -> laravel::Result<()> {
    let unit = user.unit_code.as_deref().unwrap_or("roxwood");
    for assistant_id in assistant_ids {
        let assistant = db::query!(
            r#"SELECT id FROM user_rh WHERE id = {assistant_id} AND is_active = 1
                 AND LOWER(COALESCE(unit_code, 'roxwood')) = LOWER({unit})
                 AND position IN ('paramedic', 'co_asst', 'general_practitioner', 'specialist')"#
        )
        .select_one()
        .await?;
        if assistant.is_none() {
            invalid!(assistant_ids => "Pilih asisten medis aktif yang tersedia.");
        }
    }
    let doctor = db::query!(
        r#"SELECT id FROM user_rh WHERE id = {doctor_id} AND is_active = 1
             AND LOWER(COALESCE(unit_code, 'roxwood')) = LOWER({unit})
             AND (position IN ('general_practitioner', 'specialist')
                  OR ({operasi_type} = 'minor' AND position = 'co_asst'))"#
    )
    .select_one()
    .await?;
    if doctor.is_none() {
        invalid!(doctor_id => "DPJP tidak valid atau tidak aktif.");
    }
    Ok(())
}

fn has_medical_result_text(sanitized: &str) -> bool {
    let mut in_tag = false;
    let mut text = String::new();
    for character in sanitized.chars() {
        match character {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => text.push(character),
            _ => {}
        }
    }
    !html_escape::decode_html_entities(&text).trim().is_empty()
}

pub(crate) fn sanitize_medical_result(input: &str) -> String {
    let mut remaining = input;
    let mut output = String::with_capacity(input.len());
    let allowed = [
        "h1", "h2", "h3", "h4", "h5", "h6", "p", "div", "span", "ul", "ol", "li", "strong", "b", "em", "i", "u", "s",
        "strike", "br", "a",
    ];

    while let Some(start) = remaining.find('<') {
        output.push_str(&remaining[..start]);
        let after_open = &remaining[start + 1..];
        let Some(end) = after_open.find('>') else {
            output.push_str("&lt;");
            remaining = after_open;
            continue;
        };
        let raw_tag = after_open[..end].trim();
        let closing = raw_tag.starts_with('/');
        let tag_name = raw_tag
            .trim_start_matches('/')
            .split(|character: char| character.is_whitespace() || character == '/')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        let next = &after_open[end + 1..];

        if !closing && matches!(tag_name.as_str(), "script" | "style") {
            let lower_next = next.to_ascii_lowercase();
            if let Some(close_start) = lower_next.find(&format!("</{tag_name}")) {
                let close_tail = &next[close_start..];
                if let Some(close_end) = close_tail.find('>') {
                    remaining = &close_tail[close_end + 1..];
                    continue;
                }
            }
            break;
        }

        if tag_name == "font" {
            if closing {
                output.push_str("</span>");
            } else {
                output.push_str("<span");
                if let Some(color) = medical_attribute(raw_tag, "color").filter(|color| safe_color(color)) {
                    output.push_str(&format!(" style=\"color: {color}\""));
                }
                output.push('>');
            }
        } else if allowed.contains(&tag_name.as_str()) {
            if tag_name == "br" {
                output.push_str("<br>");
            } else if closing {
                output.push_str(&format!("</{tag_name}>"));
            } else {
                output.push('<');
                output.push_str(&tag_name);
                if tag_name == "a" {
                    if let Some(href) = medical_attribute(raw_tag, "href").and_then(|value| {
                        let decoded = html_escape::decode_html_entities(&value);
                        let url = url::Url::parse(&decoded).ok()?;
                        (matches!(url.scheme(), "http" | "https")
                            && url.username().is_empty()
                            && url.password().is_none()
                            && decoded.len() <= 2048)
                            .then(|| html_escape::encode_double_quoted_attribute(&decoded).into_owned())
                    }) {
                        output.push_str(&format!(" href=\"{href}\" rel=\"noopener noreferrer\""));
                    }
                }
                if let Some(style) = safe_medical_style(raw_tag) {
                    output.push_str(" style=\"");
                    output.push_str(&style);
                    output.push('"');
                }
                output.push('>');
            }
        }
        remaining = next;
    }
    output.push_str(remaining);
    output
}

fn medical_attribute(tag: &str, name: &str) -> Option<String> {
    static ATTRIBUTES: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"\s+([a-zA-Z_:][a-zA-Z0-9_:.-]*)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>]+))"#).unwrap()
    });
    ATTRIBUTES.captures_iter(tag).find_map(|capture| {
        if !capture[1].eq_ignore_ascii_case(name) {
            return None;
        }
        (2..=4).find_map(|index| capture.get(index).map(|value| value.as_str().to_owned()))
    })
}

fn safe_medical_style(raw_tag: &str) -> Option<String> {
    let style = medical_attribute(raw_tag, "style").unwrap_or_default();
    let mut declarations = style
        .split(';')
        .filter_map(|declaration| {
            let (property, value) = declaration.split_once(':')?;
            let property = property.trim().to_ascii_lowercase();
            let value = value.trim().to_ascii_lowercase();
            let safe = match property.as_str() {
                "text-align" => matches!(value.as_str(), "left" | "center" | "right" | "justify"),
                "color" | "background-color" => safe_color(&value),
                _ => false,
            };
            safe.then(|| format!("{property}: {value}"))
        })
        .collect::<Vec<_>>();
    if !declarations.iter().any(|value| value.starts_with("text-align:")) {
        let alignment = medical_attribute(raw_tag, "align")
            .map(|value| value.to_ascii_lowercase())
            .filter(|value| matches!(value.as_str(), "left" | "center" | "right" | "justify"))
            .or_else(|| {
                let class = medical_attribute(raw_tag, "class")?;
                class.split_whitespace().find_map(|name| match name {
                    "ql-align-center" => Some("center".to_owned()),
                    "ql-align-right" => Some("right".to_owned()),
                    "ql-align-justify" => Some("justify".to_owned()),
                    _ => None,
                })
            });
        if let Some(alignment) = alignment {
            declarations.push(format!("text-align: {alignment}"));
        }
    }
    (!declarations.is_empty()).then(|| declarations.join("; "))
}

fn safe_color(value: &str) -> bool {
    if value.starts_with('#') {
        return matches!(value.len(), 4 | 7 | 9) && value[1..].bytes().all(|byte| byte.is_ascii_hexdigit());
    }
    let Some(channels) = value.strip_prefix("rgb(").and_then(|value| value.strip_suffix(')')) else {
        return false;
    };
    let channels = channels.split(',').map(str::trim).collect::<Vec<_>>();
    channels.len() == 3
        && channels.iter().all(|channel| {
            let number = channel.strip_suffix('%').unwrap_or(channel);
            number
                .parse::<u16>()
                .is_ok_and(|number| number <= if channel.ends_with('%') { 100 } else { 255 })
        })
}

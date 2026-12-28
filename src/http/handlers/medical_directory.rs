use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Json, OrAbort, Params, Query, Redirect};
use serde::Serialize;

use crate::models::UserRh;

#[derive(Serialize)]
struct PrivateRecordLog {
    action: String,
    actor: Option<String>,
    notes: Option<String>,
    date: String,
}

#[laravel::query]
pub struct MedicalDirectoryQuery {
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
}

pub async fn legacy_roster_url() -> laravel::Result<Redirect> {
    Ok(Redirect::to("/dashboard/medical-directory"))
}

#[derive(Serialize)]
struct MedicalDirectoryData {
    summary: RosterSummary,
    staff: Vec<RosterMember>,
}

#[derive(Default, Serialize)]
struct RosterSummary {
    total_all: usize,
    doctors: usize,
    specialists: usize,
    paramedics: usize,
    co_asst: usize,
    trainees: usize,
    medics_with_cases: usize,
    disciplinary_cases: i64,
}

#[derive(Serialize)]
struct RosterMember {
    has_photo: bool,
    id: i32,
    full_name: String,
    position: String,
    position_label: String,
    division: Option<String>,
    role: Option<String>,
    joined_at: Option<String>,
    status: String,
    status_detail: String,
    tenure: String,
    duty_hours: String,
    batch: Option<i32>,
    pharmacy_transactions: i64,
    pharmacy_sales: i64,
    pharmacy_bonus_60: i64,
    medical_transactions: i64,
    assistant_minor: i64,
    assistant_major: i64,
    dpjp_minor: i64,
    dpjp_major: i64,
    paramedic_class: bool,
    co_asst_class: bool,
    heli_certificate: bool,
    leave_total: i64,
    leave_approved: i64,
    leave_pending: i64,
    disciplinary_cases: i64,
    disciplinary_points: i64,
}

#[derive(Serialize)]
pub struct MedicalRecordHistory {
    id: i32,
    record_code: String,
    patient_name: String,
    doctor_name: String,
    operation_type: String,
    operation_name: Option<String>,
    created_at: Option<String>,
    role: String,
}

#[derive(Serialize)]
struct MedicalRecordDetails {
    id: i32,
    record_code: String,
    patient_name: String,
    patient_citizen_id: Option<String>,
    patient_occupation: Option<String>,
    patient_dob: Option<String>,
    patient_phone: Option<String>,
    patient_gender: Option<String>,
    patient_blood_type: Option<String>,
    patient_address: Option<String>,
    patient_status: Option<String>,
    operation_type: String,
    operation_name: Option<String>,
    doctor_name: Option<String>,
    assistant_names: Vec<String>,
    dump_assistant_history: Vec<String>,
    creator_name: Option<String>,
    medical_result_html: String,
    clinical_sections: Vec<super::medical_center_records::ClinicalSection>,
    supplementary_clinical_sections: Vec<super::medical_center_records::ClinicalSection>,
    documents: Vec<RecordDocument>,
    source: Option<RecordSource>,
    created_at: Option<String>,
}

#[derive(Serialize)]
struct RecordSource {
    id: i32,
    unit: String,
    sections: Vec<(String, String)>,
    matches_local_report: bool,
    matches_legacy_fields: bool,
    differences: Vec<ClinicalDifference>,
}

#[derive(Serialize)]
struct ClinicalDifference {
    label: String,
    local: String,
    source: String,
}

#[derive(Serialize)]
struct RecordDocument {
    label: String,
    kind: String,
    index: i32,
    available: bool,
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<MedicalDirectoryQuery>,
) -> laravel::Result<Page> {
    let (unit, can_choose_unit) = crate::http::unit_scope::selected(&user, filters.unit.as_deref()).await?;
    let staff = db::query!(
        r#"WITH pharmacy AS (
               SELECT medic_key,
                      COUNT(*)::bigint AS transactions,
                      COALESCE(SUM(price),0)::bigint AS sales,
                      FLOOR(COALESCE(SUM(price), 0) * 0.6)::bigint AS bonus_60
               FROM dashboard_pharmacy_sales
               WHERE medic_key LIKE 'local:%'
                 AND LOWER(COALESCE(unit_code, 'roxwood')) = LOWER({unit})
               GROUP BY medic_key
           ), duty AS (
               SELECT local_user_id AS user_id,
                      COALESCE(SUM(GREATEST(
                          CASE WHEN session_end IS NULL
                               THEN EXTRACT(EPOCH FROM ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - session_start))::bigint
                               ELSE COALESCE(duration_seconds::bigint,
                                             EXTRACT(EPOCH FROM (session_end - session_start))::bigint)
                          END, 0)), 0)::bigint AS total_seconds
               FROM dashboard_work_sessions
               WHERE local_user_id IS NOT NULL
               GROUP BY local_user_id
           ), doctors AS (
               SELECT user_id, COUNT(*)::bigint AS transactions,
                      COUNT(*) FILTER (WHERE operation_type = 'minor')::bigint AS dpjp_minor,
                      COUNT(*) FILTER (WHERE operation_type = 'major')::bigint AS dpjp_major
               FROM dashboard_roster_medical_assignments WHERE role = 'dpjp'
               GROUP BY user_id
           ), assistants AS (
               SELECT user_id,
                      COUNT(*) FILTER (WHERE operation_type = 'minor')::bigint AS minor,
                      COUNT(*) FILTER (WHERE operation_type = 'major')::bigint AS major
               FROM dashboard_roster_medical_assignments WHERE role = 'assistant'
               GROUP BY user_id
           ), leave_stats AS (
               SELECT user_id, COUNT(*)::bigint AS total,
                      COUNT(*) FILTER (WHERE status = 'approved')::bigint AS approved,
                      COUNT(*) FILTER (WHERE status = 'pending')::bigint AS pending
               FROM cuti_requests c
               WHERE NOT EXISTS (SELECT 1 FROM ems2_roster_archives a
                 WHERE a.kind='leave' AND a.local_id=c.id AND a.local_fingerprint=md5(to_jsonb(c)::text))
               GROUP BY user_id
           ), discipline AS (
               SELECT subject_user_id AS user_id, COUNT(*)::bigint AS total,
                      COALESCE(SUM(total_points), 0)::bigint AS points
               FROM disciplinary_cases c
               WHERE NOT EXISTS (SELECT 1 FROM ems2_roster_archives a
                 WHERE a.kind='discipline' AND a.local_id=c.id AND a.local_fingerprint=md5(to_jsonb(c)::text))
               GROUP BY subject_user_id
           ), candidates AS (
               SELECT staff.*,
                      lower(replace(trim(staff.role),'_',' ')) AS leadership_role,
                      row_number() OVER (
                          PARTITION BY lower(replace(trim(staff.role),'_',' '))
                          ORDER BY (staff.is_active=1) DESC NULLS LAST, staff.updated_at DESC NULLS LAST, staff.id DESC
                      ) AS role_order,
                      CASE
                        WHEN staff.is_active IS DISTINCT FROM 1 THEN
                          CASE WHEN staff.resigned_at IS NOT NULL OR NULLIF(BTRIM(staff.resign_reason), '') IS NOT NULL
                               THEN 'Resigned' ELSE 'Inactive' END
                        WHEN staff.cuti_status = 'active' AND staff.cuti_start_date IS NOT NULL
                          AND staff.cuti_end_date IS NOT NULL AND staff.cuti_start_date <= staff.cuti_end_date AND (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date < staff.cuti_start_date THEN 'Leave Scheduled'
                        WHEN staff.cuti_status = 'active' AND staff.cuti_start_date IS NOT NULL
                          AND staff.cuti_end_date IS NOT NULL AND staff.cuti_start_date <= staff.cuti_end_date AND (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date BETWEEN staff.cuti_start_date AND staff.cuti_end_date THEN 'On Leave'
                        ELSE 'Active'
                      END AS roster_status,
                      CASE
                        WHEN staff.is_active IS DISTINCT FROM 1 AND (staff.resigned_at IS NOT NULL OR NULLIF(BTRIM(staff.resign_reason), '') IS NOT NULL)
                          THEN CASE WHEN staff.resigned_at IS NOT NULL
                               THEN 'Resign ' || (TO_CHAR(staff.resigned_at, 'DD') || ' ' || (ARRAY['Jan','Feb','Mar','Apr','Mei','Jun','Jul','Agu','Sep','Okt','Nov','Des'])[EXTRACT(MONTH FROM staff.resigned_at)::int] || ' ' || TO_CHAR(staff.resigned_at, 'YY')) ELSE 'Tidak aktif' END
                        WHEN staff.is_active IS DISTINCT FROM 1 THEN 'Tidak aktif'
                        WHEN staff.cuti_status = 'active' AND staff.cuti_start_date IS NOT NULL
                          AND staff.cuti_end_date IS NOT NULL AND staff.cuti_start_date <= staff.cuti_end_date AND (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date < staff.cuti_start_date
                          THEN 'Mulai ' || (TO_CHAR(staff.cuti_start_date, 'DD') || ' ' || (ARRAY['Jan','Feb','Mar','Apr','Mei','Jun','Jul','Agu','Sep','Okt','Nov','Des'])[EXTRACT(MONTH FROM staff.cuti_start_date)::int] || ' ' || TO_CHAR(staff.cuti_start_date, 'YY'))
                        WHEN staff.cuti_status = 'active' AND staff.cuti_start_date IS NOT NULL
                          AND staff.cuti_end_date IS NOT NULL AND staff.cuti_start_date <= staff.cuti_end_date AND (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date BETWEEN staff.cuti_start_date AND staff.cuti_end_date
                          THEN (TO_CHAR(staff.cuti_start_date, 'DD') || ' ' || (ARRAY['Jan','Feb','Mar','Apr','Mei','Jun','Jul','Agu','Sep','Okt','Nov','Des'])[EXTRACT(MONTH FROM staff.cuti_start_date)::int] || ' ' || TO_CHAR(staff.cuti_start_date, 'YY')) || ' - ' || (TO_CHAR(staff.cuti_end_date, 'DD') || ' ' || (ARRAY['Jan','Feb','Mar','Apr','Mei','Jun','Jul','Agu','Sep','Okt','Nov','Des'])[EXTRACT(MONTH FROM staff.cuti_end_date)::int] || ' ' || TO_CHAR(staff.cuti_end_date, 'YY'))
                        ELSE 'Aktif bekerja'
                      END AS status_detail,
                      CASE
                        WHEN staff.tanggal_masuk IS NULL THEN '-'
                        WHEN COALESCE(staff.resigned_at::date, (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date) < staff.tanggal_masuk THEN '0 hr'
                        WHEN EXTRACT(YEAR FROM AGE(COALESCE(staff.resigned_at::date, (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date), staff.tanggal_masuk)) > 0
                          THEN EXTRACT(YEAR FROM AGE(COALESCE(staff.resigned_at::date, (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date), staff.tanggal_masuk))::int || ' th ' ||
                               EXTRACT(MONTH FROM AGE(COALESCE(staff.resigned_at::date, (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date), staff.tanggal_masuk))::int || ' bln'
                        WHEN EXTRACT(MONTH FROM AGE(COALESCE(staff.resigned_at::date, (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date), staff.tanggal_masuk)) > 0
                          THEN EXTRACT(MONTH FROM AGE(COALESCE(staff.resigned_at::date, (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date), staff.tanggal_masuk))::int || ' bln ' ||
                               EXTRACT(DAY FROM AGE(COALESCE(staff.resigned_at::date, (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date), staff.tanggal_masuk))::int || ' hr'
                        WHEN (COALESCE(staff.resigned_at::date, (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date) - staff.tanggal_masuk) >= 30
                          THEN ((COALESCE(staff.resigned_at::date, (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date) - staff.tanggal_masuk) / 30)::int || ' bln ' ||
                               ((COALESCE(staff.resigned_at::date, (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date) - staff.tanggal_masuk) % 30)::int || ' hr'
                        ELSE (COALESCE(staff.resigned_at::date, (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date) - staff.tanggal_masuk)::int || ' hr'
                      END AS tenure_label
               FROM user_rh AS staff
               WHERE staff.position IN ('trainee', 'paramedic', 'co_asst', 'general_practitioner', 'specialist')
                 AND (lower({unit}) <> 'roxwood' OR
                      lower(trim(staff.full_name)) !~ '^(dr[.]?[[:space:]]+)?programmer[[:space:]]+roxwood$')
                 AND NOT EXISTS (SELECT 1 FROM ems2_roster_historical_members h WHERE h.local_id=staff.id
                   AND h.profile_fingerprint=ems2_roster_profile_fingerprint(staff))
                 AND LOWER(COALESCE(staff.unit_code, 'roxwood')) = LOWER({unit})
           )
           , roster AS (
               SELECT * FROM candidates
               WHERE lower({unit}) <> 'roxwood' OR coalesce(leadership_role,'') NOT IN ('director','vice director')
                  OR (is_active=1 AND role_order=1)
           )
           SELECT roster.id, roster.profile_photo IS NOT NULL AS has_photo, roster.full_name, roster.position, roster.division, roster.role,
                  (TO_CHAR(roster.tanggal_masuk, 'DD') || ' ' || (ARRAY['Jan','Feb','Mar','Apr','Mei','Jun','Jul','Agu','Sep','Okt','Nov','Des'])[EXTRACT(MONTH FROM roster.tanggal_masuk)::int] || ' ' || TO_CHAR(roster.tanggal_masuk, 'YY')) AS joined_at,
                  roster.roster_status AS status, roster.status_detail, roster.tenure_label AS tenure,
                  CASE WHEN COALESCE(duty.total_seconds, 0) / 3600 > 0
                       THEN (duty.total_seconds / 3600)::text || ' jam ' || ((duty.total_seconds % 3600) / 60)::text || ' mnt'
                       ELSE ((COALESCE(duty.total_seconds, 0) % 3600) / 60)::text || ' mnt' END AS duty_hours,
                  roster.batch,
                  COALESCE(pharmacy.sales,0)::bigint AS pharmacy_sales,
                  COALESCE(pharmacy.transactions, 0)::bigint AS pharmacy_transactions,
                  COALESCE(pharmacy.bonus_60, 0)::bigint AS pharmacy_bonus_60,
                  COALESCE(doctors.transactions, 0)::bigint AS medical_transactions,
                  COALESCE(assistants.minor, 0)::bigint AS assistant_minor,
                  COALESCE(assistants.major, 0)::bigint AS assistant_major,
                  COALESCE(doctors.dpjp_minor, 0)::bigint AS dpjp_minor,
                  COALESCE(doctors.dpjp_major, 0)::bigint AS dpjp_major,
                  (NULLIF(BTRIM(roster.sertifikat_class_paramedic), '') IS NOT NULL) AS paramedic_class,
                  (NULLIF(BTRIM(roster.sertifikat_class_co_asst), '') IS NOT NULL) AS co_asst_class,
                  (NULLIF(BTRIM(roster.sertifikat_heli), '') IS NOT NULL) AS heli_certificate,
                  COALESCE(leave_stats.total, 0)::bigint AS leave_total,
                  COALESCE(leave_stats.approved, 0)::bigint AS leave_approved,
                  COALESCE(leave_stats.pending, 0)::bigint AS leave_pending,
                  COALESCE(discipline.total, 0)::bigint AS disciplinary_cases,
                  COALESCE(discipline.points, 0)::bigint AS disciplinary_points
           FROM roster
           LEFT JOIN pharmacy ON pharmacy.medic_key = 'local:' || roster.id::text
           LEFT JOIN duty ON duty.user_id = roster.id
           LEFT JOIN doctors ON doctors.user_id = roster.id
           LEFT JOIN assistants ON assistants.user_id = roster.id
           LEFT JOIN leave_stats ON leave_stats.user_id = roster.id
           LEFT JOIN discipline ON discipline.user_id = roster.id
           ORDER BY roster.full_name ASC"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| {
        let position: String = row.try_get("position")?;
        let position_label = match position.as_str() {
            "trainee" => "Tenaga Magang",
            "paramedic" => "Paramedis",
            "co_asst" => "Asisten Dokter",
            "general_practitioner" => "Dokter Umum",
            "specialist" => "Dokter Spesialis",
            _ => "-",
        }
        .to_owned();

        Ok(RosterMember {
            has_photo: row.try_get("has_photo")?,
            id: row.try_get("id")?,
            full_name: row.try_get("full_name")?,
            position,
            position_label,
            division: row.try_get("division")?,
            role: row.try_get("role")?,
            joined_at: row.try_get("joined_at")?,
            status: row.try_get("status")?,
            status_detail: row.try_get("status_detail")?,
            tenure: row.try_get("tenure")?,
            duty_hours: row.try_get("duty_hours")?,
            batch: row.try_get("batch")?,
            pharmacy_sales: row.try_get("pharmacy_sales")?,
            pharmacy_transactions: row.try_get("pharmacy_transactions")?,
            pharmacy_bonus_60: row.try_get("pharmacy_bonus_60")?,
            medical_transactions: row.try_get("medical_transactions")?,
            assistant_minor: row.try_get("assistant_minor")?,
            assistant_major: row.try_get("assistant_major")?,
            dpjp_minor: row.try_get("dpjp_minor")?,
            dpjp_major: row.try_get("dpjp_major")?,
            paramedic_class: row.try_get("paramedic_class")?,
            co_asst_class: row.try_get("co_asst_class")?,
            heli_certificate: row.try_get("heli_certificate")?,
            leave_total: row.try_get("leave_total")?,
            leave_approved: row.try_get("leave_approved")?,
            leave_pending: row.try_get("leave_pending")?,
            disciplinary_cases: row.try_get("disciplinary_cases")?,
            disciplinary_points: row.try_get("disciplinary_points")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;

    let mut summary = RosterSummary {
        total_all: staff.len(),
        ..RosterSummary::default()
    };
    for member in &staff {
        match member.position.as_str() {
            "general_practitioner" => summary.doctors += 1,
            "specialist" => summary.specialists += 1,
            "paramedic" => summary.paramedics += 1,
            "co_asst" => summary.co_asst += 1,
            "trainee" => summary.trainees += 1,
            _ => {}
        }
        if member.disciplinary_cases > 0 {
            summary.medics_with_cases += 1;
            summary.disciplinary_cases += member.disciplinary_cases;
        }
    }

    Ok(inertia::render(
        "MedicalDirectory",
        props! { data => MedicalDirectoryData { summary, staff }, unit => unit, can_choose_unit => can_choose_unit },
    ))
}

pub async fn profile(
    Authenticated(user): Authenticated<UserRh>,
    Params(medic_id): Params<i32>,
    Query(filters): Query<MedicalDirectoryQuery>,
) -> laravel::Result<Json<serde_json::Value>> {
    let (unit, _) = crate::http::unit_scope::selected(&user, filters.unit.as_deref()).await?;
    let access = crate::http::middleware::dashboard_access::Access::load(&user).await?;
    let own = user.id as i32 == medic_id;
    let personal = own || access.permits("user-management")
        || matches!(user.role.trim().to_ascii_lowercase().as_str(), "director" | "vice director");
    let payroll = access.permits("salaries") && (own || !user.role.trim().eq_ignore_ascii_case("staff"));
    let row = db::query!(r#"SELECT CASE WHEN {personal} THEN citizen_id END AS citizen,
        CASE WHEN {personal} THEN no_hp_ic END AS phone,
        CASE WHEN {personal} THEN to_char(tanggal_lahir_ic,'DD/MM/YYYY') END AS birth
        FROM user_rh staff WHERE staff.id={medic_id} AND lower(coalesce(unit_code,'roxwood'))={unit}
        AND staff.position IN ('trainee','paramedic','co_asst','general_practitioner','specialist')
        AND NOT EXISTS (SELECT 1 FROM ems2_roster_historical_members h WHERE h.local_id=staff.id
            AND h.profile_fingerprint=ems2_roster_profile_fingerprint(staff))"#)
        .select_one().await?.or_abort(404)?;
    // Match the payroll page's archive reconciliation and exclude disputed periods.
    let paid = if payroll {
        db::query!(r#"WITH effective AS MATERIALIZED (SELECT * FROM effective_salary
            WHERE lower(coalesce(unit_code,'roxwood'))={unit}
            AND (medic_user_id={medic_id} OR medic_user_id IS NULL)), salary_data AS (
       SELECT false AS source,l.id,l.medic_user_id,l.medic_name,l.medic_jabatan,l.period_start,l.period_end,l.total_transaksi,l.total_item,
         l.total_rupiah,l.bonus_40,CASE WHEN EXISTS (SELECT 1 FROM effective d WHERE d.id<>l.id
           AND d.period_start=l.period_start AND d.period_end=l.period_end
           AND LOWER(COALESCE(d.unit_code,'roxwood'))=LOWER(COALESCE(l.unit_code,'roxwood'))
           AND (d.medic_user_id=l.medic_user_id OR (d.medic_user_id IS NULL AND l.medic_user_id IS NULL
             AND d.medic_name=l.medic_name))) THEN 'review'
           WHEN EXISTS (SELECT 1 FROM ems2_current_salary_snapshots s
           WHERE s.medic_name=l.medic_name AND s.period_start=l.period_start AND s.period_end=l.period_end
           AND LOWER(s.unit_code)=LOWER(COALESCE(l.unit_code,'roxwood'))
           AND ((s.medic_user_id IS NULL)<>(l.medic_user_id IS NULL)
             OR (s.medic_user_id IS NULL AND l.medic_user_id IS NULL
               AND (s.total_transaksi,s.total_item,s.total_rupiah,s.bonus_40)
                 IS DISTINCT FROM (l.total_transaksi,l.total_item,l.total_rupiah,l.bonus_40)))) THEN 'review'
           WHEN r.status='paid' AND r.bonus_40<>l.bonus_40 THEN 'review'
           WHEN l.status='paid' AND r.status='pending' AND NOT EXISTS
             (SELECT 1 FROM salary_payment_audits a WHERE a.salary_id=l.id AND a.amount=l.bonus_40) THEN 'review'
           WHEN r.status='paid' THEN 'paid' ELSE l.status END AS status,
         CASE WHEN l.status<>'paid' AND r.status='paid' THEN r.paid_by ELSE l.paid_by END AS paid_by,
         CASE WHEN l.status<>'paid' AND r.status='paid' THEN r.paid_at ELSE l.paid_at END AS paid_at,l.unit_code
       FROM effective l LEFT JOIN LATERAL (
         SELECT status,paid_by,paid_at,bonus_40 FROM ems2_current_salary_snapshots s
         WHERE (s.medic_user_id=l.medic_user_id OR
           (s.medic_user_id IS NULL AND l.medic_user_id IS NULL AND s.medic_name=l.medic_name
             AND (s.total_transaksi,s.total_item,s.total_rupiah,s.bonus_40)
                 IS NOT DISTINCT FROM (l.total_transaksi,l.total_item,l.total_rupiah,l.bonus_40))) AND s.period_start=l.period_start AND s.period_end=l.period_end
           AND LOWER(s.unit_code)=LOWER(COALESCE(l.unit_code,'roxwood'))
         ORDER BY (s.status='paid') DESC,s.source_id LIMIT 1
       ) r ON true
       UNION ALL SELECT true,s.source_id,s.medic_user_id,s.medic_name,s.medic_jabatan,s.period_start,s.period_end,s.total_transaksi,
         s.total_item,s.total_rupiah,s.bonus_40,
         s.status,s.paid_by,s.paid_at,s.unit_code
       FROM ems2_current_salary_snapshots s
       WHERE NOT EXISTS (
         SELECT 1 FROM effective l WHERE l.period_start=s.period_start AND l.period_end=s.period_end
           AND LOWER(COALESCE(l.unit_code,'roxwood'))=LOWER(s.unit_code)
           AND (l.medic_user_id=s.medic_user_id OR
                ((l.medic_user_id IS NULL OR s.medic_user_id IS NULL) AND l.medic_name=s.medic_name))
       )
       )
        SELECT sum(bonus_40)::bigint AS paid FROM salary_data
        WHERE medic_user_id={medic_id} AND lower(coalesce(unit_code,'roxwood'))={unit} AND status='paid'"#)
            .select_one().await?.or_abort(500)?.try_get::<Option<i64>>("paid")?
    } else { None };
    Ok(Json(serde_json::json!({
        "personal":personal, "payroll":payroll, "paid":paid,
        "citizen":row.try_get::<Option<String>>("citizen")?,
        "phone":row.try_get::<Option<String>>("phone")?,
        "birth":row.try_get::<Option<String>>("birth")?
    })))
}

pub async fn photo(
    Authenticated(user): Authenticated<UserRh>,
    Params(medic_id): Params<i32>,
    Query(filters): Query<MedicalDirectoryQuery>,
) -> laravel::Result<laravel::storage::FileResponse> {
    let (unit, _) = crate::http::unit_scope::selected(&user, filters.unit.as_deref()).await?;
    let path = db::query!(r#"SELECT profile_photo FROM user_rh staff
        WHERE staff.id={medic_id} AND lower(coalesce(unit_code,'roxwood'))={unit}
        AND staff.position IN ('trainee','paramedic','co_asst','general_practitioner','specialist')
        AND NOT EXISTS (SELECT 1 FROM ems2_roster_historical_members h WHERE h.local_id=staff.id
            AND h.profile_fingerprint=ems2_roster_profile_fingerprint(staff))"#)
        .select_one().await?.or_abort(404)?.try_get::<Option<String>>("profile_photo")?
        .filter(|p| p.starts_with(&format!("profile-photos/{medic_id}/"))
            && !p.contains("..") && !p.contains('\\') && p.ends_with(".jpg"))
        .or_abort(404)?;
    laravel::storage::response(&path)
}

pub async fn history(
    Authenticated(user): Authenticated<UserRh>,
    Params(medic_id): Params<i32>,
) -> laravel::Result<Json<Vec<MedicalRecordHistory>>> {
    let (own_unit, can_choose_unit) = crate::http::unit_scope::selected(&user, None).await?;
    db::query!(
        r#"SELECT id FROM user_rh WHERE id = {medic_id}
           AND ({can_choose_unit} OR LOWER(COALESCE(unit_code, 'roxwood')) = LOWER({own_unit}))"#
    )
    .select_one()
    .await?
    .or_abort(404)?;
    let records = db::query!(
        r#"WITH roles AS (
               SELECT record_id, bool_or(role = 'dpjp') AS is_dpjp,
                      bool_or(role = 'assistant') AS is_assistant, max(doctor_id) AS doctor_id,
                      max(operation_type) AS operation_type
               FROM dashboard_roster_medical_assignments WHERE user_id = {medic_id}
               GROUP BY record_id
           )
           SELECT records.id,
                  COALESCE(NULLIF(BTRIM(records.record_code), ''), 'MR-' || LPAD(records.id::text, 6, '0')) AS record_code,
                  records.patient_name,
                  COALESCE(NULLIF(BTRIM(doctor.full_name), ''), '-') AS doctor_name,
                  CASE WHEN roles.operation_type = 'major' THEN 'Mayor' ELSE 'Minor' END AS operation_type,
                  records.jenis_operasi AS operation_name,
                  TO_CHAR(records.created_at, 'DD Mon YYYY HH24:MI') AS created_at,
                  CASE WHEN roles.is_dpjp AND roles.is_assistant THEN 'DPJP, Asisten'
                       WHEN roles.is_dpjp THEN 'DPJP' ELSE 'Asisten' END AS role
           FROM roles JOIN medical_records records ON records.id = roles.record_id
           LEFT JOIN user_rh doctor ON doctor.id = roles.doctor_id
           ORDER BY records.created_at DESC NULLS LAST, records.id DESC"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| {
        Ok(MedicalRecordHistory {
            id: row.try_get("id")?,
            record_code: row.try_get("record_code")?,
            patient_name: row.try_get("patient_name")?,
            doctor_name: row.try_get("doctor_name")?,
            operation_type: row.try_get("operation_type")?,
            operation_name: row.try_get("operation_name")?,
            created_at: row.try_get("created_at")?,
            role: row.try_get("role")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;

    Ok(Json(records))
}

fn structured_report_html(sections: &[(String, String)]) -> String {
    fn escape(value: &str) -> String {
        value
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&#x27;")
    }
    sections
        .iter()
        .filter(|(_, value)| !value.trim().is_empty())
        .map(|(label, value)| {
            format!(
                "<h2>{}</h2><p>{}</p>",
                escape(label),
                escape(value).replace('\n', "<br>")
            )
        })
        .collect()
}

fn legacy_fields_match(report: &str, sections: &[(String, String)], blood_type: Option<&str>) -> bool {
    use std::collections::HashMap;

    if !report.contains("REKAM MEDIS MEDICAL CENTER") || !sections.iter().any(|(_, v)| !v.trim().is_empty()) {
        return false;
    }
    let normalize = |value: &str| value.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut fields: HashMap<String, Vec<String>> = HashMap::new();
    for part in report.split("<strong>").skip(1) {
        let Some((label, rest)) = part.split_once("</strong>") else {
            continue;
        };
        let label = html_escape::decode_html_entities(label)
            .trim()
            .trim_end_matches(':')
            .trim()
            .to_owned();
        let label = match label.as_str() {
            "Suhu" => "Suhu Body".to_owned(),
            "Aldrete Score" => "SCORE PEMULIHAN PASCA ANESTESI (ALDRETE SCORE)".to_owned(),
            _ => label,
        };
        let value = rest.split("</p>").next().unwrap_or_default();
        let mut plain = String::new();
        let mut in_tag = false;
        let value = value.replace("<br>", " ").replace("<br/>", " ").replace("<br />", " ");
        for ch in value.chars() {
            match ch {
                '<' => in_tag = true,
                '>' => in_tag = false,
                _ if !in_tag => plain.push(ch),
                _ => {}
            }
        }
        let value = html_escape::decode_html_entities(&plain);
        fields.entry(label).or_default().push(normalize(&value));
    }
    sections
        .iter()
        .filter(|(_, value)| !value.trim().is_empty())
        .all(|(label, value)| {
            let expected = normalize(value);
            if label == "Golongan Darah" {
                return blood_type.is_some_and(|blood| normalize(blood) == expected);
            }
            fields
                .get(label)
                .is_some_and(|values| values.iter().any(|v| v == &expected))
        })
}

fn clinical_differences(sections: &[(String, String)], fields: &serde_json::Value) -> Vec<ClinicalDifference> {
    if fields.as_object().is_none_or(|fields| fields.is_empty()) {
        return Vec::new();
    }
    const COLUMNS: &[(&str, &str)] = &[
        ("Anamnesis / Keluhan Utama", "remote_anamnesis"),
        ("Diagnosis Utama", "remote_diagnosis"),
        ("Riwayat Penyakit Dahulu", "remote_past_medical_history"),
        ("Riwayat Penyakit Keluarga", "remote_family_history"),
        ("Riwayat Alergi", "remote_allergy_history"),
        ("Riwayat Pengobatan", "remote_medication_history"),
        ("Keadaan Umum", "remote_general_condition"),
        ("Kesadaran / GCS", "remote_gcs"),
        ("Tekanan Darah", "remote_blood_pressure"),
        ("Nadi", "remote_pulse"),
        ("Respirasi (RR)", "remote_respiratory_rate"),
        ("Suhu Body", "remote_temperature"),
        ("Saturasi O2", "remote_oxygen_saturation"),
        ("Golongan Darah", "patient_blood_type"),
        ("Nama Tindakan", "remote_operation_name"),
        ("Waktu Mulai", "remote_operation_start_at"),
        ("Waktu Selesai", "remote_operation_end_at"),
        ("Langkah-Langkah Tindakan", "remote_operation_steps"),
        ("Hasil Operasi", "remote_operation_result"),
        ("Jenis Anestesi", "remote_anesthesia_type"),
        ("Petugas Anestesi", "remote_anesthesia_officer"),
        ("Obat Pra-Operasi", "remote_preop_medications"),
        (
            "Obat Pasca-Operasi (Antidote/Anti Mual/Analgesik)",
            "remote_postop_medications",
        ),
        ("SCORE PEMULIHAN PASCA ANESTESI (ALDRETE SCORE)", "remote_aldrete"),
        ("Hasil Laboratorium", "remote_laboratory_result"),
        ("Hasil Radiologi / X-Ray", "remote_radiology_result"),
        ("Saran dan Anjuran Dokter", "remote_postop_advice"),
    ];
    let normalize = |value: &str| {
        let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
        if value == "-" { String::new() } else { value }
    };
    sections
        .iter()
        .filter_map(|(label, source)| {
            let (_, column) = COLUMNS.iter().find(|(name, _)| *name == label)?;
            let local = fields.get(column).and_then(|value| value.as_str()).unwrap_or_default();
            if normalize(local) == normalize(source) {
                return None;
            }
            Some(ClinicalDifference {
                label: label.clone(),
                local: local.to_owned(),
                source: source.clone(),
            })
        })
        .collect()
}

fn local_clinical_sections(
    report: &str,
    fields: &serde_json::Value,
) -> (
    Vec<super::medical_center_records::ClinicalSection>,
    Vec<super::medical_center_records::ClinicalSection>,
) {
    let Some(mut mapped) = fields.as_object().cloned().filter(|fields| !fields.is_empty()) else {
        return (Vec::new(), Vec::new());
    };
    let details = fields["remote_medical_details_json"]
        .as_str()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok())
        .unwrap_or_default();
    mapped.insert(
        "remote_supporting_medications".into(),
        serde_json::Value::String(crate::actions::medical_center::list_text(&details["obat_obatan"])),
    );
    let report_differs =
        !report.trim().is_empty() && crate::actions::medical_center::clinical_report(&mapped) != report;
    let mut fields = fields.clone();
    fields["remote_supporting_medications"] = mapped["remote_supporting_medications"].clone();
    let sections = super::medical_center_records::clinical_sections(&fields);
    if report_differs {
        (Vec::new(), sections)
    } else {
        (sections, Vec::new())
    }
}

pub async fn record(
    Authenticated(user): Authenticated<UserRh>,
    Params(record_id): Params<i32>,
) -> laravel::Result<Page> {
    crate::http::handlers::medical_records::ensure_record_access(&user, record_id).await?;
    let can_modify = crate::http::handlers::medical_records::can_modify_standard_record(&user, record_id).await?;
    render_record(record_id, false, false, can_modify).await
}

pub async fn private_record(
    Authenticated(user): Authenticated<UserRh>,
    Params(record_id): Params<i32>,
) -> laravel::Result<Page> {
    crate::http::handlers::medical_records::ensure_private_record_access(&user, record_id).await?;
    db::query!("INSERT INTO forensic_resource_audits (actor_id,resource_type,resource_id,action) VALUES ({user.id}::bigint,'medical',{record_id},'view')")
        .statement().await?;
    db::query!("INSERT INTO forensic_private_record_logs (medical_record_id,resource_type,action,actor_user_id,actor_name_snapshot) VALUES ({record_id},'rekam_medis_private','viewed',{user.id}::bigint,{user.full_name})")
        .statement().await?;
    let history_visible = crate::http::handlers::forensic_access::can_view_history(&user).await?;
    let can_modify = crate::http::handlers::forensic_access::permissions(&user)
        .await?
        .can_edit;
    render_record(record_id, true, history_visible, can_modify).await
}

async fn render_record(
    record_id: i32,
    private: bool,
    history_visible: bool,
    can_modify: bool,
) -> laravel::Result<Page> {
    let private_conflicts: Vec<String> = if private {
        let row = db::query!("SELECT array_to_json(conflict_fields)::text AS fields FROM ems2_private_record_links WHERE local_record_id={record_id}")
            .select_one()
            .await?;
        let fields: Option<String> = row.map(|r| r.try_get("fields")).transpose()?;
        fields
            .map(|json| serde_json::from_str(&json).map_err(|e| laravel::Error::msg(e.to_string())))
            .transpose()?
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let history = if private && history_visible {
        db::query!("SELECT action,actor_name_snapshot,notes,to_char(created_at,'DD Mon YYYY HH24:MI') AS date FROM forensic_private_record_logs WHERE medical_record_id={record_id} AND resource_type='rekam_medis_private' ORDER BY created_at DESC,id DESC")
            .select().await?
            .into_iter()
            .map(|row| -> laravel::Result<PrivateRecordLog> {
                Ok(PrivateRecordLog {
                    action: row.try_get("action")?,
                    actor: row.try_get("actor_name_snapshot")?,
                    notes: row.try_get("notes")?,
                    date: row.try_get("date")?,
                })
            })
            .collect::<laravel::Result<Vec<_>>>()?
    } else {
        Vec::new()
    };
    let scope = if private { "forensic_private" } else { "standard" };
    let assistants = db::query!(
        r#"SELECT name AS full_name FROM (
           SELECT coalesce(team_name.full_name,staff.full_name) AS name, assistants.sort_order, assistants.assistant_user_id::bigint AS id
           FROM effective_medical_record_assistants assistants
           JOIN user_rh staff ON staff.id=assistants.assistant_user_id
           LEFT JOIN ems2_standard_record_team_names team_name ON team_name.medical_record_id=assistants.medical_record_id
             AND team_name.team_role='Asisten Operasi' AND team_name.citizen_id=lower(btrim(staff.citizen_id))
           WHERE assistants.medical_record_id={record_id}
           UNION ALL SELECT full_name || ' (riwayat sumber)', sort_order, id
           FROM medical_record_unlinked_assistants WHERE medical_record_id={record_id} AND resolved_user_id IS NULL
           ) a ORDER BY sort_order, id"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| row.try_get("full_name"))
    .collect::<laravel::Result<Vec<String>>>()?;

    let dump_assistant_history = if private && !history_visible {
        Vec::new()
    } else {
        let names = db::query!(r#"SELECT a.full_name FROM ems2_dump_assistant_archive a JOIN medical_records r ON r.id=a.medical_record_id
            WHERE a.medical_record_id={record_id} AND a.record_scope=r.visibility_scope AND a.record_identity_hash =
              encode(sha256(convert_to(jsonb_build_array(r.record_code,r.patient_name,r.patient_citizen_id)::text,'UTF8')),'hex')
            ORDER BY a.sort_order,a.source_link_id"#)
            .select().await?.into_iter().map(|row| row.try_get::<String>("full_name"))
            .collect::<laravel::Result<Vec<_>>>()?;
        if names == assistants { Vec::new() } else { names }
    };

    let row = db::query!(
        r#"SELECT records.id,
                  COALESCE(NULLIF(BTRIM(records.record_code), ''), 'MR-' || LPAD(records.id::text, 6, '0')) AS record_code,
                  records.patient_name, records.patient_citizen_id, records.patient_occupation,
                  TO_CHAR(records.patient_dob, 'DD Mon YYYY') AS patient_dob,
                  records.patient_phone, records.patient_gender, records.patient_blood_type,
                  records.patient_address, records.patient_status,
                  CASE WHEN records.operasi_type = 'major' THEN 'Mayor' ELSE 'Minor' END AS operation_type,
                  records.jenis_operasi AS operation_name,
                  coalesce(source_physician.physician_name,doctor.full_name) AS doctor_name,
                  coalesce(creator_name.full_name,creator.full_name) AS creator_name,
                  records.medical_result_html,
                  CASE WHEN records.source_provider IN ('medical_center','ems2') THEN
                    (to_jsonb(records) - 'remote_payload' - 'medical_result_html')::text
                  ELSE jsonb_build_object()::text END AS clinical_fields,
                  records.ktp_file_path, records.mri_file_path, records.visum_letter_file_path,
                  TO_CHAR(records.created_at, 'DD Mon YYYY HH24:MI') AS created_at
           FROM medical_records records
           LEFT JOIN user_rh doctor ON doctor.id = records.doctor_id
           LEFT JOIN ems2_standard_record_physician_names source_physician ON source_physician.medical_record_id=records.id
           LEFT JOIN user_rh creator ON creator.id = records.created_by
           LEFT JOIN ems2_standard_record_team_names creator_name ON creator_name.medical_record_id=records.id
             AND creator_name.team_role='Diinput Oleh' AND creator_name.citizen_id=lower(btrim(creator.citizen_id))
           WHERE records.id = {record_id}
             AND COALESCE(records.visibility_scope, 'standard') = {scope}"#
    )
    .select_one()
    .await?
    .or_abort(404)?;

    let mut documents = Vec::new();
    if let Some(path) = row
        .try_get::<Option<String>>("ktp_file_path")?
        .filter(|p| !p.trim().is_empty())
    {
        documents.push(RecordDocument {
            label: "KTP".into(),
            kind: "ktp".into(),
            index: 0,
            available: record_document_available(&path).await?,
        });
    }
    if let Some(path) = row
        .try_get::<Option<String>>("mri_file_path")?
        .filter(|p| !p.trim().is_empty())
    {
        documents.push(RecordDocument {
            label: "Foto pendukung 1".into(),
            kind: "image".into(),
            index: 0,
            available: record_document_available(&path).await?,
        });
    }
    if private {
        if let Some(path) = row
            .try_get::<Option<String>>("visum_letter_file_path")?
            .filter(|p| !p.trim().is_empty())
        {
            documents.push(RecordDocument {
                label: "Surat Permintaan Visum".into(),
                kind: "visum".into(),
                index: 0,
                available: record_document_available(&path).await?,
            });
        }
    }
    let images = db::query!(
        "SELECT file_path FROM medical_record_supporting_images WHERE medical_record_id={record_id} ORDER BY sort_order,id"
    )
    .select()
    .await?;
    for (index, image) in images.iter().enumerate() {
        let index = index as i32 + 1;
        documents.push(RecordDocument {
            label: format!("Foto pendukung {}", index + 1),
            kind: "image".into(),
            index,
            available: record_document_available(&image.try_get::<String>("file_path")?).await?,
        });
    }

    let local_report: String = row.try_get("medical_result_html")?;
    let blood_type: Option<String> = row.try_get("patient_blood_type")?;
    let clinical_fields: String = row.try_get("clinical_fields")?;
    let clinical_fields: serde_json::Value = serde_json::from_str(&clinical_fields)?;
    let (clinical_sections, supplementary_clinical_sections) = local_clinical_sections(&local_report, &clinical_fields);
    let source = db::query!(
        r#"SELECT s.source_id,s.unit_code,
          coalesce(s.data->>'report_html','')='' AS structured,
          coalesce(s.data->'info','[]'::jsonb)::text AS info,
          coalesce(s.data->'blocks','[]'::jsonb)::text AS blocks
        FROM medical_records r
        LEFT JOIN user_rh d ON d.id=r.doctor_id LEFT JOIN user_rh c ON c.id=r.created_by
        JOIN medical_record_source_snapshots s ON s.record_code=r.record_code
          AND s.data->'cells'->>2=r.patient_name AND coalesce(nullif(nullif(nullif(btrim(s.data->'cells'->>4), '-'), '—'), ''), '')=coalesce(nullif(nullif(nullif(btrim(r.patient_citizen_id), '-'), '—'), ''), '')
          AND lower(s.unit_code)=lower(coalesce(d.unit_code,c.unit_code,'roxwood'))
        WHERE r.id={record_id} AND NOT {private} AND NOT s.identity_conflict ORDER BY s.captured_at DESC LIMIT 1"#
    )
    .select_one()
    .await?;
    let source = source
        .map(|row| -> laravel::Result<RecordSource> {
            let mut sections = Vec::new();
            if row.try_get::<bool>("structured")? {
                let info: String = row.try_get("info")?;
                let blocks: String = row.try_get("blocks")?;
                let info: Vec<(String, String)> = serde_json::from_str(&info)?;
                let blocks: Vec<(String, String)> = serde_json::from_str(&blocks)?;
                sections.extend(info.into_iter().skip(7));
                sections.extend(blocks);
            }
            let matches_local_report = !sections.is_empty() && structured_report_html(&sections) == local_report;
            let matches_legacy_fields =
                !matches_local_report && legacy_fields_match(&local_report, &sections, blood_type.as_deref());
            let differences = clinical_differences(&sections, &clinical_fields);
            Ok(RecordSource {
                id: row.try_get("source_id")?,
                unit: row.try_get("unit_code")?,
                sections,
                matches_local_report,
                matches_legacy_fields,
                differences,
            })
        })
        .transpose()?;

    let record = MedicalRecordDetails {
        id: row.try_get("id")?,
        record_code: row.try_get("record_code")?,
        patient_name: row.try_get("patient_name")?,
        patient_citizen_id: row.try_get("patient_citizen_id")?,
        patient_occupation: row.try_get("patient_occupation")?,
        patient_dob: row.try_get("patient_dob")?,
        patient_phone: row.try_get("patient_phone")?,
        patient_gender: row.try_get("patient_gender")?,
        patient_blood_type: row.try_get("patient_blood_type")?,
        patient_address: row.try_get("patient_address")?,
        patient_status: row.try_get("patient_status")?,
        operation_type: row.try_get("operation_type")?,
        operation_name: row.try_get("operation_name")?,
        doctor_name: row.try_get("doctor_name")?,
        assistant_names: assistants,
        dump_assistant_history,
        creator_name: row.try_get("creator_name")?,
        medical_result_html: crate::http::handlers::medical_records::sanitize_medical_result(
            &row.try_get::<String>("medical_result_html")?,
        ),
        clinical_sections,
        supplementary_clinical_sections,
        documents,
        source,
        created_at: row.try_get("created_at")?,
    };

    Ok(inertia::render(
        "MedicalRecord",
        props! { record => record, private => private, history => history, can_modify => can_modify, private_conflicts => private_conflicts },
    ))
}

pub async fn document(
    Authenticated(user): Authenticated<UserRh>,
    Params((record_id, kind, index)): Params<(i32, String, i32)>,
) -> laravel::Result<laravel::storage::FileResponse> {
    crate::http::handlers::medical_records::ensure_record_access(&user, record_id).await?;
    record_document(record_id, &kind, index, false).await
}

pub async fn private_document(
    Authenticated(user): Authenticated<UserRh>,
    Params((record_id, kind, index)): Params<(i32, String, i32)>,
) -> laravel::Result<laravel::storage::FileResponse> {
    crate::http::handlers::medical_records::ensure_private_record_access(&user, record_id).await?;
    record_document(record_id, &kind, index, true).await
}

async fn record_document_available(path: &str) -> laravel::Result<bool> {
    if !(path.starts_with("medical_records/") || path.starts_with("storage/medical_records/")) || path.contains("..") {
        return Ok(false);
    }
    laravel::storage::exists(path).await
}

async fn record_document(
    record_id: i32,
    kind: &str,
    index: i32,
    private: bool,
) -> laravel::Result<laravel::storage::FileResponse> {
    if index < 0 {
        laravel::abort!(404);
    }
    let row = match (kind, index) {
        ("ktp", 0) => db::query!("SELECT ktp_file_path AS path FROM medical_records WHERE id={record_id}").select_one().await?,
        ("image", 0) => db::query!("SELECT mri_file_path AS path FROM medical_records WHERE id={record_id}").select_one().await?,
        ("visum", 0) if private => db::query!("SELECT visum_letter_file_path AS path FROM medical_records WHERE id={record_id}").select_one().await?,
        ("image", _) => {
            let offset = index - 1;
            db::query!("SELECT file_path AS path FROM medical_record_supporting_images WHERE medical_record_id={record_id} ORDER BY sort_order,id LIMIT 1 OFFSET {offset}")
                .select_one().await?
        }
        _ => None,
    }.or_abort(404)?;
    let path: Option<String> = row.try_get("path")?;
    let path = path
        .as_deref()
        .filter(|p| {
            (p.starts_with("medical_records/") || p.starts_with("storage/medical_records/")) && !p.contains("..")
        })
        .or_abort(404)?;
    if !record_document_available(path).await? {
        laravel::abort!(404);
    }
    laravel::storage::response(path)
}

#[cfg(test)]
mod clinical_section_tests {
    use super::local_clinical_sections;
    use serde_json::json;

    #[test]
    fn locally_edited_report_keeps_structured_clinical_fields_available() {
        let fields = json!({"remote_anamnesis": "Keluhan tersimpan"});
        let (primary, supplementary) = local_clinical_sections("<p>Laporan lokal</p>", &fields);
        assert!(primary.is_empty());
        let sections = serde_json::to_value(supplementary).unwrap();
        assert!(sections.to_string().contains("Keluhan tersimpan"));
    }

    #[test]
    fn empty_source_fields_do_not_add_a_supplement() {
        let (primary, supplementary) = local_clinical_sections("<p>Laporan lokal</p>", &json!({}));
        assert!(primary.is_empty());
        assert!(supplementary.is_empty());
    }
}

use laravel::auth::Authenticated;
use laravel::db;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use serde::Serialize;

use crate::models::UserRh;

use super::staff_search::{position_label, role_label};

#[derive(Serialize)]
pub struct Activity {
    #[serde(skip)]
    pub medic_id: Option<i32>,
    pub id: String,
    #[serde(rename = "type")]
    pub activity_type: String,
    pub medic_name: String,
    pub description: String,
    pub timestamp: i64,
    pub time_ago: String,
}

#[derive(Serialize)]
pub struct DisplayActivity {
    pub photo_url: Option<String>,
    pub id: String,
    pub activity_type: String,
    pub medic_name: String,
    pub description: String,
    pub created_at: String,
}

pub async fn legacy(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Json<Vec<Activity>>> {
    let key = format!("activity-feed:{}", user.id);
    let limit = Limit::per_minute(30);
    rate_limit::check(&key, limit).await??;
    rate_limit::hit(&key, limit).await?;
    let unit = user.unit_code.as_deref().unwrap_or("roxwood");
    Ok(Json(load(unit).await?))
}

pub async fn load(unit: &str) -> laravel::Result<Vec<Activity>> {
    let rows = db::query!(r#"
        WITH events AS (
            SELECT medic_user_id::int AS medic_id, 'farmasi' AS source,
                   coalesce(ems2_source_id::text, 'local-' || id::text) AS raw_id, activity_type AS kind,
                   medic_name AS name, description, created_at AS happened_at,
                   NULL::text AS detail_a, NULL::text AS detail_b, NULL::text AS detail_c, 30 AS cap
            FROM (
                SELECT * FROM farmasi_activity_history WHERE lower(coalesce(unit_code,'roxwood'))=lower({unit})
                ORDER BY created_at DESC NULLS LAST, id::text DESC LIMIT 30
            ) farmasi
            UNION ALL
            SELECT u.id, 'cuti_request', r.id::text, 'leave_request', u.full_name,
                   concat('Mengajukan cuti ',coalesce(r.request_code,concat('#',r.id)),
                          ' (',to_char(r.start_date,'DD Mon'),' - ',to_char(r.end_date,'DD Mon'),')'),
                   r.created_at AT TIME ZONE 'Asia/Jakarta',NULL,NULL,NULL,15
            FROM cuti_requests r JOIN user_rh u ON u.id=r.user_id
            WHERE r.status='pending' AND lower(coalesce(u.unit_code,'roxwood'))=lower({unit})
            UNION ALL
            SELECT u.id, 'cuti_review',r.id::text,CASE WHEN r.status='approved' THEN 'leave_approved' ELSE 'leave_rejected' END,
                   u.full_name,concat('Pengajuan cuti ',CASE WHEN r.status='approved' THEN 'disetujui ' ELSE 'ditolak ' END,
                   coalesce(r.request_code,concat('#',r.id)),' (',to_char(r.start_date,'DD Mon'),' - ',to_char(r.end_date,'DD Mon'),')'),
                   coalesce(r.approved_at,r.updated_at,r.created_at) AT TIME ZONE 'Asia/Jakarta',NULL,NULL,NULL,15
            FROM cuti_requests r JOIN user_rh u ON u.id=r.user_id
            WHERE r.status IN ('approved','rejected') AND lower(coalesce(u.unit_code,'roxwood'))=lower({unit})
            UNION ALL
            SELECT id, 'user_on_leave',id::text,'on_leave',full_name,
                   concat('Sedang cuti',CASE WHEN cuti_start_date IS NOT NULL AND cuti_end_date IS NOT NULL
                   THEN concat(' ',to_char(cuti_start_date,'DD Mon'),' - ',to_char(cuti_end_date,'DD Mon')) ELSE '' END),
                   cuti_approved_at AT TIME ZONE 'Asia/Jakarta',NULL,NULL,NULL,15
            FROM user_rh WHERE cuti_status='active' AND cuti_approved_at IS NOT NULL
              AND lower(coalesce(unit_code,'roxwood'))=lower({unit})
            UNION ALL
            SELECT u.id, 'resign_request',r.id::text,'resign_request',u.full_name,
                   concat('Mengajukan resign ',coalesce(r.request_code,concat('#',r.id))),
                   r.created_at AT TIME ZONE 'Asia/Jakarta',NULL,NULL,NULL,15
            FROM resign_requests r JOIN user_rh u ON u.id=r.user_id
            WHERE r.status='pending' AND lower(coalesce(u.unit_code,'roxwood'))=lower({unit})
            UNION ALL
            SELECT u.id, 'resign_approved',r.id::text,'resign',u.full_name,
                   concat('Resign disetujui ',coalesce(r.request_code,concat('#',r.id))),
                   r.approved_at AT TIME ZONE 'Asia/Jakarta',NULL,NULL,NULL,15
            FROM resign_requests r JOIN user_rh u ON u.id=r.user_id
            WHERE r.status='approved' AND r.approved_at IS NOT NULL AND lower(coalesce(u.unit_code,'roxwood'))=lower({unit})
            UNION ALL
            SELECT u.id, 'promotion_request',r.id::text,'promotion_request',u.full_name,'',
                   r.submitted_at AT TIME ZONE 'Asia/Jakarta',r.from_position::text,r.to_position::text,NULL,15
            FROM position_promotion_requests r JOIN user_rh u ON u.id=r.user_id
            WHERE r.status='pending' AND lower(coalesce(u.unit_code,'roxwood'))=lower({unit})
            UNION ALL
            SELECT u.id, 'promotion_review',r.id::text,CASE WHEN r.status='approved' THEN 'promotion_approved' ELSE 'promotion_rejected' END,
                   u.full_name,'',r.reviewed_at AT TIME ZONE 'Asia/Jakarta',r.from_position::text,r.to_position::text,r.status::text,15
            FROM position_promotion_requests r JOIN user_rh u ON u.id=r.user_id
            WHERE r.status IN ('approved','rejected') AND r.reviewed_at IS NOT NULL
              AND lower(coalesce(u.unit_code,'roxwood'))=lower({unit})
            UNION ALL
            SELECT c.id, 'medical_record',r.id::text,'medical_record',coalesce(c.full_name,'Medis'),
                   concat('Input rekam medis pasien ',r.patient_name,
                     CASE WHEN d.full_name IS NOT NULL THEN concat(' (DPJP: ',d.full_name,')') ELSE '' END),
                   r.created_at AT TIME ZONE 'Asia/Jakarta',NULL,NULL,NULL,15
            FROM (
                SELECT r.* FROM medical_records r LEFT JOIN user_rh c ON c.id=r.created_by
                WHERE coalesce(r.visibility_scope,'standard')='standard' AND lower(coalesce(c.unit_code,'roxwood'))=lower({unit})
                ORDER BY r.created_at DESC NULLS LAST,r.id::text DESC LIMIT 15
            ) r LEFT JOIN user_rh c ON c.id=r.created_by LEFT JOIN user_rh d ON d.id=r.doctor_id
            UNION ALL
            SELECT NULL, 'ems_service',id::text,'medical_service',medic_name,
                   concat('Input layanan ',service_type,
                   CASE WHEN nullif(service_detail,'') IS NOT NULL THEN concat(' - ',service_detail) ELSE '' END,
                   CASE WHEN nullif(patient_name,'') IS NOT NULL THEN concat(' untuk ',patient_name) ELSE '' END),
                   created_at AT TIME ZONE 'Asia/Jakarta',NULL,NULL,NULL,20
            FROM (
                SELECT * FROM ems_sales WHERE lower(coalesce(unit_code,'roxwood'))=lower({unit})
                ORDER BY created_at DESC NULLS LAST,id::text DESC LIMIT 20
            ) services
            UNION ALL
            SELECT id, 'account_created',id::text,'account_created',full_name,'',
                   created_at AT TIME ZONE 'Asia/Jakarta',position::text,role::text,batch::text,20
            FROM (
                SELECT * FROM user_rh WHERE lower(coalesce(unit_code,'roxwood'))=lower({unit})
                ORDER BY created_at DESC NULLS LAST,id::text DESC LIMIT 20
            ) accounts
            UNION ALL
            SELECT NULL, 'applicant_new',id::text,'applicant_new',ic_name,'Pendaftar baru mengisi form rekrutmen',
                   created_at,NULL,NULL,NULL,20
            FROM (
                SELECT * FROM medical_applicants 
                ORDER BY created_at DESC NULLS LAST,id::text DESC LIMIT 20
            ) applicants
            UNION ALL
            SELECT NULL, 'applicant_final',d.id::text,CASE WHEN d.final_result='lolos' THEN 'candidate_accepted' ELSE 'candidate_rejected' END,
                   a.ic_name,concat('Keputusan akhir kandidat: ',CASE WHEN d.final_result='lolos' THEN 'diterima' ELSE 'ditolak' END),
                   d.decided_at,NULL,NULL,NULL,20
            FROM applicant_final_decisions d JOIN medical_applicants a ON a.id=d.applicant_id
            
        ), ranked AS (
            SELECT *,row_number() OVER (PARTITION BY source ORDER BY happened_at DESC,raw_id DESC) AS rn
            FROM events WHERE happened_at IS NOT NULL
        )
        SELECT medic_id::int,source,raw_id,kind,name,description,detail_a,detail_b,detail_c,
               floor(extract(epoch FROM happened_at))::bigint AS timestamp,
               (floor(extract(epoch FROM CURRENT_TIMESTAMP)) - floor(extract(epoch FROM happened_at)))::bigint AS age
        FROM ranked WHERE rn <= cap AND happened_at >= to_timestamp(1)
        ORDER BY floor(extract(epoch FROM happened_at)) DESC,(source || '-' || raw_id) DESC LIMIT 30
    "#).select().await?;
    rows.into_iter()
        .map(|row| {
            let source: String = row.try_get("source")?;
            let a: Option<String> = row.try_get("detail_a")?;
            let b: Option<String> = row.try_get("detail_b")?;
            let c: Option<String> = row.try_get("detail_c")?;
            let mut description: String = row.try_get("description")?;
            if source == "account_created" {
                let mut parts = Vec::new();
                if a.as_deref().is_some_and(|v| !v.is_empty()) {
                    parts.push(position_label(a.as_deref()));
                }
                if let Some(role) = b.as_deref().filter(|v| !v.is_empty()) {
                    parts.push(role_label(role));
                }
                if let Some(batch) = c.as_deref().filter(|v| !v.is_empty() && *v != "0") {
                    parts.push(format!("Batch {batch}"));
                }
                description = if parts.is_empty() {
                    "Akun baru dibuat".into()
                } else {
                    format!("Akun baru dibuat ({})", parts.join(", "))
                };
            } else if source == "promotion_request" || source == "promotion_review" {
                let positions = format!("{} -> {}", position_label(a.as_deref()), position_label(b.as_deref()));
                description = if source == "promotion_request" {
                    format!("Mengajukan kenaikan jabatan {positions}")
                } else {
                    format!(
                        "Pengajuan jabatan {positions} {}",
                        if c.as_deref() == Some("approved") {
                            "disetujui"
                        } else {
                            "ditolak"
                        }
                    )
                };
            }
            let timestamp: i64 = row.try_get("timestamp")?;
            let age: i64 = row.try_get("age")?;
            let time_ago = if age < 60 {
                "Baru saja".to_owned()
            } else if age < 3600 {
                format!("{} menit lalu", age / 60)
            } else if age < 86400 {
                format!("{} jam lalu", age / 3600)
            } else {
                chrono::DateTime::from_timestamp(timestamp, 0)
                    .map(|d| (d + chrono::TimeDelta::hours(7)).format("%d %b %H:%M").to_string())
                    .unwrap_or_default()
            };
            Ok(Activity {
                medic_id: row.try_get("medic_id")?,
                id: format!("{}-{}", source, row.try_get::<String>("raw_id")?),
                activity_type: row.try_get("kind")?,
                medic_name: row
                    .try_get::<Option<String>>("name")?
                    .map(|name| name.trim().to_owned())
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| "System".into()),
                description: description.trim().to_owned(),
                timestamp,
                time_ago,
            })
        })
        .collect()
}

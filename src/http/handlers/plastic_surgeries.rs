use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Params, Query, Redirect, Valid};
use laravel::validation::invalid;
use serde::Serialize;

use crate::models::UserRh;

#[laravel::input]
#[validate(authenticated)]
pub struct StorePlasticSurgery {
    #[validate(required, date)]
    tanggal: String,
    #[validate(required, one_of("Rekonstruksi Wajah", "Suntik Putih"))]
    jenis_operasi: String,
    #[validate(required, min_value(1))]
    id_penanggung_jawab: i32,
    #[validate(required, max_length(3000))]
    alasan: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ReviewPlasticSurgery {
    #[validate(required, one_of("approved", "rejected"))]
    status: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyAction {
    action: Option<String>,
    id: Option<i32>,
    tanggal: Option<String>,
    jenis_operasi: Option<String>,
    id_penanggung_jawab: Option<i32>,
    alasan: Option<String>,
}

#[laravel::query]
pub struct LegacyReview {
    action: Option<String>,
    id: Option<i32>,
}

pub async fn legacy_review(Query(query): Query<LegacyReview>) -> laravel::Result<Redirect> {
    if query.action.as_deref() == Some("approve") {
        if let Some(id) = query.id.filter(|id| *id > 0) {
            return Ok(Redirect::to(format!("/dashboard/plastic-surgeries?review={id}")));
        }
    }
    Ok(Redirect::to("/dashboard/plastic-surgeries"))
}

pub async fn legacy_action(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyAction>,
) -> laravel::Result<Redirect> {
    if let Some(action) = form.action.as_deref() {
        let status = match action {
            "approve" => "approved",
            "reject" => "rejected",
            _ => {
                laravel::abort!(400);
            }
        };
        let Some(id) = form.id.filter(|id| *id > 0) else {
            laravel::abort!(400);
        };
        return review_surgery(&user, id, status).await;
    }
    let tanggal = form.tanggal.unwrap_or_default();
    let jenis_operasi = form.jenis_operasi.unwrap_or_default();
    let alasan = form.alasan.unwrap_or_default();
    let supervisor = form.id_penanggung_jawab.unwrap_or_default();
    if !chrono::NaiveDate::parse_from_str(&tanggal, "%Y-%m-%d")
        .is_ok_and(|date| date.format("%Y-%m-%d").to_string() == tanggal)
    {
        invalid!(tanggal => "Tanggal tidak valid.");
    }
    if !matches!(jenis_operasi.as_str(), "Rekonstruksi Wajah" | "Suntik Putih") {
        invalid!(jenis_operasi => "Jenis operasi tidak valid.");
    }
    if alasan.trim().is_empty() || alasan.chars().count() > 3000 {
        invalid!(alasan => "Alasan wajib diisi, maksimal 3000 karakter.");
    }
    if supervisor <= 0 {
        invalid!(id_penanggung_jawab => "Pilih penanggung jawab.");
    }
    save_surgery(
        &user,
        StorePlasticSurgery {
            tanggal,
            jenis_operasi,
            id_penanggung_jawab: supervisor,
            alasan,
        },
    )
    .await
}

#[derive(Serialize)]
struct Medic {
    id: i32,
    name: String,
    position: Option<String>,
}

#[derive(Serialize)]
struct Surgery {
    id: i32,
    date: String,
    medic: String,
    kind: String,
    supervisor: String,
    reason: Option<String>,
    status: String,
    approved_by: Option<String>,
    approved_at: Option<String>,
    can_review: bool,
    can_view_reason: bool,
}

pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let position = db::query!("SELECT position FROM user_rh WHERE id={user.id}::bigint")
        .select_one()
        .await?
        .map(|r| r.try_get::<Option<String>>("position"))
        .transpose()?
        .flatten()
        .unwrap_or_default();
    let position = super::promotion_requests::normalize_position(&position);
    let may_view_reason =
        user.role.trim().eq_ignore_ascii_case("manager") || !matches!(position.as_str(), "trainee" | "paramedic");
    let medics = db::query!(
        r#"SELECT id,full_name,position FROM user_rh
      WHERE is_active=1 AND lower(coalesce(unit_code,'roxwood'))=lower({unit})
      ORDER BY lower(full_name),id"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Medic> {
        let position: Option<String> = r.try_get("position")?;
        Ok(Medic {
            id: r.try_get("id")?,
            name: r.try_get("full_name")?,
            position: position.as_deref().map(super::promotion_requests::normalize_position),
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let medics: Vec<_> = medics
        .into_iter()
        .filter(|medic| {
            matches!(
                medic.position.as_deref(),
                Some("co_asst" | "general_practitioner" | "specialist")
            )
        })
        .collect();
    let rows = db::query!(
        r#"SELECT p.id,p.tanggal::text AS date,p.jenis_operasi,p.alasan,p.status,
      u.full_name AS medic,s.full_name AS supervisor,a.full_name AS approver,p.approved_at::text AS approved_at,
      p.id_penanggung_jawab FROM medic_operasi_plastik p
      JOIN user_rh u ON u.id=p.id_user JOIN user_rh s ON s.id=p.id_penanggung_jawab
      LEFT JOIN user_rh a ON a.id=p.approved_by
      WHERE lower(coalesce(u.unit_code,'roxwood'))=lower({unit}) ORDER BY p.created_at DESC,p.id DESC"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Surgery> {
        let status: String = r.try_get("status")?;
        let can_view_reason = status == "pending" && may_view_reason;
        Ok(Surgery {
            id: r.try_get("id")?,
            date: r.try_get("date")?,
            medic: r.try_get("medic")?,
            kind: r.try_get("jenis_operasi")?,
            supervisor: r.try_get("supervisor")?,
            reason: if can_view_reason {
                Some(r.try_get("alasan")?)
            } else {
                None
            },
            can_review: can_view_reason && !user.role.trim().eq_ignore_ascii_case("staff"),
            can_view_reason,
            status,
            approved_by: r.try_get("approver")?,
            approved_at: r.try_get("approved_at")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let remaining_days = db::query!(
        "SELECT GREATEST(0,25-ABS((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date-MAX(tanggal)))::integer AS remaining
         FROM medic_operasi_plastik WHERE id_user={user.id}::bigint HAVING COUNT(*)>0"
    ).select_one().await?.map(|r| r.try_get::<i32>("remaining")).transpose()?.unwrap_or(0);
    let name = user.full_name.clone();
    Ok(inertia::render(
        "PlasticSurgeries",
        props! { medics, rows, name, remaining_days },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<StorePlasticSurgery>,
) -> laravel::Result<Redirect> {
    save_surgery(&user, form).await
}

async fn save_surgery(user: &UserRh, form: StorePlasticSurgery) -> laravel::Result<Redirect> {
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    db::transaction(async |tx| {
        let lock = format!("plastic-surgery:{}", user.id);
        db::query!(tx, "SELECT pg_advisory_xact_lock(hashtextextended({lock},0))").statement().await?;
        let remaining = db::query!(tx,
            "SELECT GREATEST(0,25-ABS((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date-MAX(tanggal)))::integer AS remaining
             FROM medic_operasi_plastik WHERE id_user={user.id}::bigint HAVING COUNT(*)>0"
        ).select_one().await?.map(|r| r.try_get::<i32>("remaining")).transpose()?.unwrap_or(0);
        if remaining > 0 {
            invalid!(tanggal => format!("Tunggu {remaining} hari lagi untuk pengajuan operasi plastik berikutnya."));
        }
        let supervisor = db::query!(tx,
            "SELECT position FROM user_rh WHERE id={form.id_penanggung_jawab}
             AND is_active=1 AND lower(coalesce(unit_code,'roxwood'))=lower({unit})"
        ).select_one().await?;
        let position = supervisor.map(|row| row.try_get::<Option<String>>("position")).transpose()?.flatten()
            .as_deref().map(super::promotion_requests::normalize_position);
        if !matches!(position.as_deref(), Some("co_asst" | "general_practitioner" | "specialist")) {
            invalid!(id_penanggung_jawab => "Pilih medis aktif minimal Co. Asst di unit ini.");
        }
        db::query!(tx,
            "INSERT INTO medic_operasi_plastik (id_user,tanggal,jenis_operasi,id_penanggung_jawab,alasan,status)
             VALUES ({user.id}::bigint,{form.tanggal}::date,{form.jenis_operasi},{form.id_penanggung_jawab},{form.alasan},'pending')"
        ).statement().await?;
        let message = format!("Pengaju: {}\nJenis Operasi: {}\nTanggal: {}\nAlasan: {}", user.full_name, form.jenis_operasi, form.tanggal, form.alasan);
        db::query!(tx, "INSERT INTO user_inbox (user_id,title,message,type,is_read) VALUES ({form.id_penanggung_jawab},'Permohonan Operasi Plastik',{message},'operasi',0)")
            .statement().await?;
        Ok(())
    }).await?;
    Ok(Redirect::to("/dashboard/plastic-surgeries").with(
        "status",
        "Data operasi plastik berhasil disimpan. Permohonan telah dikirim ke penanggung jawab untuk ditinjau.",
    ))
}

pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    Valid(form): Valid<ReviewPlasticSurgery>,
) -> laravel::Result<Redirect> {
    review_surgery(&user, id, &form.status).await
}

async fn review_surgery(user: &UserRh, id: i32, status: &str) -> laravel::Result<Redirect> {
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let reviewer = !user.role.trim().eq_ignore_ascii_case("staff");
    let row = db::query!(
        r#"UPDATE medic_operasi_plastik p SET status={status},approved_by={user.id}::bigint,
      approved_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' FROM user_rh u
      WHERE p.id={id} AND p.id_user=u.id AND lower(coalesce(u.unit_code,'roxwood'))=lower({unit})
      AND p.status='pending' AND {reviewer} RETURNING p.id"#
    )
    .select_one()
    .await?;
    if row.is_none() {
        laravel::abort!(403);
    }
    Ok(Redirect::to("/dashboard/plastic-surgeries").with("status", "Status operasi berhasil diperbarui."))
}

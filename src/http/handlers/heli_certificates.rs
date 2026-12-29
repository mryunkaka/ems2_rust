use laravel::auth::Authenticated;
use laravel::db;
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::prelude::Json;
use laravel::prelude::{OrAbort, Params, Query, Redirect, Valid};
use laravel::storage::{self, FileResponse};
use laravel::validation::invalid;
use serde::Serialize;

use crate::models::UserRh;

#[laravel::query]
pub struct CertificateFilters {
    #[validate(one_of("all", "roxwood", "alta"))]
    unit: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct CertificateUpdate {
    #[validate(one_of("enable", "disable"))]
    license_action: Option<String>,
    valid_from: Option<String>,
    valid_until: Option<String>,
    #[validate(image, mimes("jpg", "jpeg", "png"), max_kilobytes(1024))]
    certificate: Option<UploadedFile>,
    #[serde(default)]
    delete_certificate: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct CertificateSettings {
    #[validate(required, min_length(16), max_length(16))]
    pub starts_at: String,
    #[validate(required, min_length(16), max_length(16))]
    pub ends_at: String,
    #[validate(required, min_value(1), max_value(100))]
    pub max_slots: i32,
    #[validate(one_of("", "trainee", "paramedic", "co_asst", "general_practitioner", "specialist"))]
    pub min_position: Option<String>,
}

#[derive(Serialize)]
struct Certificate {
    id: i32,
    name: String,
    position: Option<String>,
    role: Option<String>,
    division: Option<String>,
    joined: Option<String>,
    valid_from: Option<String>,
    valid_until: Option<String>,
    active: bool,
    valid: bool,
    disabled: bool,
    has_file: bool,
    file_available: bool,
}

#[derive(Serialize)]
struct Settings {
    starts_at: String,
    ends_at: String,
    max_slots: i32,
    min_position: Option<String>,
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<CertificateFilters>,
) -> laravel::Result<Page> {
    let access = access(&user).await?;
    if !access.view {
        laravel::abort!(403);
    }
    let unit = filters.unit.unwrap_or_else(|| "all".into());
    let rows = db::query!(
        r#"SELECT u.id, u.full_name, u.position, u.role, u.division,
             TO_CHAR(u.tanggal_masuk, 'YYYY-MM-DD') AS joined,
             TO_CHAR(u.sertifikat_heli_valid_from, 'YYYY-MM-DD') AS valid_from,
             TO_CHAR(u.sertifikat_heli_valid_until, 'YYYY-MM-DD') AS valid_until,
             u.is_active, u.heli_certificate_disabled,
             NOT u.heli_certificate_disabled AND COALESCE(u.sertifikat_heli_valid_until >= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date, true) AS valid,
             (NULLIF(BTRIM(u.sertifikat_heli), '') IS NOT NULL) AS has_file,
             u.sertifikat_heli AS certificate_path
           FROM user_rh u
           WHERE ({unit} = 'all' OR lower(COALESCE(u.unit_code, 'roxwood')) = {unit})
             AND NULLIF(BTRIM(u.sertifikat_heli), '') IS NOT NULL
             AND NOT (COALESCE(u.is_active,0)=0 AND
               (u.resigned_at IS NOT NULL OR NULLIF(BTRIM(u.resign_reason),'') IS NOT NULL))
           ORDER BY u.is_active DESC, LOWER(u.full_name), u.id"#
    ).select().await?;
    let mut certificates = Vec::with_capacity(rows.len());
    for row in rows {
        let id: i32 = row.try_get("id")?;
        let path: String = row.try_get("certificate_path")?;
        let active: i16 = row.try_get("is_active")?;
        certificates.push(Certificate {
            id,
            name: row.try_get("full_name")?,
            position: row.try_get("position")?,
            role: row.try_get("role")?,
            division: row.try_get("division")?,
            joined: row.try_get("joined")?,
            valid_from: row.try_get("valid_from")?,
            valid_until: row.try_get("valid_until")?,
            active: active == 1,
            valid: row.try_get("valid")?,
            disabled: row.try_get("heli_certificate_disabled")?,
            has_file: row.try_get("has_file")?,
            file_available: certificate_available(id, &path).await?,
        });
    }
    let settings = db::query!(
        r#"SELECT TO_CHAR(start_datetime, 'YYYY-MM-DD"T"HH24:MI') AS starts_at,
             TO_CHAR(end_datetime, 'YYYY-MM-DD"T"HH24:MI') AS ends_at, max_slots, min_jabatan
           FROM sertifikat_heli_settings ORDER BY id DESC LIMIT 1"#
    )
    .select_one()
    .await?
    .map(|row| -> laravel::Result<Settings> {
        Ok(Settings {
            starts_at: row.try_get("starts_at")?,
            ends_at: row.try_get("ends_at")?,
            max_slots: row.try_get("max_slots")?,
            min_position: row.try_get("min_jabatan")?,
        })
    })
    .transpose()?;
    Ok(inertia::render(
        "HeliCertificates",
        props! {
            certificates, settings, unit, can_manage => access.manage,
            can_choose_unit => true,
        },
    ))
}

pub async fn duty(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<CertificateFilters>,
) -> laravel::Result<Json<serde_json::Value>> {
    if !access(&user).await?.view {
        laravel::abort!(403);
    }
    let unit = filters.unit.unwrap_or_else(|| "all".into());
    let rows = db::query!(
        r#"SELECT id,upper(trim(citizen_id)) AS citizen_id,
        to_char(sertifikat_heli_valid_from,'YYYY-MM-DD') AS first,
        to_char(sertifikat_heli_valid_until,'YYYY-MM-DD') AS last
        FROM user_rh WHERE nullif(trim(sertifikat_heli),'') IS NOT NULL
          AND NOT (coalesce(is_active,0)=0 AND (resigned_at IS NOT NULL OR nullif(trim(resign_reason),'') IS NOT NULL))
          AND ({unit}='all' OR lower(coalesce(unit_code,'roxwood'))={unit})
          AND NOT heli_certificate_disabled
          AND sertifikat_heli_valid_from IS NOT NULL AND sertifikat_heli_valid_until IS NOT NULL
          AND sertifikat_heli_valid_from <= sertifikat_heli_valid_until
          AND nullif(trim(citizen_id),'') IS NOT NULL"#
    )
    .select()
    .await?;
    let mut periods = std::collections::HashMap::<(String, String), Vec<(i32, String)>>::new();
    for row in rows {
        periods
            .entry((row.try_get("first")?, row.try_get("last")?))
            .or_default()
            .push((row.try_get("id")?, row.try_get("citizen_id")?));
    }
    if periods.is_empty() {
        return Ok(Json(serde_json::json!({"success":true,"duty_hours":{}})));
    }
    let enabled: bool = db::query!("SELECT coalesce((SELECT is_enabled FROM system_api_controls WHERE control_key='all_external_apis'),1)=1 AND coalesce((SELECT is_enabled FROM system_api_controls WHERE control_key='medical_center'),1)=1 AS enabled")
        .select_one().await?.or_abort(500)?.try_get("enabled")?;
    if !enabled {
        return Ok(Json(serde_json::json!({"success":false})));
    }
    use futures_util::{StreamExt, stream};
    let reports = stream::iter(periods)
        .map(|((first, last), users)| async move {
            let fetch = || crate::integrations::duty_hours::fetch("custom_range", &first, &last);
            let report = match fetch().await {
                Ok(report) => report,
                Err(_) => {
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                    match fetch().await {
                        Ok(report) => report,
                        Err(_) => return Err(users.into_iter().map(|(id, _)| id).collect::<Vec<_>>()),
                    }
                }
            };
            let mut totals = std::collections::HashMap::new();
            for row in report.rows {
                if let Some(citizen) = row
                    .registered_staff
                    .filter(|staff| staff.id > 0)
                    .and_then(|staff| staff.citizen_id)
                {
                    *totals.entry(citizen.trim().to_uppercase()).or_insert(0i64) += row.total_seconds.max(0);
                }
            }
            Ok(users
                .into_iter()
                .filter_map(|(id, citizen)| totals.get(&citizen).map(|seconds| (id, *seconds)))
                .collect::<Vec<_>>())
        })
        .buffer_unordered(3)
        .collect::<Vec<_>>()
        .await;
    let mut seconds = std::collections::HashMap::new();
    let mut failed_ids = Vec::new();
    let mut success = false;
    for result in reports {
        match result {
            Ok(rows) => {
                success = true;
                seconds.extend(rows);
            }
            Err(ids) => failed_ids.extend(ids),
        }
    }
    Ok(Json(serde_json::json!({
        "success": success, "partial": !failed_ids.is_empty(),
        "failed_ids": failed_ids, "duty_hours": seconds
    })))
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyCertificateUpdate {
    #[validate(required, min_value(1))]
    user_id: i32,
    sertifikat_heli_valid_from: Option<String>,
    sertifikat_heli_valid_until: Option<String>,
    #[validate(mimes("jpg", "jpeg", "png"), max_kilobytes(1024))]
    sertifikat_heli: Option<UploadedFile>,
    #[serde(default)]
    delete_certificate: bool,
}

pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    Valid(form): Valid<CertificateUpdate>,
) -> laravel::Result<Redirect> {
    if !access(&user).await?.manage {
        laravel::abort!(403);
    }
    if let Some(action) = form.license_action {
        let disabled = action == "disable";
        db::query!(
            "UPDATE user_rh SET heli_certificate_disabled={disabled}
             WHERE id={id} AND NULLIF(BTRIM(sertifikat_heli),'') IS NOT NULL RETURNING id"
        )
        .select_one()
        .await?
        .or_abort(404)?;
        let message = if disabled {
            "Sertifikat heli dinonaktifkan."
        } else {
            "Sertifikat heli diaktifkan kembali sesuai masa berlakunya."
        };
        return Ok(Redirect::to("/dashboard/heli-certificates").with("status", message));
    }
    save_certificate(
        id,
        form.valid_from,
        form.valid_until,
        form.certificate,
        form.delete_certificate,
    )
    .await
}

pub async fn legacy_update(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyCertificateUpdate>,
) -> laravel::Result<Redirect> {
    if !access(&user).await?.manage {
        laravel::abort!(403);
    }
    save_certificate(
        form.user_id,
        form.sertifikat_heli_valid_from,
        form.sertifikat_heli_valid_until,
        form.sertifikat_heli,
        form.delete_certificate,
    )
    .await
}

async fn save_certificate(
    id: i32,
    valid_from: Option<String>,
    valid_until: Option<String>,
    certificate: Option<UploadedFile>,
    delete_certificate: bool,
) -> laravel::Result<Redirect> {
    let valid_from = valid_from.filter(|s| !s.is_empty());
    let valid_until = valid_until.filter(|s| !s.is_empty());
    for date in [&valid_from, &valid_until].into_iter().flatten() {
        if date.parse::<laravel::time::civil::Date>().is_err() {
            invalid!(valid_from => "Tanggal sertifikat tidak valid.");
        }
    }
    if valid_from.is_some() != valid_until.is_some()
        || matches!((&valid_from, &valid_until), (Some(first), Some(last)) if last < first)
        || (certificate.is_some() && valid_from.is_none())
    {
        invalid!(valid_until => "Isi kedua tanggal dengan urutan yang valid.");
    }
    if delete_certificate && certificate.is_some() {
        invalid!(certificate => "Pilih unggahan baru atau hapus sertifikat.");
    }
    let old_path = certificate_owner(id).await?;
    let new_path = match certificate {
        Some(file) => Some(file.store("heli-certificates").disk("local").await?),
        None if delete_certificate => None,
        None => old_path.clone(),
    };
    let result = db::query!(
        r#"UPDATE user_rh SET sertifikat_heli = {new_path},
             heli_certificate_disabled = heli_certificate_disabled AND NOT {delete_certificate},
             sertifikat_heli_valid_from = {valid_from}::date,
             sertifikat_heli_valid_until = {valid_until}::date
           WHERE id = {id}"#
    )
    .statement()
    .await;
    if let Err(error) = result {
        if new_path != old_path {
            if let Some(path) = new_path.as_deref().filter(|p| p.starts_with("heli-certificates/")) {
                let _ = storage::disk("local")?.delete(path).await;
            }
        }
        return Err(error);
    }
    if new_path != old_path {
        if let Some(path) = old_path.as_deref().filter(|p| p.starts_with("heli-certificates/")) {
            let _ = storage::disk("local")?.delete(path).await;
        }
    }
    Ok(Redirect::to("/dashboard/heli-certificates").with("status", "Sertifikat Heli berhasil diperbarui."))
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<CertificateSettings>,
) -> laravel::Result<Redirect> {
    if !access(&user).await?.manage {
        laravel::abort!(403);
    }
    save_settings(form).await
}

pub async fn save_settings(form: CertificateSettings) -> laravel::Result<Redirect> {
    if form.starts_at.parse::<laravel::time::civil::DateTime>().is_err() {
        invalid!(starts_at => "Waktu mulai tidak valid.");
    }
    if form.ends_at.parse::<laravel::time::civil::DateTime>().is_err() {
        invalid!(ends_at => "Waktu akhir tidak valid.");
    }
    if form.ends_at <= form.starts_at {
        invalid!(ends_at => "Waktu akhir harus setelah waktu mulai.");
    }
    let minimum = form.min_position.filter(|s| !s.is_empty());
    db::query!(
        r#"INSERT INTO sertifikat_heli_settings (start_datetime, end_datetime, max_slots, min_jabatan)
           VALUES ({form.starts_at}::timestamp, {form.ends_at}::timestamp, {form.max_slots}, {minimum})"#
    )
    .statement()
    .await?;
    Ok(Redirect::to("/dashboard/heli-certificates").with("status", "Periode pendaftaran Heli berhasil disimpan."))
}

pub async fn show(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
) -> laravel::Result<FileResponse> {
    if !access(&user).await?.view {
        laravel::abort!(403);
    }
    let path = certificate_owner(id).await?.or_abort(404)?;
    if !certificate_available(id, &path).await? {
        laravel::abort!(404);
    }
    storage::response(&path)
}

async fn certificate_available(id: i32, path: &str) -> laravel::Result<bool> {
    if path.contains("..") || path.contains('\\') {
        return Ok(false);
    }
    if !path.starts_with("heli-certificates/") {
        let Some((owner, file)) = path.strip_prefix("storage/user_docs/").and_then(|s| s.split_once('/')) else {
            return Ok(false);
        };
        if owner.split('-').next() != Some(format!("user_{id}").as_str())
            || file.contains('/')
            || !file.starts_with("sertifikat_heli")
        {
            return Ok(false);
        }
    }
    Ok(storage::exists(path).await?)
}

async fn certificate_owner(id: i32) -> laravel::Result<Option<String>> {
    let row = db::query!("SELECT sertifikat_heli FROM user_rh WHERE id={id}")
        .select_one()
        .await?
        .or_abort(404)?;
    Ok(row.try_get("sertifikat_heli")?)
}

struct Access {
    view: bool,
    manage: bool,
}

async fn access(user: &UserRh) -> laravel::Result<Access> {
    use crate::http::middleware::{can_access, normalize_division, normalize_role};
    let id = user.id as i32;
    let row = db::query!("SELECT division, COALESCE(cuti_status='active' AND
        (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date BETWEEN cuti_start_date AND cuti_end_date, false) AS on_leave
        FROM user_rh WHERE id={id}")
        .select_one().await?.or_abort(403)?;
    let division = normalize_division(&row.try_get::<Option<String>>("division")?.unwrap_or_default());
    let role = normalize_role(&user.role);
    let on_leave: bool = row.try_get("on_leave")?;
    let programmer = user.is_programmer_roxwood();
    let manager = matches!(
        role.as_str(),
        "probation manager" | "assisten manager" | "lead manager" | "head manager" | "vice director" | "director"
    );
    Ok(Access {
        view: !on_leave && (programmer || can_access(&division, "general affair")),
        manage: !on_leave && (programmer || (division == "general affair" && manager)),
    })
}

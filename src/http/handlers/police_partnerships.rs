use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use laravel::auth::Authenticated;
use laravel::db;
use laravel::http::{Download, UploadedFile};
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Dates, IntoResponse, Json, OrAbort, Params, Query, Redirect, StatusCode, Valid};
use laravel::session::Session;
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::http::unit_scope;
use crate::models::UserRh;

#[laravel::query]
pub struct PolicePartnershipFilters {
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
    #[validate(one_of(
        "today",
        "yesterday",
        "last7",
        "week1",
        "week2",
        "week3",
        "week4",
        "month1",
        "custom"
    ))]
    range: Option<String>,
    #[validate(date)]
    from: Option<String>,
    #[validate(date)]
    to: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StorePolicePartnership {
    #[validate(required, image, max_kilobytes(8192))]
    badge_file: UploadedFile,
    #[validate(required, one_of("Treatment", "Pertolongan Pertama"))]
    action_type: String,
    #[validate(required, min_length(16), max_length(16))]
    service_at: String,
}

#[laravel::query]
pub struct PoliceRecapFilters {
    #[validate(one_of(
        "today",
        "yesterday",
        "last7",
        "week1",
        "week2",
        "week3",
        "week4",
        "month1",
        "custom"
    ))]
    range: Option<String>,
    #[validate(date)]
    from: Option<String>,
    #[validate(date)]
    to: Option<String>,
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
    name: Option<String>,
}

#[laravel::query]
pub struct PoliceUserSearch {
    q: Option<String>,
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdatePolicePricing {
    #[validate(required, date)]
    from: String,
    #[validate(required, date)]
    to: String,
    #[validate(required, one_of("roxwood", "alta"))]
    unit_code: String,
    #[validate(required, one_of("per_qty", "per_week", "per_month"))]
    pricing_mode: String,
    #[validate(required, min_value(0), max_value(2147483647))]
    total_amount: i64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyPoliceAction {
    action: String,
    id: Option<i32>,
    amount: Option<i32>,
    pricing_mode: Option<String>,
    total_amount: Option<i64>,
    range_start: Option<String>,
    range_end: Option<String>,
    action_type: Option<String>,
    service_at: Option<String>,
    #[validate(image, max_kilobytes(5120))]
    badge_file: Option<UploadedFile>,
}

pub async fn legacy_action(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Valid(form): Valid<LegacyPoliceAction>,
) -> laravel::Result<Redirect> {
    match form.action.as_str() {
        "create" => {
            let Some(file) = form.badge_file else {
                invalid!(badge_file => "Foto badge wajib diunggah.");
            };
            let action_type = form.action_type.unwrap_or_default();
            if !matches!(action_type.as_str(), "Treatment" | "Pertolongan Pertama") {
                invalid!(action_type => "Tindakan tidak valid.");
            }
            let unit = unit_scope::selected_in_session(&user, None, &session, false).await?.0;
            store_record(
                &user,
                &unit,
                StorePolicePartnership {
                    badge_file: file,
                    action_type,
                    service_at: form.service_at.unwrap_or_default(),
                },
            )
            .await?;
        }
        "delete_record" => {
            let id = form.id.filter(|id| *id > 0).or_abort(404)?;
            let unit = unit_scope::selected_in_session(&user, None, &session, false).await?.0;
            delete_record(&user, id, &unit).await?;
        }
        "update_amount" => {
            if !can_manage_police(&user) {
                laravel::abort!(403);
            }
            let id = form.id.filter(|id| *id > 0).or_abort(404)?;
            let amount = form.amount.filter(|amount| *amount >= 0).unwrap_or(0);
            let unit = unit_scope::selected_in_session(&user, None, &session, false).await?.0;
            let updater = &user.full_name;
            let updated = db::query!("UPDATE police_partnership_records SET amount={amount}, amount_updated_by={updater}, amount_updated_at=CURRENT_TIMESTAMP WHERE id={id} AND unit_code={unit} RETURNING id")
                .select().await?;
            if updated.is_empty() {
                laravel::abort!(404);
            }
        }
        "update_pricing" => {
            if !can_manage_police(&user) {
                laravel::abort!(403);
            }
            let from = form
                .range_start
                .as_deref()
                .and_then(|s| s.get(..10))
                .unwrap_or_default();
            let to = form.range_end.as_deref().and_then(|s| s.get(..10)).unwrap_or_default();
            let valid_date = |s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok();
            let mode = form.pricing_mode.as_deref().unwrap_or("per_qty");
            if !valid_date(from)
                || !valid_date(to)
                || from > to
                || !matches!(mode, "per_qty" | "per_week" | "per_month")
            {
                invalid!(range_start => "Rentang tanggal atau mode harga tidak valid.");
            }
            let amount = form.total_amount.unwrap_or(0).max(0);
            if amount > i64::from(i32::MAX) {
                invalid!(total_amount => "Nominal melebihi batas.");
            }
            let pricing = UpdatePolicePricing {
                from: from.to_owned(),
                to: to.to_owned(),
                unit_code: unit_scope::selected_in_session(&user, None, &session, false).await?.0,
                pricing_mode: mode.to_owned(),
                total_amount: amount,
            };
            apply_pricing(&user, &pricing).await?;
            return Ok(Redirect::to("/dashboard/police-partnership/recap")
                .with("status", "Harga kerja sama Police berhasil diperbarui."));
        }
        _ => {
            invalid!(action => "Aksi tidak dikenali.");
        }
    }
    Ok(Redirect::to("/dashboard/police-partnership").with("status", "Perubahan kerja sama Police berhasil disimpan."))
}

pub async fn destroy(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    session: Session,
    Query(filters): Query<unit_scope::WriteUnitQuery>,
) -> laravel::Result<Redirect> {
    let unit = match filters.unit.as_deref() {
        Some(requested) => unit_scope::write_unit(&user, Some(requested)).await?,
        None => unit_scope::selected_in_session(&user, None, &session, false).await?.0,
    };
    delete_record(&user, id, &unit).await?;
    Ok(Redirect::to(format!("/dashboard/police-partnership?unit={unit}"))
        .with("status", "Data input Police berhasil dihapus."))
}

async fn delete_record(user: &UserRh, id: i32, unit: &str) -> laravel::Result<()> {
    let actor = user.id as i32;
    let manager = can_manage_police(user);
    let row = db::query!("DELETE FROM police_partnership_records WHERE id={id} AND unit_code={unit} AND ({manager} OR input_by_user_id={actor}) RETURNING badge_file_path")
        .select_one().await?.or_abort(404)?;
    let path: Option<String> = row.try_get("badge_file_path")?;
    if let Some(path) = path.filter(|p| p.starts_with("police-partnership/badges/") && !p.contains("..")) {
        let referenced: bool = db::query!(
            "SELECT EXISTS(SELECT 1 FROM police_partnership_records WHERE badge_file_path={path}) AS referenced"
        )
        .select_one()
        .await?
        .or_abort(500)?
        .try_get("referenced")?;
        if !referenced {
            let _ = laravel::storage::disk("public")?.delete(&path).await;
        }
    }
    Ok(())
}

#[laravel::input]
#[validate(authenticated)]
pub struct PayPolicePartnership {
    #[validate(min_value(1))]
    input_by_user_id: Option<i32>,
    #[validate(max_length(150))]
    input_by_name: Option<String>,
    #[validate(required, date)]
    from: String,
    #[validate(required, date)]
    to: String,
    #[validate(required, one_of("roxwood", "alta"))]
    unit_code: String,
    #[validate(required, one_of("direct", "titip"))]
    pay_method: String,
    #[validate(min_value(1))]
    titip_user_id: Option<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyPolicePayment {
    input_by_user_id: Option<i32>,
    input_by_name: Option<String>,
    range_start: String,
    range_end: String,
    pay_method: Option<String>,
    titip_to: Option<i32>,
}

pub async fn legacy_pay(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Valid(form): Valid<LegacyPolicePayment>,
) -> laravel::Result<laravel::http::Response> {
    let error = |status: StatusCode, message: &str| {
        (status, Json(json!({"success": false, "message": message}))).into_response()
    };
    if !can_manage_police(&user) {
        return Ok(error(StatusCode::FORBIDDEN, "Akses ditolak."));
    }
    let name = form.input_by_name.as_deref().unwrap_or_default().trim();
    let start = form.range_start.get(..10).unwrap_or_default();
    let end = form.range_end.get(..10).unwrap_or_default();
    let valid_date = |value| chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").is_ok();
    let id = form.input_by_user_id.filter(|id| *id > 0);
    let method = form.pay_method.as_deref().unwrap_or("direct");
    let proxy = form.titip_to.filter(|id| *id > 0);
    if name.is_empty()
        || !valid_date(start)
        || !valid_date(end)
        || start > end
        || !matches!(method, "direct" | "titip")
        || (method == "titip") != proxy.is_some()
    {
        return Ok(error(StatusCode::UNPROCESSABLE_ENTITY, "Data pembayaran tidak valid."));
    }
    let unit = unit_scope::selected_in_session(&user, None, &session, false).await?.0;
    let Some(paid_by) = payment_actor(&user, &unit, proxy).await? else {
        return Ok(error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "User tujuan titip tidak ditemukan pada unit ini.",
        ));
    };
    if !pay_records(&unit, id, name, start, end, &paid_by).await? {
        return Ok(error(
            StatusCode::NOT_FOUND,
            "Tidak ada pembayaran tertunda pada filter ini.",
        ));
    }
    Ok(
        Json(json!({"success": true, "message": format!("Pembayaran Police berhasil diproses untuk {name}")}))
            .into_response(),
    )
}

#[derive(Serialize)]
struct PolicePartnershipRecord {
    id: i32,
    service_at: String,
    action_type: String,
    police_badge_no: String,
    badge_file_url: Option<String>,
    badge_file_legacy: bool,
    input_by_name: String,
    can_delete: bool,
}

#[derive(Serialize)]
struct PoliceRecapRow {
    input_by_user_id: Option<i32>,
    input_by_name: String,
    total_input: i64,
    total_badges: i64,
    received_amount: i64,
    pending_amount: i64,
    paid_count: i64,
    pending_count: i64,
    status: String,
    paid_by: Option<String>,
}

#[derive(Serialize)]
pub struct PoliceUserOption {
    id: i32,
    full_name: String,
    role: String,
}

#[derive(Serialize)]
pub struct PoliceDetailRecord {
    id: i32,
    service_at: String,
    action_type: String,
    amount: i32,
    status: String,
    badge_file_url: Option<String>,
    badge_file_legacy: bool,
}

#[derive(Serialize)]
struct PoliceRecapTotals {
    total_input: i64,
    total_badges: i64,
    total_amount: i64,
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<PolicePartnershipFilters>,
    session: Session,
) -> laravel::Result<Page> {
    let range = filters.range.unwrap_or_else(|| "week4".to_owned());
    let requested_from = filters.from.unwrap_or_default();
    let requested_to = filters.to.unwrap_or_default();
    if range == "custom" && (requested_from.is_empty() || requested_to.is_empty()) {
        invalid!(range => "Pilih tanggal awal dan tanggal akhir untuk rentang custom.");
    }
    if range == "custom" && requested_from > requested_to {
        invalid!(to => "Tanggal akhir harus sama atau setelah tanggal awal.");
    }
    let user_id = user.id as i32;
    let unit_code = unit_scope::selected_in_session(&user, filters.unit.as_deref(), &session, true)
        .await?
        .0;
    let (period_start, period_end) = period_bounds(&range, &requested_from, &requested_to).await?;
    let manager = can_manage_police(&user);
    let recent_rows = db::query!(
        r#"SELECT records.id,
                  TO_CHAR(COALESCE(records.service_at, records.service_date::timestamp), 'DD Mon YYYY HH24:MI') AS service_at,
                  records.action_type, records.police_badge_no, records.badge_file_path,
                  records.input_by_name, records.input_by_user_id
           FROM police_partnership_records AS records
           WHERE records.unit_code = {unit_code}
             AND COALESCE(records.service_at, records.service_date::timestamp)::date = (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date
           ORDER BY COALESCE(records.service_at, records.service_date::timestamp) DESC, records.id DESC"#
    )
    .select()
    .await?;
    let recent = recent_rows
        .into_iter()
        .map(|row| {
            let badge_file_path: Option<String> = row.try_get("badge_file_path")?;
            let badge_file_legacy = is_legacy_badge_path(badge_file_path.as_deref());
            Ok(PolicePartnershipRecord {
                id: row.try_get("id")?,
                service_at: row.try_get("service_at")?,
                action_type: row.try_get("action_type")?,
                police_badge_no: row.try_get("police_badge_no")?,
                badge_file_url: badge_file_path.map(public_file_url),
                badge_file_legacy,
                input_by_name: row.try_get("input_by_name")?,
                can_delete: manager || row.try_get::<Option<i32>>("input_by_user_id")? == Some(user_id),
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;

    let recap_rows = db::query!(
        r#"SELECT records.id,
                  TO_CHAR(COALESCE(records.service_at, records.service_date::timestamp), 'DD Mon YYYY HH24:MI') AS service_at,
                  records.action_type, records.police_badge_no, records.badge_file_path,
                  records.input_by_name, records.input_by_user_id
           FROM police_partnership_records AS records
           WHERE records.unit_code = {unit_code}
             AND COALESCE(records.service_at, records.service_date::timestamp) >= {period_start}::date
             AND COALESCE(records.service_at, records.service_date::timestamp) < ({period_end}::date + INTERVAL '1 day')
           ORDER BY COALESCE(records.service_at, records.service_date::timestamp) DESC, records.id DESC"#
    )
    .select()
    .await?;
    let recap = recap_rows
        .into_iter()
        .map(|row| {
            let badge_file_path: Option<String> = row.try_get("badge_file_path")?;
            let badge_file_legacy = is_legacy_badge_path(badge_file_path.as_deref());
            Ok(PolicePartnershipRecord {
                id: row.try_get("id")?,
                service_at: row.try_get("service_at")?,
                action_type: row.try_get("action_type")?,
                police_badge_no: row.try_get("police_badge_no")?,
                badge_file_url: badge_file_path.map(public_file_url),
                badge_file_legacy,
                input_by_name: row.try_get("input_by_name")?,
                can_delete: manager || row.try_get::<Option<i32>>("input_by_user_id")? == Some(user_id),
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;

    Ok(inertia::render(
        "PolicePartnerships",
        props! {
            unit_code => unit_code,
            recent => recent,
            recap => recap,
            range => range,
            from => requested_from,
            to => requested_to,
            period_start => period_start,
            period_end => period_end,
            default_service_at => local_datetime_value(),
        },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Query(filters): Query<unit_scope::WriteUnitQuery>,
    Valid(form): Valid<StorePolicePartnership>,
) -> laravel::Result<Redirect> {
    let unit = match filters.unit.as_deref() {
        Some(requested) => unit_scope::write_unit(&user, Some(requested)).await?,
        None => unit_scope::selected_in_session(&user, None, &session, false).await?.0,
    };
    store_record(&user, &unit, form).await?;
    Ok(Redirect::to(format!("/dashboard/police-partnership?unit={unit}"))
        .with("status", "Police partnership record saved."))
}

async fn store_record(user: &UserRh, unit: &str, form: StorePolicePartnership) -> laravel::Result<()> {
    if !is_valid_datetime_local(&form.service_at) {
        invalid!(service_at => "Tanggal dan jam tindakan tidak valid.");
    }
    let user_id = user.id as i32;
    let unit_code = unit;
    let input_by_name = user.full_name.clone();
    let service_date = form.service_at[..10].to_owned();
    let service_at = form.service_at.replace('T', " ");
    let image_bytes = match form.badge_file.bytes().await {
        Ok(bytes) => bytes,
        Err(_) => invalid!(badge_file => "Foto badge tidak dapat dibaca."),
    };
    let compressed_badge = match compress_badge_image(&image_bytes) {
        Ok(bytes) => bytes,
        Err(_) => invalid!(badge_file => "Foto badge tidak dapat diproses."),
    };
    let uploaded_badge_path = form
        .badge_file
        .store("police-partnership/badges")
        .disk("public")
        .await?;
    let badge_file_path = uploaded_badge_path
        .rsplit_once('.')
        .map(|(stem, _)| format!("{stem}.jpg"))
        .unwrap_or_else(|| format!("{uploaded_badge_path}.jpg"));
    let public_disk = laravel::storage::disk("public")?;
    public_disk.put(&badge_file_path, compressed_badge.as_slice()).await?;
    if uploaded_badge_path != badge_file_path {
        public_disk.delete(&uploaded_badge_path).await?;
    }
    let unique_badge = Sha256::digest(badge_file_path.as_bytes());
    let attachment_timestamp = format!("{}00", service_at.replace('-', "").replace(' ', "").replace(':', ""));
    let police_badge_no = format!(
        "ATTACH-{}-{:02x}{:02x}{:02x}",
        attachment_timestamp, unique_badge[0], unique_badge[1], unique_badge[2]
    );
    let inserted = db::query!(
        r#"INSERT INTO police_partnership_records
           (police_badge_no, badge_file_path, action_type, service_date, service_at,
            input_by_user_id, input_by_name, unit_code)
           VALUES ({police_badge_no}, {badge_file_path}, {form.action_type},
                   {service_date}::date, {service_at}::timestamp,
                   {user_id}, {input_by_name}, {unit_code})"#
    )
    .statement()
    .await;
    if let Err(error) = inserted {
        let _ = public_disk.delete(&badge_file_path).await;
        return Err(error);
    }
    Ok(())
}

pub async fn recap(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<PoliceRecapFilters>,
    session: Session,
) -> laravel::Result<Page> {
    if !can_manage_police(&user) {
        laravel::abort!(403);
    }
    let range = filters.range.unwrap_or_else(|| "week3".to_owned());
    let requested_from = filters.from.unwrap_or_default();
    let requested_to = filters.to.unwrap_or_default();
    if range == "custom" && (requested_from.is_empty() || requested_to.is_empty()) {
        invalid!(range => "Pilih tanggal awal dan tanggal akhir untuk rentang custom.");
    }
    if range == "custom" && requested_from > requested_to {
        invalid!(to => "Tanggal akhir harus sama atau setelah tanggal awal.");
    }
    let (unit_code, can_choose_unit) =
        unit_scope::selected_in_session(&user, filters.unit.as_deref(), &session, true).await?;
    let (period_start, period_end) = period_bounds(&range, &requested_from, &requested_to).await?;
    let (rows, totals) = recap_rows(&unit_code, &period_start, &period_end).await?;
    Ok(inertia::render(
        "PolicePartnershipRecap",
        props! {
            rows => rows,
            totals => totals,
            range => range,
            from => requested_from,
            to => requested_to,
            period_start => period_start,
            period_end => period_end,
            unit_code => unit_code,
            can_manage => can_manage_police(&user),
            can_choose_unit => can_choose_unit,
        },
    ))
}

async fn recap_rows(
    unit_code: &str,
    period_start: &str,
    period_end: &str,
) -> laravel::Result<(Vec<PoliceRecapRow>, PoliceRecapTotals)> {
    let rows = db::query!(
        r#"SELECT input_by_user_id, input_by_name,
                  COUNT(*)::bigint AS total_input,
                  COUNT(badge_file_path)::bigint AS total_badges,
                  COALESCE(SUM(amount), 0)::bigint AS received_amount,
                  COALESCE(SUM(amount) FILTER (WHERE payment_status <> 'paid'), 0)::bigint AS pending_amount,
                  COUNT(*) FILTER (WHERE payment_status = 'paid')::bigint AS paid_count,
                  COUNT(*) FILTER (WHERE payment_status <> 'paid')::bigint AS pending_count,
                  STRING_AGG(DISTINCT NULLIF(paid_by, ''), ', ' ORDER BY NULLIF(paid_by, '')) AS paid_by
           FROM police_partnership_records
           WHERE unit_code = {unit_code}
             AND COALESCE(service_at, service_date::timestamp) >= {period_start}::date
             AND COALESCE(service_at, service_date::timestamp) < ({period_end}::date + INTERVAL '1 day')
           GROUP BY input_by_user_id, input_by_name
           ORDER BY received_amount DESC, total_input DESC, input_by_name ASC"#
    )
    .select()
    .await?;
    let mut total_input = 0;
    let mut total_badges = 0;
    let mut total_amount = 0;
    let rows = rows
        .into_iter()
        .map(|row| {
            let row_total_input: i64 = row.try_get("total_input")?;
            let row_total_badges: i64 = row.try_get("total_badges")?;
            let received_amount: i64 = row.try_get("received_amount")?;
            let pending_amount: i64 = row.try_get("pending_amount")?;
            let paid_count: i64 = row.try_get("paid_count")?;
            let pending_count: i64 = row.try_get("pending_count")?;
            total_input += row_total_input;
            total_badges += row_total_badges;
            total_amount += received_amount;
            let status = if pending_count == 0 {
                "paid"
            } else if paid_count > 0 {
                "partial"
            } else {
                "pending"
            };
            Ok(PoliceRecapRow {
                input_by_user_id: row.try_get("input_by_user_id")?,
                input_by_name: row.try_get("input_by_name")?,
                total_input: row_total_input,
                total_badges: row_total_badges,
                received_amount,
                pending_amount,
                paid_count,
                pending_count,
                status: status.to_owned(),
                paid_by: row.try_get("paid_by")?,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;

    Ok((
        rows,
        PoliceRecapTotals {
            total_input,
            total_badges,
            total_amount,
        },
    ))
}

pub async fn export(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<PoliceRecapFilters>,
    session: Session,
) -> laravel::Result<Download> {
    if !can_manage_police(&user) {
        laravel::abort!(403);
    }
    let range = filters.range.as_deref().unwrap_or("week3");
    let from = filters.from.as_deref().unwrap_or_default();
    let to = filters.to.as_deref().unwrap_or_default();
    if range == "custom" && (from.is_empty() || to.is_empty() || from > to) {
        invalid!(range => "Pilih rentang tanggal yang valid.");
    }
    let (start, end) = period_bounds(range, from, to).await?;
    let unit = unit_scope::selected_in_session(&user, filters.unit.as_deref(), &session, false)
        .await?
        .0;
    let (rows, totals) = recap_rows(&unit, &start, &end).await?;
    let bytes = match recap_workbook(&rows, &totals, &unit, &start, &end) {
        Ok(bytes) => bytes,
        Err(_) => laravel::abort!(500),
    };
    let now = chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now())
        .with_timezone(&chrono::FixedOffset::east_opt(7 * 3600).unwrap());
    Ok(Download::new(
        format!("rekap-police-{unit}-{}.xlsx", now.format("%Y%m%d-%H%M%S")),
        bytes,
    ))
}

fn recap_workbook(
    rows: &[PoliceRecapRow],
    totals: &PoliceRecapTotals,
    unit: &str,
    start: &str,
    end: &str,
) -> Result<Vec<u8>, rust_xlsxwriter::XlsxError> {
    use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder, Workbook};
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.set_name("Rekap Police")?;
    sheet.set_freeze_panes(7, 0)?;
    sheet.set_zoom(90);
    let title = Format::new()
        .set_bold()
        .set_font_size(16)
        .set_align(FormatAlign::Center)
        .set_font_color(Color::RGB(0x0F766E));
    let subtitle = Format::new()
        .set_align(FormatAlign::Center)
        .set_font_color(Color::RGB(0x64748B));
    let summary = Format::new()
        .set_bold()
        .set_background_color(Color::RGB(0xECFEFF))
        .set_border(FormatBorder::Thin)
        .set_border_color(Color::RGB(0xBAE6FD));
    let header = Format::new()
        .set_bold()
        .set_font_color(Color::White)
        .set_background_color(Color::RGB(0x0D9488))
        .set_align(FormatAlign::Center)
        .set_border(FormatBorder::Thin);
    let cell = Format::new()
        .set_border(FormatBorder::Thin)
        .set_border_color(Color::RGB(0xCBD5E1));
    let money = cell.clone().set_num_format("\"$\"#,##0");
    sheet.merge_range(0, 0, 0, 6, "REKAP KERJA SAMA POLICE", &title)?;
    sheet.merge_range(
        1,
        0,
        1,
        6,
        &format!("Unit: {unit} | Periode: {start} — {end}"),
        &subtitle,
    )?;
    sheet.write_string_with_format(3, 0, "Jumlah Input", &summary)?;
    sheet.write_number_with_format(3, 1, totals.total_input as f64, &summary)?;
    sheet.write_string_with_format(3, 3, "Total Foto Badge", &summary)?;
    sheet.write_number_with_format(3, 4, totals.total_badges as f64, &summary)?;
    sheet.write_string_with_format(3, 5, "Total Nilai", &summary)?;
    sheet.write_number_with_format(
        3,
        6,
        totals.total_amount as f64,
        &summary.clone().set_num_format("\"$\"#,##0"),
    )?;
    for (column, label) in [
        "No",
        "Nama Medis",
        "Total Input",
        "Total Foto Badge",
        "Hasil Diterima",
        "Status",
        "Dibayar Oleh",
    ]
    .iter()
    .enumerate()
    {
        sheet.write_string_with_format(6, column as u16, *label, &header)?;
    }
    for (index, row) in rows.iter().enumerate() {
        let n = index as u32 + 7;
        sheet.write_number_with_format(n, 0, (index + 1) as f64, &cell)?;
        sheet.write_string_with_format(n, 1, &row.input_by_name, &cell)?;
        sheet.write_number_with_format(n, 2, row.total_input as f64, &cell)?;
        sheet.write_number_with_format(n, 3, row.total_badges as f64, &cell)?;
        sheet.write_number_with_format(n, 4, row.received_amount as f64, &money)?;
        sheet.write_string_with_format(n, 5, if row.status == "paid" { "Dibayar" } else { "Pending" }, &cell)?;
        sheet.write_string_with_format(n, 6, row.paid_by.as_deref().unwrap_or("-"), &cell)?;
    }
    if rows.is_empty() {
        sheet.merge_range(7, 0, 7, 6, "Tidak ada data pada periode ini.", &subtitle)?;
    }
    for (column, width) in [7, 30, 16, 20, 26, 15, 30].iter().enumerate() {
        sheet.set_column_width(column as u16, *width)?;
    }
    workbook.save_to_buffer()
}

#[cfg(test)]
mod export_tests {
    use super::{PoliceRecapRow, PoliceRecapTotals, recap_workbook};
    use calamine::{DataType, Reader, open_workbook_auto_from_rs};
    use std::io::Cursor;

    #[test]
    fn police_workbook_preserves_summary_columns_and_numeric_amounts() {
        let rows = [PoliceRecapRow {
            input_by_user_id: Some(1),
            input_by_name: "QA Medic".into(),
            total_input: 2,
            total_badges: 1,
            received_amount: 3000,
            pending_amount: 0,
            paid_count: 2,
            pending_count: 0,
            status: "paid".into(),
            paid_by: Some("QA Manager".into()),
        }];
        let totals = PoliceRecapTotals {
            total_input: 2,
            total_badges: 1,
            total_amount: 3000,
        };
        let bytes = recap_workbook(&rows, &totals, "roxwood", "2026-01-05", "2026-01-11").unwrap();
        let mut workbook = open_workbook_auto_from_rs(Cursor::new(bytes)).unwrap();
        let sheet = workbook.worksheet_range("Rekap Police").unwrap();
        assert_eq!(
            sheet.get_value((6, 1)).unwrap().as_string().as_deref(),
            Some("Nama Medis")
        );
        assert_eq!(
            sheet.get_value((7, 1)).unwrap().as_string().as_deref(),
            Some("QA Medic")
        );
        assert_eq!(sheet.get_value((7, 4)).unwrap().as_f64(), Some(3000.0));
        assert_eq!(sheet.get_value((7, 5)).unwrap().as_string().as_deref(), Some("Dibayar"));
    }
}

pub async fn details(
    Authenticated(user): Authenticated<UserRh>,
    Params(input_by_user_id): Params<i32>,
    Query(filters): Query<PoliceRecapFilters>,
    session: Session,
) -> laravel::Result<Json<Vec<PoliceDetailRecord>>> {
    if !can_manage_police(&user) {
        laravel::abort!(403);
    }
    let name = filters.name.as_deref().unwrap_or_default().trim();
    if input_by_user_id < 0 || (input_by_user_id == 0 && (name.is_empty() || name.chars().count() > 150)) {
        laravel::abort!(400);
    }
    let range = filters.range.unwrap_or_else(|| "week3".to_owned());
    let from = filters.from.unwrap_or_default();
    let to = filters.to.unwrap_or_default();
    if range == "custom" && (from.is_empty() || to.is_empty() || from > to) {
        invalid!(range => "Rentang tanggal tidak valid.");
    }
    let unit_code = unit_scope::selected_in_session(&user, filters.unit.as_deref(), &session, false)
        .await?
        .0;
    let (period_start, period_end) = period_bounds(&range, &from, &to).await?;
    let rows = db::query!(
        r#"SELECT id,
                  TO_CHAR(COALESCE(service_at, service_date::timestamp), 'DD Mon YYYY HH24:MI') AS service_at,
                  action_type, amount, payment_status, badge_file_path
           FROM police_partnership_records
           WHERE unit_code = {unit_code}
             AND (({input_by_user_id} > 0 AND input_by_user_id = {input_by_user_id}
                    AND ({name} = '' OR input_by_name = {name}))
                  OR ({input_by_user_id} = 0 AND input_by_user_id IS NULL AND input_by_name = {name}))
             AND COALESCE(service_at, service_date::timestamp) >= {period_start}::date
             AND COALESCE(service_at, service_date::timestamp) < ({period_end}::date + INTERVAL '1 day')
           ORDER BY COALESCE(service_at, service_date::timestamp) DESC, id DESC"#
    )
    .select()
    .await?;
    let details = rows
        .into_iter()
        .map(|row| {
            let badge_file_path: Option<String> = row.try_get("badge_file_path")?;
            let badge_file_legacy = is_legacy_badge_path(badge_file_path.as_deref());
            Ok(PoliceDetailRecord {
                id: row.try_get("id")?,
                service_at: row.try_get("service_at")?,
                action_type: row.try_get("action_type")?,
                amount: row.try_get("amount")?,
                status: row.try_get("payment_status")?,
                badge_file_url: badge_file_path.map(public_file_url),
                badge_file_legacy,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;
    Ok(Json(details))
}

pub async fn update_pricing(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<UpdatePolicePricing>,
) -> laravel::Result<Redirect> {
    apply_pricing(&user, &form).await?;
    Ok(Redirect::to("/dashboard/police-partnership/recap")
        .with("status", "Harga kerja sama Police berhasil diperbarui."))
}

async fn apply_pricing(user: &UserRh, form: &UpdatePolicePricing) -> laravel::Result<()> {
    if !can_manage_police(&user) {
        laravel::abort!(403);
    }
    if form.from > form.to {
        invalid!(to => "Tanggal akhir harus sama atau setelah tanggal awal.");
    }
    let unit_code = unit_scope::write_unit(user, Some(&form.unit_code)).await?;
    let updater = user.full_name.clone();
    let row = db::query!(
        r#"SELECT COUNT(*)::bigint AS record_count FROM police_partnership_records
           WHERE unit_code = {unit_code} AND COALESCE(service_at, service_date::timestamp) >= {form.from}::date
             AND COALESCE(service_at, service_date::timestamp) < ({form.to}::date + INTERVAL '1 day')"#
    )
    .select_one()
    .await?
    .or_abort(500)?;
    let record_count: i64 = row.try_get("record_count")?;
    if record_count == 0 {
        invalid!(total_amount => "Tidak ada input Police pada periode ini.");
    }
    db::query!(
        r#"WITH ordered AS (
               SELECT id, ROW_NUMBER() OVER (ORDER BY COALESCE(service_at, service_date::timestamp), id) AS position,
                      COUNT(*) OVER () AS record_count
               FROM police_partnership_records
               WHERE unit_code = {unit_code} AND COALESCE(service_at, service_date::timestamp) >= {form.from}::date
                 AND COALESCE(service_at, service_date::timestamp) < ({form.to}::date + INTERVAL '1 day')
           ), allocations AS (
               SELECT id,
                      CASE WHEN {form.pricing_mode} = 'per_qty' THEN {form.total_amount}
                           ELSE ({form.total_amount} / NULLIF(record_count, 0)) +
                                CASE WHEN position <= MOD({form.total_amount}, NULLIF(record_count, 0)) THEN 1 ELSE 0 END
                      END::integer AS amount
               FROM ordered
           )
           UPDATE police_partnership_records AS records
           SET amount = allocations.amount, pricing_mode = {form.pricing_mode},
               amount_updated_by = {updater}, amount_updated_at = CURRENT_TIMESTAMP,
               payment_status = 'pending', paid_at = NULL, paid_by = NULL
           FROM allocations WHERE records.id = allocations.id AND records.unit_code = {unit_code}"#
    )
    .statement()
    .await?;
    Ok(())
}

pub async fn pay(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<PayPolicePartnership>,
) -> laravel::Result<Redirect> {
    if !can_manage_police(&user) {
        laravel::abort!(403);
    }
    if form.from > form.to {
        invalid!(to => "Tanggal akhir harus sama atau setelah tanggal awal.");
    }
    let name = form.input_by_name.as_deref().unwrap_or_default().trim();
    if form.input_by_user_id.is_none() && name.is_empty() {
        invalid!(input_by_name => "Pilih nama medis untuk pembayaran.");
    }
    let unit_code = unit_scope::write_unit(&user, Some(&form.unit_code)).await?;
    if (form.pay_method == "titip") != form.titip_user_id.is_some() {
        invalid!(titip_user_id => "Pilih user penerima dari hasil pencarian.");
    }
    let Some(paid_by) = payment_actor(&user, &unit_code, form.titip_user_id).await? else {
        invalid!(titip_user_id => "User tujuan titip tidak ditemukan pada unit ini.");
    };
    if !pay_records(&unit_code, form.input_by_user_id, name, &form.from, &form.to, &paid_by).await? {
        invalid!(input_by_user_id => "Tidak ada pembayaran tertunda untuk medis dan periode ini.");
    }
    Ok(Redirect::to("/dashboard/police-partnership/recap").with("status", "Pembayaran Police berhasil diproses."))
}

async fn payment_actor(user: &UserRh, unit: &str, proxy: Option<i32>) -> laravel::Result<Option<String>> {
    let Some(proxy) = proxy else {
        return Ok(Some(user.full_name.clone()));
    };
    let recipient = db::query!(
        "SELECT full_name FROM user_rh WHERE id={proxy} AND unit_code={unit} AND is_active=1 AND is_verified=1"
    )
    .select_one()
    .await?;
    let Some(recipient) = recipient else {
        return Ok(None);
    };
    let name: String = recipient.try_get("full_name")?;
    Ok(Some(format!("Titip ke: {name} (oleh {})", user.full_name)))
}

async fn pay_records(
    unit: &str,
    id: Option<i32>,
    name: &str,
    start: &str,
    end: &str,
    paid_by: &str,
) -> laravel::Result<bool> {
    let updated = db::query!(
        r#"UPDATE police_partnership_records
           SET payment_status='paid', paid_at=CURRENT_TIMESTAMP, paid_by={paid_by}
           WHERE unit_code={unit} AND
             (({id}::integer IS NOT NULL AND input_by_user_id={id}::integer)
              OR ({id}::integer IS NULL AND input_by_user_id IS NULL AND input_by_name={name}))
             AND COALESCE(service_at, service_date::timestamp) >= {start}::date
             AND COALESCE(service_at, service_date::timestamp) < ({end}::date + INTERVAL '1 day')
             AND payment_status <> 'paid' RETURNING id"#
    )
    .select()
    .await?;
    Ok(!updated.is_empty())
}

pub async fn user_search(
    Authenticated(user): Authenticated<UserRh>,
    Query(search): Query<PoliceUserSearch>,
    session: Session,
) -> laravel::Result<Json<Vec<PoliceUserOption>>> {
    if !can_manage_police(&user) {
        laravel::abort!(403);
    }
    let keyword = search.q.unwrap_or_default().trim().to_owned();
    if keyword.chars().count() < 2 {
        return Ok(Json(Vec::new()));
    }
    let unit_code = unit_scope::selected_in_session(&user, search.unit.as_deref(), &session, false)
        .await?
        .0;
    let rows = db::query!(
        r#"SELECT id, full_name, role FROM user_rh
           WHERE unit_code = {unit_code} AND is_active = 1
             AND full_name ILIKE ('%' || {keyword} || '%')
           ORDER BY full_name LIMIT 10"#
    )
    .select()
    .await?;
    let users = rows
        .into_iter()
        .map(|row| {
            Ok(PoliceUserOption {
                id: row.try_get("id")?,
                full_name: row.try_get("full_name")?,
                role: row.try_get("role")?,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;
    Ok(Json(users))
}

async fn period_bounds(range: &str, from: &str, to: &str) -> laravel::Result<(String, String)> {
    let row = db::query!(
        r#"WITH dates AS (
             SELECT (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date AS today
           ), bounds AS (
             SELECT CASE {range}
               WHEN 'custom' THEN NULLIF({from},'')::date
               WHEN 'today' THEN today WHEN 'yesterday' THEN today-1 WHEN 'last7' THEN today-6
               WHEN 'month1' THEN date_trunc('month',today)::date
               ELSE date_trunc('week',today)::date - CASE {range} WHEN 'week1' THEN 21 WHEN 'week2' THEN 14 WHEN 'week3' THEN 7 ELSE 0 END
             END AS start,
             CASE {range}
               WHEN 'custom' THEN NULLIF({to},'')::date
               WHEN 'today' THEN today WHEN 'yesterday' THEN today-1 WHEN 'last7' THEN today
               WHEN 'month1' THEN (date_trunc('month',today) + interval '1 month - 1 day')::date
               ELSE date_trunc('week',today)::date - CASE {range} WHEN 'week1' THEN 15 WHEN 'week2' THEN 8 WHEN 'week3' THEN 1 ELSE -6 END
             END AS finish FROM dates
           ) SELECT to_char(start,'YYYY-MM-DD') AS period_start, to_char(finish,'YYYY-MM-DD') AS period_end FROM bounds"#
    )
    .select_one()
    .await?
    .or_abort(500)?;
    Ok((row.try_get("period_start")?, row.try_get("period_end")?))
}

fn can_manage_police(user: &UserRh) -> bool {
    matches!(
        crate::http::middleware::normalize_role(&user.role).as_str(),
        "probation manager" | "assisten manager" | "lead manager" | "head manager" | "vice director" | "director"
    )
}

fn public_file_url(path: String) -> String {
    if path.starts_with("http://") || path.starts_with("https://") {
        return path;
    }
    let path = path.trim_start_matches('/');
    if path.starts_with("storage/police_badges/") {
        let query = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("path", path)
            .finish();
        return format!("/ajax/secure_file.php?{query}");
    }
    let path = path.strip_prefix("storage/").unwrap_or(path);
    format!("/storage/{path}")
}

fn is_legacy_badge_path(path: Option<&str>) -> bool {
    path.is_some_and(|path| path.trim_start_matches('/').starts_with("storage/police_badges/"))
}

fn compress_badge_image(bytes: &[u8]) -> Result<Vec<u8>, image::ImageError> {
    let mut image = image::load_from_memory(bytes)?;
    if image.width() > 1600 || image.height() > 1600 {
        image = image.resize(1600, 1600, FilterType::Lanczos3);
    }
    let mut output = Vec::new();
    for quality in (65..=85).rev().step_by(5) {
        output.clear();
        JpegEncoder::new_with_quality(&mut output, quality).encode_image(&image)?;
        if output.len() <= 300 * 1024 || quality == 65 {
            break;
        }
    }
    Ok(output)
}

fn local_datetime_value() -> String {
    laravel::now()
        .in_tz("Asia/Jakarta")
        .map(|time| time.format("%Y-%m-%dT%H:%M").to_string())
        .unwrap_or_default()
}

fn is_valid_datetime_local(value: &str) -> bool {
    let Some((date, time)) = value.split_once('T') else {
        return false;
    };
    let mut date_parts = date.split('-');
    let (Some(year), Some(month), Some(day)) = (date_parts.next(), date_parts.next(), date_parts.next()) else {
        return false;
    };
    if date_parts.next().is_some() {
        return false;
    }
    let (Ok(year), Ok(month), Ok(day)) = (year.parse::<i32>(), month.parse::<u32>(), day.parse::<u32>()) else {
        return false;
    };
    let leap_year = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap_year => 29,
        2 => 28,
        _ => return false,
    };
    let mut time_parts = time.split(':');
    let (Some(hour), Some(minute)) = (time_parts.next(), time_parts.next()) else {
        return false;
    };
    if time_parts.next().is_some() {
        return false;
    }
    let (Ok(hour), Ok(minute)) = (hour.parse::<u32>(), minute.parse::<u32>()) else {
        return false;
    };
    (1..=9999).contains(&year) && (1..=12).contains(&month) && (1..=max_day).contains(&day) && hour < 24 && minute < 60
}

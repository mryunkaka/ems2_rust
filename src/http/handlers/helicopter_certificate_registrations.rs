use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde::Serialize;

use crate::models::UserRh;

#[derive(Serialize)]
struct RegistrationWindow {
    starts_epoch: i64,
    ends_epoch: i64,
    id: i32,
    starts_at: String,
    ends_at: String,
    max_slots: i32,
    min_position: Option<String>,
    registrations_count: i64,
    is_open: bool,
    is_latest: bool,
}

#[derive(Serialize)]
struct RegistrationEntry {
    id: i32,
    status: String,
    registered_at: Option<String>,
    cancellation_reason: Option<String>,
    window_starts_at: Option<String>,
    window_ends_at: Option<String>,
}

#[derive(Serialize)]
struct RegistrationPeriod {
    id: i32,
    label: String,
}

#[derive(Serialize)]
struct ApplicantRow {
    id: i32,
    full_name: String,
    position: String,
    division: String,
    registered_at: Option<String>,
    status: String,
    can_cancel: bool,
}

#[derive(Serialize)]
struct CancellationRow {
    full_name: String,
    position: String,
    division: String,
    registered_at: Option<String>,
    cancelled_at: Option<String>,
    reason: Option<String>,
}

#[laravel::query]
pub struct RegistrationPeriodFilters {
    #[validate(min_value(1))]
    period: Option<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct RegisterForHelicopterCertificate {
    #[validate(required, one_of("register"))]
    action: String,
    period_id: Option<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct CancelHelicopterCertificateRegistration {
    #[validate(required, min_length(1), max_length(500))]
    cancellation_reason: String,
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<RegistrationPeriodFilters>,
) -> laravel::Result<Page> {
    let user_id = user.id as i32;
    let profile = db::query!(
        r#"SELECT full_name, position, division, unit_code, is_active
           FROM user_rh WHERE id = {user_id}"#
    )
    .select_one()
    .await?
    .or_abort(404)?;
    let full_name: String = profile.try_get("full_name")?;
    let position: Option<String> = profile.try_get("position")?;
    let division: Option<String> = profile.try_get("division")?;
    let unit_code: Option<String> = profile.try_get("unit_code")?;
    let is_active: i16 = profile.try_get("is_active")?;

    let periods = db::query!(
        r#"SELECT id, 'Registration ' || ROW_NUMBER() OVER (ORDER BY id)::text AS label
           FROM sertifikat_heli_settings ORDER BY id"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| {
        Ok(RegistrationPeriod {
            id: row.try_get("id")?,
            label: row.try_get("label")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let selected_period_id = filters
        .period
        .filter(|id| periods.iter().any(|period| period.id == *id))
        .or_else(|| periods.last().map(|period| period.id));

    let window_row = if let Some(period_id) = selected_period_id {
        db::query!(
            r#"SELECT settings.id,
                      EXTRACT(EPOCH FROM settings.start_datetime AT TIME ZONE 'Asia/Jakarta')::bigint AS starts_epoch,
                      EXTRACT(EPOCH FROM settings.end_datetime AT TIME ZONE 'Asia/Jakarta')::bigint AS ends_epoch,
                      TO_CHAR(settings.start_datetime, 'DD Mon YYYY HH24:MI') AS starts_at,
                      TO_CHAR(settings.end_datetime, 'DD Mon YYYY HH24:MI') AS ends_at,
                      settings.max_slots, settings.min_jabatan,
                      (SELECT COUNT(*)::bigint FROM sertifikat_heli_registrations registrations
                       WHERE registrations.settings_id = settings.id
                         AND registrations.status = 'registered') AS registrations_count,
                      (settings.start_datetime <= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')
                       AND settings.end_datetime >= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')) AS is_open,
                      settings.id = (SELECT MAX(id) FROM sertifikat_heli_settings) AS is_latest
               FROM sertifikat_heli_settings settings WHERE settings.id = {period_id}"#
        )
        .select_one()
        .await?
    } else {
        None
    };

    let window = match window_row {
        Some(row) => Some(RegistrationWindow {
            id: row.try_get("id")?,
            starts_epoch: row.try_get("starts_epoch")?,
            ends_epoch: row.try_get("ends_epoch")?,
            starts_at: row.try_get("starts_at")?,
            ends_at: row.try_get("ends_at")?,
            max_slots: row.try_get("max_slots")?,
            min_position: row.try_get("min_jabatan")?,
            registrations_count: row.try_get("registrations_count")?,
            is_open: row.try_get("is_open")?,
            is_latest: row.try_get("is_latest")?,
        }),
        None => None,
    };

    let registration_row = if let Some(window) = &window {
        db::query!(
            r#"SELECT registrations.id, COALESCE(registrations.status, 'registered') AS status,
                      TO_CHAR(registrations.registered_at AT TIME ZONE 'Asia/Jakarta', 'DD Mon YYYY HH24:MI') AS registered_at,
                      registrations.cancellation_reason,
                      TO_CHAR(settings.start_datetime, 'DD Mon YYYY HH24:MI') AS window_starts_at,
                      TO_CHAR(settings.end_datetime, 'DD Mon YYYY HH24:MI') AS window_ends_at
               FROM sertifikat_heli_registrations registrations
               LEFT JOIN sertifikat_heli_settings settings ON settings.id = registrations.settings_id
               WHERE registrations.user_id = {user_id} AND registrations.settings_id = {window.id}
               ORDER BY (registrations.status = 'registered') DESC, registrations.registered_at DESC NULLS LAST, registrations.id DESC
               LIMIT 1"#
        )
        .select_one()
        .await?
    } else {
        db::query!(
            r#"SELECT registrations.id, COALESCE(registrations.status, 'registered') AS status,
                      TO_CHAR(registrations.registered_at AT TIME ZONE 'Asia/Jakarta', 'DD Mon YYYY HH24:MI') AS registered_at,
                      registrations.cancellation_reason,
                      TO_CHAR(settings.start_datetime, 'DD Mon YYYY HH24:MI') AS window_starts_at,
                      TO_CHAR(settings.end_datetime, 'DD Mon YYYY HH24:MI') AS window_ends_at
               FROM sertifikat_heli_registrations registrations
               LEFT JOIN sertifikat_heli_settings settings ON settings.id = registrations.settings_id
               WHERE registrations.user_id = {user_id}
               ORDER BY registrations.registered_at DESC NULLS LAST, registrations.id DESC
               LIMIT 1"#
        )
        .select_one()
        .await?
    };
    let registration = match registration_row {
        Some(row) => Some(RegistrationEntry {
            id: row.try_get("id")?,
            status: row.try_get("status")?,
            registered_at: row.try_get("registered_at")?,
            cancellation_reason: row.try_get("cancellation_reason")?,
            window_starts_at: row.try_get("window_starts_at")?,
            window_ends_at: row.try_get("window_ends_at")?,
        }),
        None => None,
    };

    let applicants = if let Some(window) = &window {
        db::query!(
            r#"SELECT id, user_name AS full_name, user_jabatan AS position,
                      COALESCE(NULLIF(user_division, ''), '—') AS division,
                      TO_CHAR(registered_at AT TIME ZONE 'Asia/Jakarta', 'DD Mon YYYY HH24:MI') AS registered_at,
                      COALESCE(status, 'registered') AS status,
                      (user_id = {user_id} AND COALESCE(status, 'registered') = 'registered') AS can_cancel
               FROM sertifikat_heli_registrations
               WHERE settings_id = {window.id} AND COALESCE(status, 'registered') <> 'cancelled'
               ORDER BY registered_at ASC NULLS LAST, id ASC"#
        )
        .select()
        .await?
        .into_iter()
        .map(|row| {
            Ok(ApplicantRow {
                id: row.try_get("id")?,
                full_name: row.try_get("full_name")?,
                position: row.try_get("position")?,
                division: row.try_get("division")?,
                registered_at: row.try_get("registered_at")?,
                status: row.try_get("status")?,
                can_cancel: row.try_get("can_cancel")?,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?
    } else {
        Vec::new()
    };

    let cancellations = if let Some(window) = &window {
        db::query!(
            r#"SELECT user_name AS full_name, user_jabatan AS position,
                      COALESCE(NULLIF(user_division, ''), '—') AS division,
                      TO_CHAR(registered_at AT TIME ZONE 'Asia/Jakarta', 'DD Mon YYYY HH24:MI') AS registered_at,
                      TO_CHAR(cancelled_at, 'DD Mon YYYY HH24:MI') AS cancelled_at,
                      cancellation_reason AS reason
               FROM sertifikat_heli_registrations
               WHERE settings_id = {window.id} AND status = 'cancelled'
               ORDER BY cancelled_at DESC NULLS LAST, id DESC"#
        )
        .select()
        .await?
        .into_iter()
        .map(|row| {
            Ok(CancellationRow {
                full_name: row.try_get("full_name")?,
                position: row.try_get("position")?,
                division: row.try_get("division")?,
                registered_at: row.try_get("registered_at")?,
                cancelled_at: row.try_get("cancelled_at")?,
                reason: row.try_get("reason")?,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?
    } else {
        Vec::new()
    };

    let is_eligible = is_active == 1
        && position.as_deref().is_some_and(|position| {
            is_eligible_for(position, window.as_ref().and_then(|item| item.min_position.as_deref()))
        });
    let has_active_registration = registration.as_ref().is_some_and(|item| item.status == "registered");
    let can_register = window.as_ref().is_some_and(|item| {
        item.is_latest
            && item.is_open
            && item.registrations_count < i64::from(item.max_slots)
            && is_eligible
            && !has_active_registration
    });

    Ok(inertia::render(
        "HelicopterCertificateRegistration",
        props! {
            full_name => full_name,
            position => position.unwrap_or_else(|| "Unassigned".to_owned()),
            division => division.unwrap_or_else(|| "—".to_owned()),
            unit_code => unit_code.unwrap_or_else(|| "roxwood".to_owned()),
            window => window,
            registration => registration,
            periods => periods,
            selected_period_id => selected_period_id,
            applicants => applicants,
            cancellations => cancellations,
            is_eligible => is_eligible,
            can_register => can_register,
        },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<RegisterForHelicopterCertificate>,
) -> laravel::Result<Redirect> {
    let _ = form.action;
    register(&user, form.period_id).await
}

async fn register(user: &UserRh, requested_period: Option<i32>) -> laravel::Result<Redirect> {
    let user_id = user.id as i32;
    let profile = db::query!(r#"SELECT full_name, position, division, is_active FROM user_rh WHERE id = {user_id}"#)
        .select_one()
        .await?
        .or_abort(404)?;
    let full_name: String = profile.try_get("full_name")?;
    let position: Option<String> = profile.try_get("position")?;
    let division: Option<String> = profile.try_get("division")?;
    let is_active: i16 = profile.try_get("is_active")?;

    db::transaction(async |tx| {
        let setting = db::query!(
            tx,
            r#"SELECT id, max_slots, min_jabatan,
                      (start_datetime <= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')
                       AND end_datetime >= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')) AS is_open
               FROM sertifikat_heli_settings ORDER BY id DESC LIMIT 1 FOR UPDATE"#
        )
        .select_one()
        .await?
        .or_abort(404)?;
        let settings_id: i32 = setting.try_get("id")?;
        if requested_period.is_some_and(|id| id != settings_id) {
            invalid!(action => "The registration period has changed. Refresh the page before registering.");
        }
        if !setting.try_get::<bool>("is_open")? {
            invalid!(action => "Registration for the latest period is closed.");
        }
        let max_slots: i32 = setting.try_get("max_slots")?;
        let min_position: Option<String> = setting.try_get("min_jabatan")?;

        if is_active != 1
            || !position
                .as_deref()
                .is_some_and(|position| is_eligible_for(position, min_position.as_deref()))
        {
            invalid!(action => "Your account does not meet the requirements for this registration.");
        }

        let existing = db::query!(
            tx,
            r#"SELECT id FROM sertifikat_heli_registrations
               WHERE settings_id = {settings_id} AND user_id = {user_id}
                 AND status = 'registered'
               LIMIT 1"#
        )
        .select_one()
        .await?;
        if existing.is_some() {
            invalid!(action => "You already have a registration for this session.");
        }

        let count_row = db::query!(
            tx,
            r#"SELECT COUNT(*)::bigint AS registrations_count
               FROM sertifikat_heli_registrations
               WHERE settings_id = {settings_id} AND status = 'registered'"#
        )
        .select_one()
        .await?
        .or_abort(500)?;
        let registrations_count: i64 = count_row.try_get("registrations_count")?;
        if registrations_count >= i64::from(max_slots) {
            invalid!(action => "All registration slots for this session have been filled.");
        }

        db::query!(
            tx,
            r#"INSERT INTO sertifikat_heli_registrations
                   (user_id, settings_id, user_name, user_jabatan, user_division, registered_at, status)
               VALUES ({user_id}, {settings_id}, {full_name}, {position}, {division}, CURRENT_TIMESTAMP, 'registered')"#
        )
        .statement()
        .await?;

        Ok(())
    })
    .await?;

    Ok(Redirect::to("/dashboard/heli-certificate-registration")
        .with("status", "Your helicopter certificate registration has been submitted."))
}

pub async fn cancel(
    Authenticated(user): Authenticated<UserRh>,
    Params(registration_id): Params<i32>,
    Valid(form): Valid<CancelHelicopterCertificateRegistration>,
) -> laravel::Result<Redirect> {
    cancel_registration(&user, registration_id, form.cancellation_reason).await
}

async fn cancel_registration(
    user: &UserRh,
    registration_id: i32,
    cancellation_reason: String,
) -> laravel::Result<Redirect> {
    let user_id = user.id as i32;
    let cancellation_reason = cancellation_reason.trim().to_owned();
    if cancellation_reason.is_empty() || cancellation_reason.len() > 500 {
        invalid!(cancellation_reason => "Alasan pembatalan wajib diisi, maksimal 500 byte.");
    }
    let cancelled = db::query!(
        r#"UPDATE sertifikat_heli_registrations
           SET status = 'cancelled', cancellation_reason = {cancellation_reason},
               cancelled_at = CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
           WHERE id = {registration_id} AND user_id = {user_id} AND status = 'registered'
           RETURNING id, settings_id"#
    )
    .select_one()
    .await?;
    let Some(cancelled) = cancelled else {
        invalid!(cancellation_reason => "This registration cannot be cancelled.");
    };
    let period: Option<i32> = cancelled.try_get("settings_id")?;
    let destination = match period {
        Some(id) => format!("/dashboard/heli-certificate-registration?period={id}"),
        None => "/dashboard/heli-certificate-registration".to_owned(),
    };

    Ok(Redirect::to(destination).with("status", "Your registration has been cancelled."))
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyHeliAction {
    #[validate(required, one_of("register", "cancel_registration", "save_settings"))]
    action: String,
    registration_id: Option<i32>,
    cancellation_reason: Option<String>,
    start_datetime: Option<String>,
    end_datetime: Option<String>,
    max_slots: Option<i32>,
    min_jabatan: Option<String>,
}

pub async fn legacy(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyHeliAction>,
) -> laravel::Result<Redirect> {
    match form.action.as_str() {
        "register" => register(&user, None).await,
        "cancel_registration" => {
            let id = form.registration_id.filter(|id| *id > 0);
            let reason = form.cancellation_reason.unwrap_or_default().trim().to_owned();
            if id.is_none() || reason.is_empty() || reason.len() > 500 {
                invalid!(cancellation_reason => "Alasan pembatalan wajib diisi, maksimal 500 karakter.");
            }
            cancel_registration(&user, id.unwrap(), reason).await
        }
        "save_settings" => {
            let user_id = user.id as i32;
            let division: Option<String> = db::query!("SELECT division FROM user_rh WHERE id={user_id}")
                .select_one()
                .await?
                .or_abort(403)?
                .try_get("division")?;
            if crate::http::middleware::normalize_division(&division.unwrap_or_default()) != "general affair" {
                laravel::abort!(403);
            }
            let settings = crate::http::handlers::heli_certificates::CertificateSettings {
                starts_at: normalize_legacy_datetime(form.start_datetime.as_deref().unwrap_or_default()),
                ends_at: normalize_legacy_datetime(form.end_datetime.as_deref().unwrap_or_default()),
                max_slots: form.max_slots.unwrap_or(10),
                min_position: form.min_jabatan,
            };
            if !(1..=100).contains(&settings.max_slots) {
                invalid!(max_slots => "Jumlah slot harus antara 1 dan 100.");
            }
            if !matches!(
                settings.min_position.as_deref().unwrap_or_default(),
                "" | "trainee" | "paramedic" | "co_asst" | "general_practitioner" | "specialist"
            ) {
                invalid!(min_jabatan => "Jabatan minimum tidak valid.");
            }
            crate::http::handlers::heli_certificates::save_settings(settings).await
        }
        _ => laravel::abort!(422),
    }
}

fn normalize_legacy_datetime(value: &str) -> String {
    let value = value.trim().replace(' ', "T");
    if value.len() == 19 && value.as_bytes().get(16) == Some(&b':') {
        value[..16].to_owned()
    } else {
        value
    }
}

fn is_eligible_for(position: &str, minimum_position: Option<&str>) -> bool {
    let Some(minimum_position) = minimum_position else {
        return true;
    };

    match (position_level(position), position_level(minimum_position)) {
        (Some(position_level), Some(minimum_level)) => position_level >= minimum_level,
        _ => false,
    }
}

fn position_level(position: &str) -> Option<u8> {
    match position {
        "trainee" => Some(0),
        "paramedic" => Some(1),
        "co_asst" => Some(2),
        "general_practitioner" => Some(3),
        "specialist" => Some(4),
        _ => None,
    }
}

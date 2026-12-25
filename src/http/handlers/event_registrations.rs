use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{OrAbort, Query, Redirect, Valid};
use laravel::validation::invalid;
use serde::Serialize;

use crate::models::UserRh;

#[laravel::query]
pub struct EventQuery {
    #[validate(min_value(1))]
    id: Option<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct RegistrationInput {
    #[validate(min_value(1))]
    event_id: i32,
    #[validate(required, one_of("register", "cancel"))]
    action: String,
    #[validate(max_length(1000))]
    reason: Option<String>,
}

#[derive(Serialize)]
struct EventOption {
    id: i32,
    name: String,
    date: String,
    location: Option<String>,
    description: Option<String>,
}

#[derive(Serialize)]
struct RegistrationStatus {
    total: i64,
    male: i64,
    female: i64,
    registered: bool,
    last_action: Option<String>,
    last_reason: Option<String>,
    last_at: Option<String>,
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<EventQuery>,
) -> laravel::Result<Page> {
    let events = db::query!(
        r#"SELECT id,nama_event,tanggal_event::text AS date,lokasi,keterangan
        FROM events WHERE is_active=1 ORDER BY tanggal_event,id"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| -> laravel::Result<EventOption> {
        Ok(EventOption {
            id: row.try_get("id")?,
            name: row.try_get("nama_event")?,
            date: row.try_get("date")?,
            location: row.try_get("lokasi")?,
            description: row.try_get("keterangan")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let selected = query
        .id
        .and_then(|id| events.iter().find(|event| event.id == id))
        .or_else(|| if query.id.is_none() { events.first() } else { None })
        .map(|event| event.id);
    let status = if let Some(event_id) = selected {
        let user_id = user.id as i32;
        let counts = db::query!(
            r#"SELECT COUNT(p.id)::bigint AS total,
            COUNT(p.id) FILTER (WHERE u.jenis_kelamin='Laki-laki')::bigint AS male,
            COUNT(p.id) FILTER (WHERE u.jenis_kelamin='Perempuan')::bigint AS female,
            COALESCE(BOOL_OR(p.user_id={user_id}),false) AS registered
            FROM event_participants p LEFT JOIN user_rh u ON u.id=p.user_id WHERE p.event_id={event_id}"#
        )
        .select_one()
        .await?
        .or_abort(500)?;
        let history = db::query!(
            r#"SELECT action,reason,TO_CHAR(created_at AT TIME ZONE 'Asia/Jakarta','YYYY-MM-DD HH24:MI') AS at
            FROM event_registration_history WHERE event_id={event_id} AND user_id={user_id}
            ORDER BY id DESC LIMIT 1"#
        )
        .select_one()
        .await?;
        let (last_action, last_reason, last_at) = if let Some(row) = history {
            (Some(row.try_get("action")?), row.try_get("reason")?, row.try_get("at")?)
        } else {
            (None, None, None)
        };
        Some(RegistrationStatus {
            total: counts.try_get("total")?,
            male: counts.try_get("male")?,
            female: counts.try_get("female")?,
            registered: counts.try_get("registered")?,
            last_action,
            last_reason,
            last_at,
        })
    } else {
        None
    };
    Ok(inertia::render(
        "EventRegistration",
        props! { events, selected, registration => status },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<RegistrationInput>,
) -> laravel::Result<Redirect> {
    let user_id = user.id as i32;
    let event_id = form.event_id;
    let reason = form
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let registering_again = db::transaction(async |tx| {
        let lock = format!("event-registration:{event_id}:{user_id}");
        db::query!(tx, "SELECT pg_advisory_xact_lock(hashtextextended({lock},0))").statement().await?;
        let event = db::query!(tx, "SELECT id FROM events WHERE id={event_id} AND is_active=1 FOR SHARE").select_one().await?;
        if event.is_none() { invalid!(event_id => "Event tidak ditemukan atau sudah tidak aktif."); }
        let participant = db::query!(tx, "SELECT id FROM event_participants WHERE event_id={event_id} AND user_id={user_id}")
            .select_one().await?;
        let last = db::query!(tx, "SELECT action FROM event_registration_history WHERE event_id={event_id} AND user_id={user_id} ORDER BY id DESC LIMIT 1")
            .select_one().await?.map(|row| row.try_get::<String>("action")).transpose()?;
        let again = last.as_deref() == Some("cancelled");
        if form.action == "register" {
            if participant.is_some() { invalid!(action => "Anda sudah terdaftar pada event ini."); }
            if again && reason.is_none() { invalid!(reason => "Alasan daftar ulang wajib diisi."); }
            db::query!(tx, "INSERT INTO event_participants (event_id,user_id) VALUES ({event_id},{user_id})").statement().await?;
            let history_reason = if again { reason.clone() } else { None };
            db::query!(tx, "INSERT INTO event_registration_history (event_id,user_id,action,reason) VALUES ({event_id},{user_id},'registered',{history_reason})").statement().await?;
        } else {
            if participant.is_none() { invalid!(action => "Anda belum terdaftar pada event ini."); }
            if reason.is_none() { invalid!(reason => "Alasan pembatalan wajib diisi."); }
            db::query!(tx, "DELETE FROM event_participants WHERE event_id={event_id} AND user_id={user_id}").statement().await?;
            db::query!(tx, r#"DELETE FROM event_group_members gm USING event_groups eg
                WHERE gm.event_group_id=eg.id AND eg.event_id={event_id} AND gm.user_id={user_id}"#).statement().await?;
            db::query!(tx, "INSERT INTO event_registration_history (event_id,user_id,action,reason) VALUES ({event_id},{user_id},'cancelled',{reason})").statement().await?;
        }
        Ok(again)
    }).await?;
    let message = if form.action == "register" && registering_again {
        "Pendaftaran ulang event berhasil."
    } else if form.action == "register" {
        "Pendaftaran event berhasil."
    } else {
        "Pendaftaran event dibatalkan."
    };
    Ok(Redirect::to(&format!("/dashboard/event-registration?id={event_id}")).with("status", message))
}

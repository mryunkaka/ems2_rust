use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Params, Query, Redirect, Valid};
use laravel::validation::invalid;
use serde::Serialize;

use crate::http::middleware::{normalize_division, normalize_role};
use crate::models::UserRh;

async fn can_manage(user: &UserRh, participants: bool) -> laravel::Result<bool> {
    if user.role.eq_ignore_ascii_case("staff") {
        return Ok(false);
    }
    if user.is_programmer_roxwood() {
        return Ok(true);
    }
    let row = db::query!(
        "SELECT division,position,coalesce(can_view_all_units,0) AS all_units FROM user_rh WHERE id={user.id}::bigint"
    )
    .select_one()
    .await?
    .expect("authenticated user");
    let division = normalize_division(&row.try_get::<Option<String>>("division")?.unwrap_or_default());
    let role = normalize_role(&user.role);
    if !participants && division == "human resource" && role == "interviewer & trainer" {
        return Ok(false);
    }
    if !participants && division == "medis" {
        return Ok(false);
    }
    Ok(true)
}

#[derive(Serialize)]
struct Event {
    id: i32,
    name: String,
    date: String,
    location: Option<String>,
    description: Option<String>,
    active: bool,
    participants: i64,
}

#[derive(Serialize)]
struct Participant {
    name: String,
    position: Option<String>,
    batch: Option<i32>,
    gender: Option<String>,
    citizen_id: Option<String>,
    phone: Option<String>,
    registered: Option<String>,
    reason: Option<String>,
}

#[derive(Serialize)]
struct CancelledParticipant {
    name: String,
    position: Option<String>,
    batch: Option<i32>,
    cancelled: String,
    reason: Option<String>,
}

#[derive(Serialize)]
struct GroupMember {
    name: String,
    position: Option<String>,
    gender: Option<String>,
    batch: Option<i32>,
}

#[derive(Serialize)]
struct Group {
    id: i32,
    name: String,
    members: Vec<GroupMember>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct GroupInput {
    #[validate(min_value(2))]
    size: i32,
    #[validate(min_value(0), max_value(10))]
    male: i32,
    #[validate(min_value(0), max_value(10))]
    female: i32,
    replace: bool,
}

#[laravel::query]
pub struct LegacyParticipantsQuery {
    event_id: Option<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyGroupInput {
    #[validate(min_value(2))]
    group_size: i32,
    #[validate(min_value(0), max_value(10))]
    male_count: i32,
    #[validate(min_value(0), max_value(10))]
    female_count: i32,
}

#[laravel::input]
#[validate(authenticated)]
pub struct EventInput {
    #[validate(required, max_length(200))]
    name: String,
    #[validate(required)]
    date: String,
    #[validate(max_length(500))]
    location: Option<String>,
    #[validate(max_length(5000))]
    description: Option<String>,
    active: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyEventInput {
    event_id: Option<String>,
    #[validate(required, max_length(200))]
    nama_event: String,
    tanggal_event: String,
    #[validate(max_length(500))]
    lokasi: Option<String>,
    #[validate(max_length(5000))]
    keterangan: Option<String>,
    is_active: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyEventDeletion {
    event_id: String,
}

pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    if !can_manage(&user, false).await? {
        laravel::abort!(403);
    }
    let events = db::query!(
        r#"SELECT e.id, e.nama_event, e.tanggal_event::text AS date, e.lokasi,
        e.keterangan, COALESCE(e.is_active,0) <> 0 AS active,
        (SELECT COUNT(*) FROM event_participants p WHERE p.event_id = e.id) AS participants
        FROM events e ORDER BY e.created_at DESC NULLS LAST, e.id DESC"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Event> {
        Ok(Event {
            id: r.try_get("id")?,
            name: r.try_get("nama_event")?,
            date: r.try_get("date")?,
            location: r.try_get("lokasi")?,
            description: r.try_get("keterangan")?,
            active: r.try_get("active")?,
            participants: r.try_get("participants")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    Ok(inertia::render("EventManagement", props! { events }))
}

pub async fn participants(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
) -> laravel::Result<Page> {
    if !can_manage(&user, true).await? {
        laravel::abort!(403);
    }
    let event = db::query!("SELECT nama_event FROM events WHERE id = {id}")
        .select_one()
        .await?;
    let Some(event) = event else {
        laravel::abort!(404);
    };
    let name: String = event.try_get("nama_event")?;
    let participants = db::query!(
        r#"SELECT u.full_name, u.position, u.batch, u.jenis_kelamin, u.citizen_id,
        u.no_hp_ic, TO_CHAR(p.registered_at AT TIME ZONE 'Asia/Jakarta','YYYY-MM-DD HH24:MI') AS registered,
        (SELECT h.reason FROM event_registration_history h WHERE h.event_id = p.event_id
          AND h.user_id = p.user_id AND h.action='registered' ORDER BY h.id DESC LIMIT 1) AS reason
        FROM event_participants p JOIN user_rh u ON u.id = p.user_id
        WHERE p.event_id = {id} ORDER BY p.registered_at, u.full_name"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Participant> {
        Ok(Participant {
            name: r.try_get("full_name")?,
            position: r.try_get("position")?,
            batch: r.try_get("batch")?,
            gender: r.try_get("jenis_kelamin")?,
            citizen_id: r.try_get("citizen_id")?,
            phone: r.try_get("no_hp_ic")?,
            registered: r.try_get("registered")?,
            reason: r.try_get("reason")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let cancelled = db::query!(
        r#"SELECT u.full_name,u.position,u.batch,h.reason,
        to_char(h.created_at AT TIME ZONE 'Asia/Jakarta','YYYY-MM-DD HH24:MI') AS cancelled
        FROM event_registration_history h JOIN user_rh u ON u.id=h.user_id
        WHERE h.event_id={id} AND h.action='cancelled'
          AND h.id=(SELECT max(latest.id) FROM event_registration_history latest
                    WHERE latest.event_id=h.event_id AND latest.user_id=h.user_id)
          AND NOT EXISTS(SELECT 1 FROM event_participants p WHERE p.event_id=h.event_id AND p.user_id=h.user_id)
        ORDER BY h.created_at DESC,h.id DESC"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<CancelledParticipant> {
        Ok(CancelledParticipant {
            name: r.try_get("full_name")?,
            position: r.try_get("position")?,
            batch: r.try_get("batch")?,
            cancelled: r.try_get("cancelled")?,
            reason: r.try_get("reason")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let mut groups = db::query!("SELECT id, group_name FROM event_groups WHERE event_id = {id} ORDER BY id")
        .select()
        .await?
        .into_iter()
        .map(|r| -> laravel::Result<Group> {
            Ok(Group {
                id: r.try_get("id")?,
                name: r.try_get("group_name")?,
                members: Vec::new(),
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;
    let members = db::query!(
        r#"SELECT m.event_group_id, u.full_name, u.position, u.jenis_kelamin, u.batch
        FROM event_group_members m JOIN event_groups g ON g.id = m.event_group_id
        JOIN user_rh u ON u.id = m.user_id WHERE g.event_id = {id} ORDER BY u.full_name"#
    )
    .select()
    .await?;
    for member in members {
        let group_id: i32 = member.try_get("event_group_id")?;
        if let Some(group) = groups.iter_mut().find(|g| g.id == group_id) {
            group.members.push(GroupMember {
                name: member.try_get("full_name")?,
                position: member.try_get("position")?,
                gender: member.try_get("jenis_kelamin")?,
                batch: member.try_get("batch")?,
            });
        }
    }
    Ok(inertia::render(
        "EventParticipants",
        props! { id, name, participants, cancelled, groups },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<EventInput>,
) -> laravel::Result<Redirect> {
    save_event(&user, None, form).await
}

pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    Valid(form): Valid<EventInput>,
) -> laravel::Result<Redirect> {
    save_event(&user, Some(id), form).await
}

pub async fn legacy_save(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyEventInput>,
) -> laravel::Result<Redirect> {
    let id = match form.event_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(value) => match value.parse::<i32>() {
            Ok(id) if id > 0 => Some(id),
            _ => {
                laravel::abort!(400);
            }
        },
        None => None,
    };
    save_event(
        &user,
        id,
        EventInput {
            name: form.nama_event.trim().to_owned(),
            date: form.tanggal_event,
            location: form.lokasi,
            description: form.keterangan,
            active: form.is_active.is_some(),
        },
    )
    .await
}

async fn save_event(user: &UserRh, id: Option<i32>, form: EventInput) -> laravel::Result<Redirect> {
    if !can_manage(user, false).await? {
        laravel::abort!(403);
    }
    validate_date(&form.date)?;
    let Some(id) = id else {
        db::query!(
            r#"INSERT INTO events (nama_event,tanggal_event,lokasi,keterangan,is_active)
            VALUES ({form.name},{form.date}::date,{form.location},{form.description},
                CASE WHEN {form.active} THEN 1 ELSE 0 END)"#
        )
        .statement()
        .await?;
        return Ok(Redirect::to("/dashboard/events").with("status", "Event berhasil ditambahkan."));
    };
    let row = db::query!(
        r#"UPDATE events SET nama_event = {form.name}, tanggal_event = {form.date}::date,
        lokasi = {form.location}, keterangan = {form.description}, is_active = CASE WHEN {form.active} THEN 1 ELSE 0 END
        WHERE id = {id} RETURNING id"#
    )
    .select_one()
    .await?;
    if row.is_none() {
        laravel::abort!(404);
    }
    Ok(Redirect::to("/dashboard/events").with("status", "Event berhasil diperbarui."))
}

pub async fn destroy(Authenticated(user): Authenticated<UserRh>, Params(id): Params<i32>) -> laravel::Result<Redirect> {
    delete_event(&user, id).await
}

pub async fn legacy_delete(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyEventDeletion>,
) -> laravel::Result<Redirect> {
    let id = match form.event_id.trim().parse::<i32>() {
        Ok(id) if id > 0 => id,
        _ => {
            laravel::abort!(400);
        }
    };
    delete_event(&user, id).await
}

async fn delete_event(user: &UserRh, id: i32) -> laravel::Result<Redirect> {
    if !can_manage(user, false).await? {
        laravel::abort!(403);
    }
    let removed = db::transaction(async |tx| {
        let row = db::query!(tx, "SELECT id FROM events WHERE id = {id} FOR UPDATE").select_one().await?;
        if row.is_none() { return Ok(false); }
        db::query!(tx, "DELETE FROM event_group_members WHERE event_group_id IN (SELECT id FROM event_groups WHERE event_id = {id})").statement().await?;
        db::query!(tx, "DELETE FROM event_groups WHERE event_id = {id}").statement().await?;
        db::query!(tx, "DELETE FROM event_registration_history WHERE event_id = {id}").statement().await?;
        db::query!(tx, "DELETE FROM event_participants WHERE event_id = {id}").statement().await?;
        db::query!(tx, "DELETE FROM events WHERE id = {id}").statement().await?;
        Ok(true)
    }).await?;
    if !removed {
        laravel::abort!(404);
    }
    Ok(Redirect::to("/dashboard/events").with("status", "Event dan data pesertanya berhasil dihapus."))
}

pub(crate) fn validate_date(date: &str) -> laravel::Result<()> {
    let parts: Vec<_> = date.split('-').collect();
    let valid = parts.len() == 3
        && parts[0].len() == 4
        && parts[1].len() == 2
        && parts[2].len() == 2
        && parts.iter().all(|p| p.bytes().all(|b| b.is_ascii_digit()))
        && match (
            parts[0].parse::<u32>(),
            parts[1].parse::<u32>(),
            parts[2].parse::<u32>(),
        ) {
            (Ok(y), Ok(m), Ok(d)) if y > 0 => {
                let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
                let max = match m {
                    1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
                    4 | 6 | 9 | 11 => 30,
                    2 if leap => 29,
                    2 => 28,
                    _ => 0,
                };
                d > 0 && d <= max
            }
            _ => false,
        };
    if !valid {
        invalid!(date => "Tanggal event tidak valid.");
    }
    Ok(())
}

pub async fn generate_groups(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    Valid(form): Valid<GroupInput>,
) -> laravel::Result<Redirect> {
    generate_event_groups(&user, id, form).await
}

pub async fn legacy_groups(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<LegacyParticipantsQuery>,
    Valid(form): Valid<LegacyGroupInput>,
) -> laravel::Result<Redirect> {
    let Some(id) = query.event_id.filter(|id| *id > 0) else {
        laravel::abort!(400);
    };
    generate_event_groups(
        &user,
        id,
        GroupInput {
            size: form.group_size,
            male: form.male_count,
            female: form.female_count,
            replace: true,
        },
    )
    .await
}

async fn generate_event_groups(user: &UserRh, id: i32, form: GroupInput) -> laravel::Result<Redirect> {
    if !can_manage(user, true).await? {
        laravel::abort!(403);
    }
    if form.male + form.female > form.size {
        invalid!(size => "Jumlah laki-laki dan perempuan melebihi ukuran kelompok.");
    }
    let result = db::transaction(async |tx| {
        let event = db::query!(tx, "SELECT id FROM events WHERE id = {id} FOR UPDATE").select_one().await?;
        if event.is_none() { return Ok(0); }
        let existing = db::query!(tx, "SELECT id FROM event_groups WHERE event_id = {id} LIMIT 1").select_one().await?;
        if existing.is_some() && !form.replace { return Ok(1); }
        let rows = db::query!(tx, r#"SELECT p.user_id, u.jenis_kelamin, u.batch FROM event_participants p
            JOIN user_rh u ON u.id = p.user_id WHERE p.event_id = {id} ORDER BY random()"#).select().await?;
        if rows.is_empty() { return Ok(2); }
        let mut pool = Vec::new();
        for row in rows {
            let user_id: i32 = row.try_get("user_id")?;
            let gender: Option<String> = row.try_get("jenis_kelamin")?;
            let batch: Option<i32> = row.try_get("batch")?;
            let gender = match gender.as_deref() {
                Some("Laki-laki") => 1,
                Some("Perempuan") => 2,
                _ => 0,
            };
            pool.push((user_id, gender, batch));
        }
        let size = form.size as usize;
        let mut groups = Vec::new();
        while !pool.is_empty() {
            let mut group = Vec::new();
            let mut batches = Vec::new();
            for (gender, target) in [(2, form.female), (1, form.male)] {
                for _ in 0..target {
                    let Some(index) = pool.iter().position(|member| member.1 == gender) else { break; };
                    let member = pool.remove(index);
                    group.push(member.0);
                    batches.push(member.2);
                }
            }
            while group.len() < size {
                let Some(index) = pool.iter().position(|member| !batches.contains(&member.2)) else { break; };
                let member = pool.remove(index);
                group.push(member.0);
                batches.push(member.2);
            }
            while group.len() < size && !pool.is_empty() {
                group.push(pool.remove(0).0);
            }
            groups.push(group);
        }
        db::query!(tx, "DELETE FROM event_group_members WHERE event_group_id IN (SELECT id FROM event_groups WHERE event_id = {id})").statement().await?;
        db::query!(tx, "DELETE FROM event_groups WHERE event_id = {id}").statement().await?;
        for (index, members) in groups.into_iter().enumerate() {
            let name = format!("Kelompok {}", index + 1);
            let row = db::query!(tx, "INSERT INTO event_groups (event_id,group_name,locked) VALUES ({id},{name},1) RETURNING id")
                .select_one().await?.expect("inserted group");
            let group_id: i32 = row.try_get("id")?;
            for member in members {
                db::query!(tx, "INSERT INTO event_group_members (event_group_id,user_id) VALUES ({group_id},{member})").statement().await?;
            }
        }
        Ok(3)
    }).await?;
    match result {
        0 => laravel::abort!(404),
        1 => invalid!(replace => "Kelompok sudah ada. Konfirmasi penggantian terlebih dahulu."),
        2 => invalid!(size => "Belum ada peserta event."),
        _ => {}
    }
    Ok(Redirect::to(&format!("/dashboard/events/{id}/participants")).with("status", "Kelompok berhasil dibuat."))
}

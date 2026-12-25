use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{OrAbort, Params, Query, Redirect, Session, Valid};
use laravel::validation::invalid;
use serde::Serialize;

use crate::http::middleware::{normalize_division, normalize_role};
use crate::models::UserRh;

fn can_manage(user: &UserRh) -> bool {
    matches!(
        normalize_role(&user.role).as_str(),
        "probation manager" | "assisten manager" | "lead manager" | "head manager" | "vice director" | "director"
    )
}

const SCOPES: [&str; 11] = [
    "All Divisi",
    "All Divisi Manajemen",
    "Medis",
    "Executive",
    "Secretary",
    "Human Capital",
    "Disciplinary Committee",
    "Human Resource",
    "General Affair",
    "Medical Affair",
    "Forensic",
];

#[derive(Serialize)]
pub struct Announcement {
    id: i32,
    title: String,
    message: String,
    frequency: String,
}
#[derive(Serialize)]
struct Managed {
    id: i32,
    title: String,
    message: String,
    target_type: String,
    scope: Option<String>,
    target_id: Option<i32>,
    target_name: Option<String>,
    frequency: String,
    active: bool,
    creator: Option<String>,
    views: i64,
}
#[derive(Serialize)]
struct UserChoice {
    id: i32,
    name: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct AnnouncementInput {
    #[validate(required, max_length(255))]
    title: String,
    #[validate(required, max_length(10000))]
    message: String,
    #[validate(required, one_of("scope", "user"))]
    target_type: String,
    scope: Option<String>,
    target_id: Option<i32>,
    #[validate(required, one_of("once", "every_login", "every_visit"))]
    frequency: String,
}

pub async fn visible(user: &UserRh, session: &Session, seen: &[i32]) -> laravel::Result<Vec<Announcement>> {
    let id = user.id as i32;
    let (unit, _) = crate::http::unit_scope::selected_in_session(user, None, session, false).await?;
    let rows = db::query!(
        r#"SELECT a.id,a.title,a.message,a.frequency,a.target_type,a.target_scope,a.target_user_id
        FROM announcements a WHERE a.is_active = 1 AND LOWER(a.unit_code) = LOWER({unit})
        AND (a.frequency <> 'once' OR NOT EXISTS
          (SELECT 1 FROM announcement_dismissals d WHERE d.announcement_id = a.id AND d.user_id = {id}))
        ORDER BY a.created_at DESC,a.id DESC"#
    )
    .select()
    .await?;
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let profile_id = user.id as i64;
    let profile = db::query!("SELECT division FROM user_rh WHERE id = {profile_id}")
        .select_one()
        .await?;
    let division = profile
        .as_ref()
        .map(|r| r.try_get::<Option<String>>("division"))
        .transpose()?
        .flatten();
    let mut result = Vec::new();
    for row in rows {
        let key: i32 = row.try_get("id")?;
        let frequency: String = row.try_get("frequency")?;
        let target: String = row.try_get("target_type")?;
        let scope: Option<String> = row.try_get("target_scope")?;
        let target_id: Option<i32> = row.try_get("target_user_id")?;
        let matches = if target == "user" {
            target_id == Some(id)
        } else {
            scope_matches(
                scope.as_deref().unwrap_or_default(),
                division.as_deref().unwrap_or_default(),
            )
        };
        if matches && !(frequency == "every_login" && seen.contains(&key)) {
            result.push(Announcement {
                id: key,
                title: row.try_get("title")?,
                message: row.try_get("message")?,
                frequency,
            });
        }
    }
    Ok(result)
}

pub async fn resolve_for_display(user: &UserRh, session: &Session) -> laravel::Result<Vec<Announcement>> {
    let seen: Vec<i32> = session.get("announcement_seen").unwrap_or_default();
    for item in visible(user, session, &seen).await? {
        let id = item.id;
        if item.frequency == "once" {
            let user_id = user.id as i32;
            let inserted = db::query!(
                r#"INSERT INTO announcement_dismissals (announcement_id,user_id,dismissed_at)
                VALUES ({id},{user_id},CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')
                ON CONFLICT (announcement_id,user_id) DO NOTHING RETURNING id"#
            )
            .select_one()
            .await?;
            if inserted.is_none() {
                continue;
            }
        } else if item.frequency == "every_login" {
            let mut seen = seen.clone();
            seen.push(id);
            session.put("announcement_seen", seen);
        }
        return Ok(vec![item]);
    }
    Ok(Vec::new())
}

#[laravel::query]
pub struct AnnouncementFilters {
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Query(filters): Query<AnnouncementFilters>,
) -> laravel::Result<Page> {
    if !can_manage(&user) {
        laravel::abort!(403);
    }
    let (unit, _) =
        crate::http::unit_scope::selected_in_session(&user, filters.unit.as_deref(), &session, true).await?;
    let announcements = db::query!(
        r#"SELECT a.*, COALESCE(a.created_by_name_snapshot,u.full_name) AS creator,
        COALESCE(a.target_user_name_snapshot,t.full_name) AS target_name,
        (SELECT COUNT(*) FROM announcement_dismissals d WHERE d.announcement_id = a.id) AS views
        FROM announcements a LEFT JOIN user_rh u ON u.id = a.created_by LEFT JOIN user_rh t ON t.id = a.target_user_id
        WHERE LOWER(a.unit_code) = LOWER({unit}) ORDER BY a.created_at DESC,a.id DESC"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Managed> {
        Ok(Managed {
            id: r.try_get("id")?,
            title: r.try_get("title")?,
            message: r.try_get("message")?,
            target_type: r.try_get("target_type")?,
            scope: r.try_get("target_scope")?,
            target_id: r.try_get("target_user_id")?,
            target_name: r.try_get("target_name")?,
            frequency: r.try_get("frequency")?,
            active: r.try_get::<i16>("is_active")? != 0,
            creator: r.try_get("creator")?,
            views: r.try_get("views")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let users = db::query!(
        r#"SELECT id,full_name FROM user_rh WHERE is_active = 1
        AND LOWER(COALESCE(unit_code,'roxwood')) = LOWER({unit}) ORDER BY full_name"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<UserChoice> {
        Ok(UserChoice {
            id: r.try_get("id")?,
            name: r.try_get("full_name")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let can_broadcast = can_broadcast(&user).await?;
    let scopes = SCOPES
        .into_iter()
        .filter(|scope| can_broadcast || !is_broad(scope))
        .collect::<Vec<_>>();
    Ok(inertia::render(
        "Announcements",
        props! { announcements, users, scopes, can_broadcast },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Valid(form): Valid<AnnouncementInput>,
) -> laravel::Result<Redirect> {
    create(&user, &session, form).await
}

async fn create(user: &UserRh, session: &Session, form: AnnouncementInput) -> laravel::Result<Redirect> {
    if !can_manage(user) {
        laravel::abort!(403);
    }
    if form.target_type == "scope" && form.scope.as_deref().is_some_and(is_broad) && !can_broadcast(user).await? {
        laravel::abort!(403);
    }
    if form.target_type == "scope" && !form.scope.as_deref().is_some_and(|s| SCOPES.contains(&s)) {
        invalid!(scope => "Pilih target divisi yang valid.");
    }
    let (unit, _) = crate::http::unit_scope::selected_in_session(user, None, session, false).await?;
    let actor = user.id as i32;
    let target = if form.target_type == "user" {
        form.target_id
    } else {
        None
    };
    let scope = if form.target_type == "scope" { form.scope } else { None };
    db::transaction(async |tx| {
        let row = db::query!(
            tx,
            r#"INSERT INTO announcements (unit_code,title,message,target_type,target_scope,target_user_id,
            target_user_name_snapshot,frequency,is_active,created_by,created_by_name_snapshot,created_at,updated_at)
            SELECT {unit},{form.title},{form.message},{form.target_type},{scope},{target},
              (SELECT full_name FROM user_rh WHERE id = {target}),{form.frequency},1,{actor},{user.full_name},
              CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
            WHERE {form.target_type} = 'scope' OR EXISTS (SELECT 1 FROM user_rh WHERE id = {target}
              AND is_active = 1 AND LOWER(COALESCE(unit_code,'roxwood')) = LOWER({unit})) RETURNING id"#
        ).select_one().await?;
        if row.is_none() {
            invalid!(target_id => "Pengguna tidak tersedia pada unit Anda.");
        }
        let recipients = db::query!(tx, r#"SELECT id,division FROM user_rh
            WHERE is_active=1 AND LOWER(COALESCE(unit_code,'roxwood'))=LOWER({unit})"#)
            .select().await?;
        let inbox_title = format!("Pengumuman: {}", form.title).chars().take(150).collect::<String>();
        for recipient in recipients {
            let id: i32 = recipient.try_get("id")?;
            let division: Option<String> = recipient.try_get("division")?;
            let matches = if form.target_type == "user" {
                target == Some(id)
            } else {
                scope_matches(scope.as_deref().unwrap_or_default(), division.as_deref().unwrap_or_default())
            };
            if matches {
                db::query!(tx, "INSERT INTO user_inbox (user_id,title,message,type,is_read) VALUES ({id},{inbox_title},{form.message},'announcement',0)")
                    .statement().await?;
            }
        }
        Ok(())
    }).await?;
    Ok(Redirect::to("/dashboard/announcements").with("status", "Pengumuman berhasil dibuat."))
}

fn legacy_scope(value: &str) -> String {
    let normalized = value.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    match normalized.as_str() {
        "" | "all" | "all division" | "all divisi" | "semua" | "semua divisi" => "All Divisi".into(),
        "all divisi manajemen" | "all division management" | "semua divisi manajemen" => "All Divisi Manajemen".into(),
        _ => {
            let division = normalize_division(&normalized);
            SCOPES
                .iter()
                .find(|scope| scope.to_lowercase() == division)
                .copied()
                .unwrap_or_default()
                .to_owned()
        }
    }
}

fn is_broad(scope: &str) -> bool {
    matches!(scope, "All Divisi" | "All Divisi Manajemen")
}

async fn can_broadcast(user: &UserRh) -> laravel::Result<bool> {
    if !can_manage(user) {
        return Ok(false);
    }
    let id = user.id as i32;
    let row = db::query!("SELECT division FROM user_rh WHERE id={id}")
        .select_one()
        .await?;
    let division = row
        .map(|r| r.try_get::<Option<String>>("division"))
        .transpose()?
        .flatten()
        .unwrap_or_default();
    Ok(normalize_division(&division) == "executive")
}

fn scope_matches(scope: &str, division: &str) -> bool {
    let division = normalize_division(division);
    let scope = scope.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    match scope.as_str() {
        "" | "all" | "all division" | "all divisi" | "semua" | "semua divisi" => true,
        "all divisi manajemen" | "all division management" | "semua divisi manajemen" => {
            !division.is_empty() && division != "medis"
        }
        scope => {
            let target = normalize_division(scope);
            SCOPES.iter().any(|s| normalize_division(s) == target) && division == target
        }
    }
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyAnnouncement {
    #[validate(required, one_of("create", "quick_broadcast_update", "toggle_active", "delete"))]
    action: String,
    title: Option<String>,
    message: Option<String>,
    target_type: Option<String>,
    target_scope: Option<String>,
    target_user_id: Option<i32>,
    frequency: Option<String>,
    id: Option<i32>,
}

pub async fn legacy(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Valid(form): Valid<LegacyAnnouncement>,
) -> laravel::Result<Redirect> {
    if !can_manage(&user) {
        laravel::abort!(403);
    }
    match form.action.as_str() {
        "create" => {
            let title = form.title.unwrap_or_default().trim().to_owned();
            let message = form.message.unwrap_or_default().trim().to_owned();
            let frequency = form.frequency.unwrap_or_else(|| "once".into());
            let target_type = form.target_type.unwrap_or_else(|| "scope".into());
            if title.is_empty() || title.chars().count() > 255 || message.is_empty() || message.chars().count() > 10000
                || !matches!(frequency.as_str(), "once" | "every_login" | "every_visit")
                || !matches!(target_type.as_str(), "scope" | "user") {
                invalid!(title => "Judul, pesan, target atau frekuensi tidak valid.");
            }
            create(&user, &session, AnnouncementInput { title, message, target_type,
                scope: Some(legacy_scope(form.target_scope.as_deref().unwrap_or_default())), target_id: form.target_user_id, frequency }).await
        }
        "quick_broadcast_update" => create(&user, &session, AnnouncementInput {
            title: "Ada Update Baru".into(),
            message: "Website baru saja diperbarui oleh tim developer. Silakan refresh/muat ulang halaman untuk mendapatkan versi terbaru.".into(),
            target_type: "scope".into(), scope: Some("All Divisi".into()), target_id: None, frequency: "once".into(),
        }).await,
        "toggle_active" => set_active(&user, &session, form.id.filter(|id| *id > 0).or_abort(422)?).await,
        "delete" => remove(&user, &session, form.id.filter(|id| *id > 0).or_abort(422)?).await,
        _ => laravel::abort!(422),
    }
}

pub async fn toggle(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Params(id): Params<i32>,
) -> laravel::Result<Redirect> {
    set_active(&user, &session, id).await
}

async fn set_active(user: &UserRh, session: &Session, id: i32) -> laravel::Result<Redirect> {
    if !can_manage(user) {
        laravel::abort!(403);
    }
    let (unit, _) = crate::http::unit_scope::selected_in_session(user, None, session, false).await?;
    let row = db::query!(r#"UPDATE announcements SET is_active = CASE WHEN is_active = 1 THEN 0 ELSE 1 END,
        updated_at = CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' WHERE id = {id} AND LOWER(unit_code) = LOWER({unit}) RETURNING id"#)
        .select_one().await?;
    if row.is_none() {
        laravel::abort!(404);
    }
    Ok(Redirect::to("/dashboard/announcements"))
}

pub async fn destroy(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Params(id): Params<i32>,
) -> laravel::Result<Redirect> {
    remove(&user, &session, id).await
}

async fn remove(user: &UserRh, session: &Session, id: i32) -> laravel::Result<Redirect> {
    if !can_manage(user) {
        laravel::abort!(403);
    }
    let (unit, _) = crate::http::unit_scope::selected_in_session(user, None, session, false).await?;
    let removed = db::transaction(async |tx| {
        let row = db::query!(
            tx,
            "SELECT id FROM announcements WHERE id = {id} AND LOWER(unit_code) = LOWER({unit}) FOR UPDATE"
        )
        .select_one()
        .await?;
        if row.is_none() {
            return Ok(false);
        }
        db::query!(tx, "DELETE FROM announcement_dismissals WHERE announcement_id = {id}")
            .statement()
            .await?;
        db::query!(tx, "DELETE FROM announcements WHERE id = {id}")
            .statement()
            .await?;
        Ok(true)
    })
    .await?;
    if !removed {
        laravel::abort!(404);
    }
    Ok(Redirect::to("/dashboard/announcements"))
}

pub async fn dismiss(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Params(id): Params<i32>,
) -> laravel::Result<Redirect> {
    let seen: Vec<i32> = session.get("announcement_seen").unwrap_or_default();
    let visible = visible(&user, &session, &seen).await?;
    let Some(item) = visible.iter().find(|a| a.id == id) else {
        let user_id = user.id as i32;
        let dismissed =
            db::query!("SELECT id FROM announcement_dismissals WHERE announcement_id={id} AND user_id={user_id}")
                .select_one()
                .await?
                .is_some();
        if dismissed || seen.contains(&id) {
            return Ok(Redirect::back());
        }
        laravel::abort!(404);
    };
    if item.frequency == "once" {
        let user_id = user.id as i32;
        db::query!(
            r#"INSERT INTO announcement_dismissals (announcement_id,user_id,dismissed_at)
            VALUES ({id},{user_id},CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')
            ON CONFLICT (announcement_id,user_id) DO NOTHING"#
        )
        .statement()
        .await?;
    } else if item.frequency == "every_login" {
        let mut seen = seen;
        seen.push(id);
        session.put("announcement_seen", seen);
    }
    Ok(Redirect::back())
}

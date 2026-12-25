use laravel::auth::Authenticated;
use laravel::db;
use laravel::prelude::{Json, Params, Session, Valid};
use laravel::validation::invalid;
use serde_json::{Value, json};

use super::{public_recruitment, recruitment_chat};
use crate::models::UserRh;

#[laravel::input]
#[validate(anyone)]
pub struct MessageInput {
    #[validate(required, max_length(500))]
    message: String,
    reply_to_id: Option<i64>,
    #[serde(default)]
    public_room: bool,
}

#[laravel::input]
#[validate(anyone)]
pub struct EditInput {
    #[validate(required, max_length(500))]
    message: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct PresenceInput {
    #[validate(required, max_length(250))]
    path: String,
}

fn can_delete(user: &UserRh) -> bool {
    user.is_programmer_roxwood() || matches!(user.role.trim().to_lowercase().as_str(), "director" | "vice director")
}

pub async fn presence(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<PresenceInput>,
) -> laravel::Result<Json<Value>> {
    let path = form.path.split('?').next().unwrap_or("").trim();
    if path != "/dashboard" && !path.starts_with("/dashboard/") {
        invalid!(path => "Halaman tidak valid.");
    }
    let id = user.id as i64;
    db::query!(
        r#"INSERT INTO live_chat_presence (user_id,page_path) VALUES ({id},{path})
        ON CONFLICT (user_id) DO UPDATE SET page_path=EXCLUDED.page_path,last_seen_at=CURRENT_TIMESTAMP"#
    )
    .statement()
    .await?;
    Ok(Json(json!({"ok":true})))
}

pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Json<Value>> {
    let id = user.id as i64;
    let messages = db::query!(
        r#"SELECT id,user_id,applicant_session_hash,sender_name,sender_role,sender_unit,message,reply_to_id,reply_name,reply_text,public_room,
        to_char(created_at AT TIME ZONE 'Asia/Jakarta','YYYY-MM-DD HH24:MI') AS created_at,
        edited_at IS NOT NULL AS edited
        FROM (SELECT * FROM live_chat_messages ORDER BY id DESC LIMIT 40) m ORDER BY id"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| -> laravel::Result<Value> {
        let sender: Option<i64> = row.try_get("user_id")?;
        Ok(json!({"id":row.try_get::<i64>("id")?,"own":sender==Some(id),
            "applicant":row.try_get::<Option<String>>("applicant_session_hash")?.is_some(),
            "name":row.try_get::<String>("sender_name")?,"role":row.try_get::<String>("sender_role")?,
            "unit":row.try_get::<Option<String>>("sender_unit")?,"message":row.try_get::<String>("message")?,
            "reply_to_id":row.try_get::<Option<i64>>("reply_to_id")?,
            "reply_name":row.try_get::<Option<String>>("reply_name")?,
            "reply_text":row.try_get::<Option<String>>("reply_text")?,
            "created_at":row.try_get::<String>("created_at")?,"edited":row.try_get::<bool>("edited")?,
            "public_room":row.try_get::<bool>("public_room")?}))
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let viewers = db::query!(
        r#"SELECT u.id,u.full_name,u.role,u.unit_code,p.page_path FROM live_chat_presence p
        JOIN user_rh u ON u.id=p.user_id WHERE p.last_seen_at > CURRENT_TIMESTAMP - interval '90 seconds'
        AND u.is_active=1 ORDER BY u.full_name"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| -> laravel::Result<Value> {
        Ok(
            json!({"id":row.try_get::<i32>("id")?,"name":row.try_get::<String>("full_name")?,
            "role":row.try_get::<String>("role")?,"unit":row.try_get::<Option<String>>("unit_code")?,
            "path":row.try_get::<String>("page_path")?}),
        )
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let applicants = applicant_viewers().await?;
    let recruitment = crate::http::middleware::dashboard_access::Access::load(&user)
        .await?
        .permits("recruitment-chat");
    Ok(Json(
        json!({"messages":messages,"viewers":viewers,"applicant_viewers":applicants,"can_delete":can_delete(&user),"can_recruitment_chat":recruitment}),
    ))
}

async fn applicant_viewers() -> laravel::Result<Vec<String>> {
    db::query!("SELECT name FROM applicant_live_chat_presence WHERE last_seen_at > CURRENT_TIMESTAMP - interval '90 seconds' ORDER BY name")
        .select().await?.into_iter()
        .map(|row| row.try_get::<String>("name"))
        .collect()
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<MessageInput>,
) -> laravel::Result<Json<Value>> {
    let message = form.message.trim();
    if message.is_empty() {
        invalid!(message => "Pesan wajib diisi.");
    }
    let id = user.id as i64;
    let mut public_room = form.public_room;
    let reply = if let Some(reply_id) = form.reply_to_id {
        let row = db::query!(r#"SELECT sender_name,message,applicant_session_hash FROM live_chat_messages WHERE id={reply_id} AND (NOT {form.public_room} OR public_room)"#)
            .select_one()
            .await?;
        let Some(row) = row else {
            invalid!(reply_to_id => "Pesan balasan tidak ditemukan.");
        };
        public_room |= row.try_get::<Option<String>>("applicant_session_hash")?.is_some();
        Some((
            reply_id,
            row.try_get::<String>("sender_name")?,
            row.try_get::<String>("message")?,
        ))
    } else {
        None
    };
    let reply_id = reply.as_ref().map(|r| r.0);
    let reply_name = reply.as_ref().map(|r| r.1.as_str());
    let reply_text = reply.as_ref().map(|r| r.2.as_str());
    db::query!(
        r#"INSERT INTO live_chat_messages (user_id,sender_name,sender_role,sender_unit,message,reply_to_id,reply_name,reply_text,public_room)
        VALUES ({id},{user.full_name},{user.role},{user.unit_code},{message},{reply_id},{reply_name},{reply_text},{public_room})"#
    ).statement().await?;
    Ok(Json(json!({"ok":true})))
}

pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i64>,
    Valid(form): Valid<EditInput>,
) -> laravel::Result<Json<Value>> {
    let message = form.message.trim();
    if message.is_empty() {
        invalid!(message => "Pesan wajib diisi.");
    }
    let user_id = user.id as i64;
    let changed = db::query!("UPDATE live_chat_messages SET message={message},edited_at=CURRENT_TIMESTAMP WHERE id={id} AND user_id={user_id} RETURNING id")
        .select_one().await?;
    if changed.is_none() {
        laravel::abort!(403);
    }
    Ok(Json(json!({"ok":true})))
}

pub async fn destroy(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i64>,
) -> laravel::Result<Json<Value>> {
    if !can_delete(&user) {
        laravel::abort!(403);
    }
    let deleted = db::query!("DELETE FROM live_chat_messages WHERE id={id} RETURNING id")
        .select_one()
        .await?;
    if deleted.is_none() {
        laravel::abort!(404);
    }
    Ok(Json(json!({"ok":true})))
}

async fn applicant_session(session: &Session, track: &str, create: bool) -> laravel::Result<(String, Option<String>)> {
    if track != "medical" {
        laravel::abort!(404);
    }
    let gate = public_recruitment::current(session, track).await?;
    let hash = recruitment_chat::session_hash(session, track, create)?;
    Ok((gate.name, hash))
}

pub async fn public_index(Params(track): Params<String>, session: Session) -> laravel::Result<Json<Value>> {
    let (_, hash) = applicant_session(&session, &track, true).await?;
    let hash = hash.unwrap();
    let rows = db::query!(
        r#"SELECT id,applicant_session_hash,sender_name,sender_role,message,reply_to_id,reply_name,reply_text,
        to_char(created_at AT TIME ZONE 'Asia/Jakarta','YYYY-MM-DD HH24:MI') AS created_at,
        edited_at IS NOT NULL AS edited
        FROM (SELECT * FROM live_chat_messages
          WHERE applicant_session_hash={hash} OR (public_room AND reply_to_id IN
            (SELECT id FROM live_chat_messages WHERE applicant_session_hash={hash}))
          ORDER BY id DESC LIMIT 40) m ORDER BY id"#
    )
    .select()
    .await?;
    let messages = rows.into_iter().map(|row| -> laravel::Result<Value> {
        let sender: Option<String> = row.try_get("applicant_session_hash")?;
        Ok(json!({"id":row.try_get::<i64>("id")?,"own":sender.as_ref() == Some(&hash),
            "name":row.try_get::<String>("sender_name")?,"role":row.try_get::<String>("sender_role")?,
            "message":row.try_get::<String>("message")?,"reply_to_id":row.try_get::<Option<i64>>("reply_to_id")?,
            "reply_name":row.try_get::<Option<String>>("reply_name")?,"reply_text":row.try_get::<Option<String>>("reply_text")?,
            "created_at":row.try_get::<String>("created_at")?,"edited":row.try_get::<bool>("edited")?}))
    }).collect::<laravel::Result<Vec<_>>>()?;
    let staff = db::query!(
        r#"SELECT u.full_name,u.role FROM live_chat_presence p
        JOIN user_rh u ON u.id=p.user_id WHERE p.last_seen_at > CURRENT_TIMESTAMP - interval '90 seconds'
        AND u.is_active=1 ORDER BY u.full_name"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| -> laravel::Result<Value> {
        Ok(json!({"name":row.try_get::<String>("full_name")?,"role":row.try_get::<String>("role")?}))
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let applicants = applicant_viewers().await?;
    Ok(Json(
        json!({"messages":messages,"staff_viewers":staff,"applicant_viewers":applicants}),
    ))
}

pub async fn public_presence(Params(track): Params<String>, session: Session) -> laravel::Result<Json<Value>> {
    let (name, hash) = applicant_session(&session, &track, true).await?;
    let hash = hash.unwrap();
    db::query!(
        r#"INSERT INTO applicant_live_chat_presence(session_hash,name) VALUES ({hash},{name})
        ON CONFLICT (session_hash) DO UPDATE SET name=EXCLUDED.name,last_seen_at=CURRENT_TIMESTAMP"#
    )
    .statement()
    .await?;
    db::query!("DELETE FROM applicant_live_chat_presence WHERE last_seen_at < CURRENT_TIMESTAMP - interval '1 day'")
        .statement()
        .await?;
    Ok(Json(json!({"ok":true})))
}

pub async fn public_store(
    Params(track): Params<String>,
    session: Session,
    Valid(form): Valid<MessageInput>,
) -> laravel::Result<Json<Value>> {
    let (name, hash) = applicant_session(&session, &track, true).await?;
    let hash = hash.unwrap();
    let message = form.message.trim();
    if message.is_empty() {
        invalid!(message => "Pesan wajib diisi.");
    }
    let reply = if let Some(id) = form.reply_to_id {
        let row = db::query!(
            r#"SELECT sender_name,message FROM live_chat_messages WHERE id={id}
            AND (applicant_session_hash={hash} OR (public_room AND reply_to_id IN
              (SELECT id FROM live_chat_messages WHERE applicant_session_hash={hash})))"#
        )
        .select_one()
        .await?;
        let Some(row) = row else {
            invalid!(reply_to_id => "Pesan balasan tidak ditemukan.");
        };
        Some((
            id,
            row.try_get::<String>("sender_name")?,
            row.try_get::<String>("message")?,
        ))
    } else {
        None
    };
    let reply_id = reply.as_ref().map(|r| r.0);
    let reply_name = reply.as_ref().map(|r| r.1.as_str());
    let reply_text = reply.as_ref().map(|r| r.2.as_str());
    db::query!(r#"INSERT INTO live_chat_messages
        (applicant_session_hash,sender_name,sender_role,sender_unit,message,reply_to_id,reply_name,reply_text,public_room)
        VALUES ({hash},{name},'Calon Pelamar','Recruitment',{message},{reply_id},{reply_name},{reply_text},true)"#)
        .statement().await?;
    Ok(Json(json!({"ok":true})))
}

pub async fn public_update(
    Params((track, id)): Params<(String, i64)>,
    session: Session,
    Valid(form): Valid<EditInput>,
) -> laravel::Result<Json<Value>> {
    let (_, hash) = applicant_session(&session, &track, false).await?;
    let Some(hash) = hash else {
        laravel::abort!(403);
    };
    let message = form.message.trim();
    if message.is_empty() {
        invalid!(message => "Pesan wajib diisi.");
    }
    let changed = db::query!("UPDATE live_chat_messages SET message={message},edited_at=CURRENT_TIMESTAMP WHERE id={id} AND applicant_session_hash={hash} AND user_id IS NULL RETURNING id")
        .select_one().await?;
    if changed.is_none() {
        laravel::abort!(403);
    }
    Ok(Json(json!({"ok":true})))
}

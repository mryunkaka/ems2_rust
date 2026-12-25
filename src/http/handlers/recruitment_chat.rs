use laravel::auth::Authenticated;
use laravel::db;
use laravel::prelude::{Json, Params, Session, Valid};
use laravel::validation::invalid;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::http::handlers::{promotion_requirements, public_recruitment};
use crate::models::UserRh;

#[laravel::input]
#[validate(anyone)]
pub struct MessageInput {
    #[validate(required, max_length(500))]
    message: String,
    reply_to_id: Option<i64>,
}

pub fn clear_session(session: &Session, track: &str) {
    session.forget(&format!("recruitment_chat_{track}"));
}

pub(super) fn session_hash(session: &Session, track: &str, create: bool) -> laravel::Result<Option<String>> {
    let key = format!("recruitment_chat_{track}");
    let token = match session.get::<String>(&key) {
        Some(token) => token,
        None if create => {
            let mut bytes = [0u8; 32];
            if getrandom::fill(&mut bytes).is_err() {
                laravel::abort!(500);
            }
            let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
            session.put(&key, token.clone());
            token
        }
        None => return Ok(None),
    };
    Ok(Some(
        Sha256::digest(token.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
    ))
}

fn authorize(user: &UserRh) -> laravel::Result<()> {
    if !promotion_requirements::can_manage(user) {
        laravel::abort!(403);
    }
    Ok(())
}

async fn messages(thread_id: i64, staff_id: Option<i64>) -> laravel::Result<Vec<Value>> {
    db::query!(
        r#"SELECT m.id,m.user_id,m.is_staff,m.sender_name,m.message,m.reply_to_id,
        r.sender_name AS reply_name,r.message AS reply_text,m.edited_at IS NOT NULL AS edited,
        to_char(m.created_at AT TIME ZONE 'Asia/Jakarta','YYYY-MM-DD HH24:MI') AS created_at
        FROM (SELECT * FROM recruitment_chat_messages WHERE thread_id={thread_id} ORDER BY id DESC LIMIT 100) m
        LEFT JOIN recruitment_chat_messages r ON r.id=m.reply_to_id AND r.thread_id=m.thread_id ORDER BY m.id"#
    ).select().await?.into_iter().map(|row| -> laravel::Result<Value> {
        let sender: Option<i64> = row.try_get("user_id")?;
        let staff: bool = row.try_get("is_staff")?;
        Ok(json!({"id":row.try_get::<i64>("id")?,"staff":staff,
            "own":if staff { sender.is_some() && sender == staff_id } else { staff_id.is_none() },"edited":row.try_get::<bool>("edited")?,
            "name":row.try_get::<String>("sender_name")?,"message":row.try_get::<String>("message")?,
            "reply_to_id":row.try_get::<Option<i64>>("reply_to_id")?,
            "reply_name":row.try_get::<Option<String>>("reply_name")?,
            "reply_text":row.try_get::<Option<String>>("reply_text")?,
            "created_at":row.try_get::<String>("created_at")?}))
    }).collect()
}

async fn validate_reply(thread: i64, reply: Option<i64>) -> laravel::Result<()> {
    if let Some(id) = reply {
        if db::query!("SELECT id FROM recruitment_chat_messages WHERE id={id} AND thread_id={thread}")
            .select_one()
            .await?
            .is_none()
        {
            invalid!(reply_to_id => "Pesan balasan tidak ditemukan.");
        }
    }
    Ok(())
}

pub async fn public_index(Params(track): Params<String>, session: Session) -> laravel::Result<Json<Value>> {
    public_recruitment::current(&session, &track).await?;
    let Some(hash) = session_hash(&session, &track, false)? else {
        return Ok(Json(json!({"messages":[]})));
    };
    let row = db::query!("SELECT id FROM recruitment_chat_threads WHERE session_hash={hash}")
        .select_one()
        .await?;
    let list = match row {
        Some(row) => messages(row.try_get("id")?, None).await?,
        None => Vec::new(),
    };
    Ok(Json(json!({"messages":list})))
}

pub async fn public_store(
    Params(track): Params<String>,
    session: Session,
    Valid(form): Valid<MessageInput>,
) -> laravel::Result<Json<Value>> {
    let gate = public_recruitment::current(&session, &track).await?;
    let message = form.message.trim();
    if message.is_empty() {
        invalid!(message => "Pesan wajib diisi.");
    }
    let hash = session_hash(&session, &track, true)?.unwrap();
    if form.reply_to_id.is_some() {
        let thread = db::query!("SELECT id FROM recruitment_chat_threads WHERE session_hash={hash} AND track={track}")
            .select_one()
            .await?;
        let Some(thread) = thread else {
            invalid!(reply_to_id => "Pesan balasan tidak ditemukan.");
        };
        validate_reply(thread.try_get("id")?, form.reply_to_id).await?;
    }
    let row = db::query!(
        r#"INSERT INTO recruitment_chat_threads (session_hash,applicant_name,track)
        VALUES ({hash},{gate.name},{track})
        ON CONFLICT (session_hash) DO UPDATE SET updated_at=CURRENT_TIMESTAMP RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap();
    let id: i64 = row.try_get("id")?;
    db::query!(
        "INSERT INTO recruitment_chat_messages (thread_id,sender_name,message,reply_to_id) VALUES ({id},{gate.name},{message},{form.reply_to_id})"
    )
    .statement()
    .await?;
    Ok(Json(json!({"ok":true})))
}

pub async fn inbox(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Json<Value>> {
    authorize(&user)?;
    let threads = db::query!(
        r#"SELECT id,applicant_name,track,to_char(updated_at AT TIME ZONE 'Asia/Jakarta','YYYY-MM-DD HH24:MI') AS updated_at
        FROM recruitment_chat_threads ORDER BY updated_at DESC LIMIT 100"#
    ).select().await?.into_iter().map(|row| -> laravel::Result<Value> {
        Ok(json!({"id":row.try_get::<i64>("id")?,"name":row.try_get::<String>("applicant_name")?,
            "track":row.try_get::<String>("track")?,"updated_at":row.try_get::<String>("updated_at")?}))
    }).collect::<laravel::Result<Vec<_>>>()?;
    Ok(Json(json!({"threads":threads})))
}

pub async fn show(Authenticated(user): Authenticated<UserRh>, Params(id): Params<i64>) -> laravel::Result<Json<Value>> {
    authorize(&user)?;
    if db::query!("SELECT id FROM recruitment_chat_threads WHERE id={id}")
        .select_one()
        .await?
        .is_none()
    {
        laravel::abort!(404);
    }
    Ok(Json(json!({"messages":messages(id, Some(user.id as i64)).await?})))
}

pub async fn public_update(
    Params((track, id)): Params<(String, i64)>,
    session: Session,
    Valid(form): Valid<MessageInput>,
) -> laravel::Result<Json<Value>> {
    public_recruitment::current(&session, &track).await?;
    let Some(hash) = session_hash(&session, &track, false)? else {
        laravel::abort!(404);
    };
    let message = form.message.trim();
    if message.is_empty() {
        invalid!(message => "Pesan wajib diisi.");
    }
    let updated = db::query!(
        "UPDATE recruitment_chat_messages SET message={message},edited_at=CURRENT_TIMESTAMP WHERE id={id} AND is_staff=false AND thread_id IN (SELECT id FROM recruitment_chat_threads WHERE session_hash={hash} AND track={track}) RETURNING id"
    ).select_one().await?;
    if updated.is_none() {
        laravel::abort!(404);
    }
    Ok(Json(json!({"ok":true})))
}

pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i64>,
    Valid(form): Valid<MessageInput>,
) -> laravel::Result<Json<Value>> {
    authorize(&user)?;
    let message = form.message.trim();
    if message.is_empty() {
        invalid!(message => "Pesan wajib diisi.");
    }
    let user_id = user.id as i64;
    let updated = db::query!(
        "UPDATE recruitment_chat_messages SET message={message},edited_at=CURRENT_TIMESTAMP WHERE id={id} AND is_staff=true AND user_id={user_id} RETURNING id"
    ).select_one().await?;
    if updated.is_none() {
        laravel::abort!(404);
    }
    Ok(Json(json!({"ok":true})))
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i64>,
    Valid(form): Valid<MessageInput>,
) -> laravel::Result<Json<Value>> {
    authorize(&user)?;
    let message = form.message.trim();
    if message.is_empty() {
        invalid!(message => "Pesan wajib diisi.");
    }
    let row = db::query!("SELECT id FROM recruitment_chat_threads WHERE id={id}")
        .select_one()
        .await?;
    if row.is_none() {
        laravel::abort!(404);
    }
    validate_reply(id, form.reply_to_id).await?;
    let user_id = user.id as i64;
    db::query!("INSERT INTO recruitment_chat_messages (thread_id,user_id,is_staff,sender_name,message,reply_to_id) VALUES ({id},{user_id},true,{user.full_name},{message},{form.reply_to_id})")
        .statement().await?;
    db::query!("UPDATE recruitment_chat_threads SET updated_at=CURRENT_TIMESTAMP WHERE id={id}")
        .statement()
        .await?;
    Ok(Json(json!({"ok":true})))
}

use laravel::OrAbort;
use laravel::auth::Authenticated;
use laravel::db;
use laravel::prelude::Valid;
use laravel::prelude::{Json, Params, Redirect};
use laravel::rate_limit::{self, Limit};
use laravel::storage::{self, FileResponse};
use serde::Serialize;
use serde_json::{Value, json};

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyInboxChange {
    item_id: Option<i64>,
    id: Option<i64>,
    source_type: Option<String>,
    bulk_action: Option<String>,
}

use crate::http::middleware::normalize_division;
use crate::models::UserRh;

#[derive(Clone, Serialize)]
pub struct InboxItem {
    pub id: i64,
    pub source_type: String,
    pub title: String,
    pub message: String,
    pub created_at: String,
    #[serde(skip)]
    raw_created_at: String,
    pub unread: bool,
}

#[derive(Serialize)]
pub struct Inbox {
    pub items: Vec<InboxItem>,
    pub unread: usize,
}

async fn visible_items(user: &UserRh, limit: i64) -> laravel::Result<(Vec<InboxItem>, usize)> {
    visible_items_for(user, limit, None).await
}

async fn visible_items_for(
    user: &UserRh,
    limit: i64,
    selected: Option<(&str, i64)>,
) -> laravel::Result<(Vec<InboxItem>, usize)> {
    let kind = selected.map(|(kind, _)| kind);
    let item_id = selected.map(|(_, id)| id);
    let bounded = selected.is_none() && limit <= 100;
    let user_id = user.id as i64;
    let account = db::query!("SELECT division FROM user_rh WHERE id = {user_id}::bigint")
        .select_one()
        .await?
        .or_abort(403)?;
    let division = normalize_division(&account.try_get::<Option<String>>("division")?.unwrap_or_default());
    let management = !division.is_empty() && division != "medis";
    let rows = db::query!(
        r#"
        WITH combined AS (
        SELECT id::bigint AS id, 'user_inbox' AS source_type, title, message,
               TO_CHAR(created_at, 'YYYY-MM-DD HH24:MI:SS') AS sort_key,
               TO_CHAR(created_at, 'DD Mon YYYY HH24:MI') AS created_at,
               COALESCE(is_read, 0) = 0 AND
                 (created_at IS NULL OR created_at > (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - INTERVAL '14 days') AS unread
        FROM user_inbox WHERE user_id = {user_id}::bigint
          AND (created_at IS NULL OR created_at > (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - INTERVAL '28 days'
            OR type IS NULL OR type IN ('disciplinary_case', 'disciplinary_reduction', 'disciplinary_warning_letter'))
        UNION ALL
        SELECT l.id, 'incoming_letter', 'Surat Masuk: ' || l.institution_name,
               CONCAT_WS(E'\n', l.institution_name, l.meeting_topic, l.sender_name,
                   l.appointment_date::text || ' ' || l.appointment_time::text, l.notes),
               TO_CHAR(l.submitted_at, 'YYYY-MM-DD HH24:MI:SS'), TO_CHAR(l.submitted_at, 'DD Mon YYYY HH24:MI'),
               COALESCE(s.is_read, 0) = 0 AND
                 (l.submitted_at IS NULL OR l.submitted_at > (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - INTERVAL '14 days')
        FROM incoming_letters l LEFT JOIN user_inbox_state s
          ON s.user_id = {user_id}::bigint AND s.item_type = 'incoming_letter' AND s.item_id = l.id
        WHERE COALESCE(s.is_deleted, 0) = 0
          AND (LOWER(l.division_scope) = {division}
            OR l.division_scope = 'All Divisi' OR ({management} AND l.division_scope = 'All Divisi Manajemen'))
        UNION ALL
        SELECT m.id, 'meeting_minutes', 'Notulen: ' || m.meeting_title,
               CONCAT_WS(E'\n', m.meeting_title, m.meeting_date::text || ' ' || m.meeting_time::text,
                         m.participants, m.summary, m.decisions, m.follow_up),
               TO_CHAR(m.created_at, 'YYYY-MM-DD HH24:MI:SS'), TO_CHAR(m.created_at, 'DD Mon YYYY HH24:MI'),
               COALESCE(s.is_read, 0) = 0 AND
                 (m.created_at IS NULL OR m.created_at > (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - INTERVAL '14 days')
        FROM meeting_minutes m LEFT JOIN user_inbox_state s
          ON s.user_id = {user_id}::bigint AND s.item_type = 'meeting_minutes' AND s.item_id = m.id
        WHERE COALESCE(s.is_deleted, 0) = 0
          AND (LOWER(m.division_scope) = {division}
            OR m.division_scope = 'All Divisi' OR ({management} AND m.division_scope = 'All Divisi Manajemen'))
        ), ranked AS (
          SELECT *, row_number() OVER (
            PARTITION BY source_type ORDER BY sort_key DESC NULLS LAST, id DESC
          ) AS source_rank
          FROM combined WHERE ({kind}::text IS NULL OR (source_type = {kind} AND id = {item_id}::bigint))
        ), eligible AS (
          SELECT * FROM ranked WHERE NOT {bounded}
            OR source_rank <= CASE WHEN source_type = 'user_inbox' THEN 30 ELSE 20 END
        )
        SELECT *, COUNT(*) FILTER (WHERE unread) OVER () AS unread_count
        FROM eligible
        ORDER BY sort_key DESC NULLS LAST,
          CASE source_type WHEN 'user_inbox' THEN 0 WHEN 'incoming_letter' THEN 1 ELSE 2 END, id DESC
        LIMIT {limit}
    "#
    )
    .select()
    .await?;
    let unread = rows
        .first()
        .map(|row| row.try_get::<i64>("unread_count"))
        .transpose()?
        .unwrap_or(0) as usize;
    let items = rows
        .into_iter()
        .map(|r| -> laravel::Result<InboxItem> {
            Ok(InboxItem {
                id: r.try_get("id")?,
                source_type: r.try_get("source_type")?,
                title: r.try_get("title")?,
                message: r.try_get("message")?,
                created_at: r.try_get::<Option<String>>("created_at")?.unwrap_or_default(),
                raw_created_at: r.try_get::<Option<String>>("sort_key")?.unwrap_or_default(),
                unread: r.try_get("unread")?,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;
    Ok((items, unread))
}

pub async fn snapshot(user: &UserRh) -> laravel::Result<Inbox> {
    let (items, _) = visible_items(user, 30).await?;
    let unread = items.iter().filter(|item| item.unread).count();
    Ok(Inbox { items, unread })
}

pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Json<Inbox>> {
    Ok(Json(snapshot(&user).await?))
}

#[derive(Serialize)]
pub struct InboxAttachment {
    id: i64,
    name: String,
    url: Option<String>,
}

#[derive(Serialize)]
pub struct InboxDetail {
    fields: Vec<(String, String)>,
    attachments: Vec<InboxAttachment>,
}

async fn visible_item(user: &UserRh, kind: &str, id: i64) -> laravel::Result<InboxItem> {
    let (items, _) = visible_items_for(user, 1, Some((kind, id))).await?;
    let Some(item) = items.into_iter().find(|item| item.source_type == kind && item.id == id) else {
        laravel::abort!(404);
    };
    Ok(item)
}

async fn inbox_attachments(kind: &str, id: i64) -> laravel::Result<Vec<(i64, String, String)>> {
    let rows = match kind {
        "incoming_letter" => db::query!("SELECT id,file_name,file_path FROM incoming_letter_attachments WHERE incoming_letter_id={id} ORDER BY sort_order,id").select().await?,
        "meeting_minutes" => db::query!("SELECT id,file_name,file_path FROM meeting_minutes_attachments WHERE meeting_minutes_id={id} ORDER BY sort_order,id").select().await?,
        _ => return Ok(Vec::new()),
    };
    rows.into_iter()
        .map(|row| {
            let path: String = row.try_get("file_path")?;
            let name = row
                .try_get::<Option<String>>("file_name")?
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| path.rsplit('/').next().unwrap_or("Lampiran").to_owned());
            Ok((row.try_get("id")?, name, path))
        })
        .collect()
}

pub async fn detail(
    Authenticated(user): Authenticated<UserRh>,
    Params((kind, id)): Params<(String, i64)>,
) -> laravel::Result<Json<InboxDetail>> {
    let item = visible_item(&user, &kind, id).await?;
    let fields = inbox_fields(&kind, id, item.message).await?;
    let mut attachments = Vec::new();
    for (attachment_id, name, path) in inbox_attachments(&kind, id).await? {
        let available = safe_attachment_path(&path) && storage::exists(&path).await?;
        attachments.push(InboxAttachment {
            id: attachment_id,
            name,
            url: available.then(|| format!("/notifications/items/{kind}/{id}/attachments/{attachment_id}")),
        });
    }
    Ok(Json(InboxDetail { fields, attachments }))
}

async fn inbox_fields(kind: &str, id: i64, message: String) -> laravel::Result<Vec<(String, String)>> {
    let fields = match kind {
        "incoming_letter" => {
            let row = db::query!("SELECT letter_code,division_scope,appointment_date::text AS date,appointment_time::text AS time,target_name_snapshot,target_role_snapshot,institution_name,sender_name,sender_phone,meeting_topic,notes FROM incoming_letters WHERE id={id}").select_one().await?.unwrap();
            [
                ("Kode", "letter_code"),
                ("Divisi", "division_scope"),
                ("Tanggal temu", "date"),
                ("Jam temu", "time"),
                ("Tujuan", "target_name_snapshot"),
                ("Jabatan", "target_role_snapshot"),
                ("Instansi", "institution_name"),
                ("Pengirim", "sender_name"),
                ("Telepon", "sender_phone"),
                ("Agenda / Keperluan", "meeting_topic"),
                ("Catatan", "notes"),
            ]
            .into_iter()
            .map(|(label, column)| {
                Ok((
                    label.to_owned(),
                    row.try_get::<Option<String>>(column)?.unwrap_or_default(),
                ))
            })
            .collect::<laravel::Result<Vec<_>>>()?
        }
        "meeting_minutes" => {
            let row = db::query!("SELECT meeting_title,meeting_date::text AS date,meeting_time::text AS time,division_scope,participants,summary,decisions,follow_up FROM meeting_minutes WHERE id={id}").select_one().await?.unwrap();
            [
                ("Judul", "meeting_title"),
                ("Tanggal", "date"),
                ("Jam", "time"),
                ("Divisi", "division_scope"),
                ("Peserta", "participants"),
                ("Hasil notulen", "summary"),
                ("Keputusan", "decisions"),
                ("Tindak lanjut", "follow_up"),
            ]
            .into_iter()
            .map(|(label, column)| {
                Ok((
                    label.to_owned(),
                    row.try_get::<Option<String>>(column)?.unwrap_or_default(),
                ))
            })
            .collect::<laravel::Result<Vec<_>>>()?
        }
        _ => vec![("Pesan".into(), message)],
    };
    Ok(fields)
}

fn safe_attachment_path(path: &str) -> bool {
    (path.starts_with("letter-registry/") || path.starts_with("storage/letters/"))
        && !path.contains('\\')
        && !path
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
}

pub async fn attachment(
    Authenticated(user): Authenticated<UserRh>,
    Params((kind, id, attachment_id)): Params<(String, i64, i64)>,
) -> laravel::Result<FileResponse> {
    visible_item(&user, &kind, id).await?;
    let Some((_, _, path)) = inbox_attachments(&kind, id)
        .await?
        .into_iter()
        .find(|(key, _, _)| *key == attachment_id)
    else {
        laravel::abort!(404);
    };
    if !safe_attachment_path(&path) || !storage::exists(&path).await? {
        laravel::abort!(404);
    }
    storage::response(&path)
}

fn html_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
        .replace('\n', "<br>")
}

pub async fn legacy_index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Json<Value>> {
    let key = format!("legacy-inbox:{}", user.id);
    let limit = Limit::per_minute(30);
    rate_limit::check(&key, limit).await??;
    rate_limit::hit(&key, limit).await?;
    let (items, _) = visible_items(&user, 30).await?;
    let user_id = user.id as i64;
    let types = db::query!("SELECT id::bigint AS id, lower(trim(type)) AS type FROM user_inbox WHERE user_id = {user_id}::bigint AND lower(trim(type)) = 'birthday_evening' ORDER BY created_at DESC LIMIT 30")
        .select().await?;
    let mut result = Vec::new();
    let mut unread = 0;
    for item in items {
        let badge = match item.source_type.as_str() {
            "incoming_letter" => "SURAT MASUK",
            "meeting_minutes" => "NOTULEN",
            _ => {
                let mut birthday = false;
                for row in &types {
                    if row.try_get::<i64>("id")? == item.id {
                        birthday = row.try_get::<Option<String>>("type")?.as_deref() == Some("birthday_evening");
                        break;
                    }
                }
                if birthday { "ULANG TAHUN" } else { "SYSTEM" }
            }
        };
        let personal = item.source_type == "user_inbox";
        let mut message = if personal {
            html_text(&item.message)
        } else {
            let fields = inbox_fields(&item.source_type, item.id, item.message.clone()).await?;
            fields
                .into_iter()
                .map(|(label, value)| {
                    format!(
                        "<div><small>{}</small><div>{}</div></div>",
                        html_text(&label),
                        html_text(&value)
                    )
                })
                .collect::<String>()
        };
        if !personal {
            for (attachment_id, name, path) in inbox_attachments(&item.source_type, item.id).await? {
                if safe_attachment_path(&path) && storage::exists(&path).await? {
                    message.push_str(&format!(
                        "<br><a href=\"/notifications/items/{}/{}/attachments/{}\">{}</a>",
                        item.source_type,
                        item.id,
                        attachment_id,
                        html_text(&name)
                    ));
                } else {
                    message.push_str(&format!("<br>{} (berkas belum tersedia)", html_text(&name)));
                }
            }
        }
        let id = if personal {
            json!(item.id)
        } else {
            json!(format!("{}:{}", item.source_type, item.id))
        };
        if item.unread {
            unread += 1;
        }
        result.push(json!({
            "id": id, "item_id": item.id, "source_type": item.source_type,
            "title": item.title, "message": message,
            "is_read": if item.unread { 0 } else { 1 },
            "created_at": item.raw_created_at, "created_at_label": if item.created_at.is_empty() {
                String::new()
            } else {
                format!("{} WIB", item.created_at)
            },
            "delete_label": if personal { "Hapus" } else { "Sembunyikan" }, "badge": badge
        }));
    }
    Ok(Json(json!({"unread": unread, "items": result})))
}

async fn legacy_change(user: &UserRh, form: LegacyInboxChange, delete: bool) -> laravel::Result<Json<Value>> {
    let bulk = if delete { "delete_all" } else { "mark_all" };
    if form.bulk_action.as_deref() == Some(bulk) {
        change(user, None, delete).await?;
    } else {
        let Some(id) = form.item_id.or(form.id).filter(|id| *id > 0) else {
            return Ok(Json(json!({"success": false})));
        };
        let kind = form.source_type.as_deref().unwrap_or("user_inbox");
        let (items, _) = visible_items_for(user, 1, Some((kind, id))).await?;
        if !items.iter().any(|item| item.source_type == kind && item.id == id) {
            return Ok(Json(json!({"success": false})));
        }
        change(user, Some((kind, id)), delete).await?;
    }
    Ok(Json(json!({"success": true})))
}

pub async fn legacy_read(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyInboxChange>,
) -> laravel::Result<Json<Value>> {
    legacy_change(&user, form, false).await
}

pub async fn legacy_delete(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyInboxChange>,
) -> laravel::Result<Json<Value>> {
    legacy_change(&user, form, true).await
}

async fn change(user: &UserRh, selected: Option<(&str, i64)>, delete: bool) -> laravel::Result<()> {
    if selected.is_none() {
        return change_all(user, delete).await;
    }
    let (items, _) = visible_items_for(user, i64::MAX, selected).await?;
    if let Some((kind, id)) = selected {
        if !items.iter().any(|item| item.source_type == kind && item.id == id) {
            laravel::abort!(404);
        }
    }
    let user_id = user.id as i64;
    db::transaction(async |tx| {
        if selected.is_none() || selected.is_some_and(|(kind, _)| kind == "user_inbox") {
            let target = selected.map(|(_, id)| id);
            if delete {
                db::query!(tx, "DELETE FROM user_inbox WHERE user_id = {user_id}::bigint AND ({target}::bigint IS NULL OR id = {target})").statement().await?;
            } else {
                db::query!(tx, "UPDATE user_inbox SET is_read = 1 WHERE user_id = {user_id}::bigint AND ({target}::bigint IS NULL OR id = {target})").statement().await?;
            }
        }
        for item in items.iter().filter(|item| item.source_type != "user_inbox" && selected.is_none_or(|(kind, id)| item.source_type == kind && item.id == id)) {
            let id = item.id;
            let kind = item.source_type.as_str();
            if delete || item.unread {
                let deleted = if delete { 1_i16 } else { 0_i16 };
                db::query!(tx, r#"INSERT INTO user_inbox_state (user_id, item_type, item_id, is_read, is_deleted, read_at, deleted_at)
                    VALUES ({user_id}::bigint, {kind}, {id}, 1, {deleted}, CURRENT_TIMESTAMP,
                        CASE WHEN {deleted} = 1 THEN CURRENT_TIMESTAMP ELSE NULL END)
                    ON CONFLICT (user_id, item_type, item_id) DO UPDATE
                    SET is_read = 1, is_deleted = EXCLUDED.is_deleted, read_at = COALESCE(user_inbox_state.read_at, CURRENT_TIMESTAMP),
                        deleted_at = EXCLUDED.deleted_at"#).statement().await?;
            }
        }
        Ok(())
    }).await
}

async fn change_all(user: &UserRh, delete: bool) -> laravel::Result<()> {
    let user_id = user.id as i64;
    let account = db::query!("SELECT division FROM user_rh WHERE id={user_id}::bigint")
        .select_one()
        .await?
        .or_abort(403)?;
    let division = normalize_division(&account.try_get::<Option<String>>("division")?.unwrap_or_default());
    let management = !division.is_empty() && division != "medis";
    let deleted = if delete { 1_i16 } else { 0_i16 };
    db::transaction(async |tx| {
        if delete {
            db::query!(tx, "DELETE FROM user_inbox WHERE user_id={user_id}::bigint")
                .statement()
                .await?;
        } else {
            db::query!(tx, "UPDATE user_inbox SET is_read=1 WHERE user_id={user_id}::bigint")
                .statement()
                .await?;
        }
        db::query!(
            tx,
            r#"INSERT INTO user_inbox_state
            (user_id,item_type,item_id,is_read,is_deleted,read_at,deleted_at)
            SELECT {user_id}::bigint, 'incoming_letter', id, 1, {deleted}, CURRENT_TIMESTAMP,
              CASE WHEN {delete} THEN CURRENT_TIMESTAMP ELSE NULL END
            FROM incoming_letters WHERE LOWER(division_scope)={division} OR division_scope='All Divisi'
              OR ({management} AND division_scope='All Divisi Manajemen')
            UNION ALL
            SELECT {user_id}::bigint, 'meeting_minutes', id, 1, {deleted}, CURRENT_TIMESTAMP,
              CASE WHEN {delete} THEN CURRENT_TIMESTAMP ELSE NULL END
            FROM meeting_minutes WHERE LOWER(division_scope)={division} OR division_scope='All Divisi'
              OR ({management} AND division_scope='All Divisi Manajemen')
            ON CONFLICT (user_id,item_type,item_id) DO UPDATE SET is_read=1,
              is_deleted=CASE WHEN {delete} THEN 1 ELSE user_inbox_state.is_deleted END,
              read_at=CASE WHEN {delete} THEN COALESCE(user_inbox_state.read_at,CURRENT_TIMESTAMP)
                ELSE CURRENT_TIMESTAMP END,
              deleted_at=CASE WHEN {delete} THEN CURRENT_TIMESTAMP ELSE user_inbox_state.deleted_at END"#
        )
        .statement()
        .await?;
        Ok(())
    })
    .await
}

pub async fn read(
    Authenticated(user): Authenticated<UserRh>,
    Params((kind, id)): Params<(String, i64)>,
) -> laravel::Result<Redirect> {
    change(&user, Some((&kind, id)), false).await?;
    Ok(Redirect::back())
}

pub async fn destroy(
    Authenticated(user): Authenticated<UserRh>,
    Params((kind, id)): Params<(String, i64)>,
) -> laravel::Result<Redirect> {
    change(&user, Some((&kind, id)), true).await?;
    Ok(Redirect::back())
}

pub async fn read_all(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Redirect> {
    change(&user, None, false).await?;
    Ok(Redirect::back())
}

pub async fn destroy_all(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Redirect> {
    change(&user, None, true).await?;
    Ok(Redirect::back())
}

use laravel::db;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde::Serialize;

use crate::models::User;

#[derive(Serialize)]
pub struct InboxListResponse {
    unread: i64,
    items: Vec<InboxListItem>,
}

#[derive(Serialize, laravel::db::FromRow)]
pub struct InboxListItem {
    id: i64,
    item_id: i64,
    source_type: String,
    title: String,
    message: String,
    is_read: i64,
    created_at: String,
    created_at_label: String,
    delete_label: String,
    badge: String,
}

pub async fn index(Authenticated(user): Authenticated<User>) -> laravel::Result<Json<InboxListResponse>> {
    if user.id <= 0 || !table_exists("user_inbox").await? {
        return Ok(Json(InboxListResponse {
            unread: 0,
            items: Vec::new(),
        }));
    }

    let user_id = user.id;
    db::query!("UPDATE user_inbox SET is_read = 1 WHERE user_id = {user_id} AND is_read = 0 AND created_at <= (NOW() - INTERVAL 14 DAY)")
        .update().await?;
    db::query!("DELETE FROM user_inbox WHERE user_id = {user_id} AND created_at <= (NOW() - INTERVAL 28 DAY) AND type IS NOT NULL AND type NOT IN ('disciplinary_case', 'disciplinary_reduction', 'disciplinary_warning_letter')")
        .delete().await?;

    let items: Vec<InboxListItem> = db::query!("SELECT id, id AS item_id, 'user_inbox' AS source_type, title, message, COALESCE(is_read, 0) AS is_read, COALESCE(CAST(created_at AS CHAR), '') AS created_at, COALESCE(DATE_FORMAT(created_at, '%d %b %Y %H:%i WIB'), '') AS created_at_label, 'Hapus' AS delete_label, CASE WHEN LOWER(TRIM(COALESCE(type, 'system'))) = 'birthday_evening' THEN 'ULANG TAHUN' ELSE 'SYSTEM' END AS badge FROM user_inbox WHERE user_id = {user_id} ORDER BY created_at DESC LIMIT 30")
        .select_as().await?;
    let unread = items.iter().filter(|item| item.is_read == 0).count() as i64;
    Ok(Json(InboxListResponse { unread, items }))
}

#[laravel::input]
#[validate(authenticated)]
pub struct DeleteInboxRequest {
    item_id: Option<i64>,
    id: Option<i64>,
    source_type: Option<String>,
    bulk_action: Option<String>,
}

#[derive(Serialize)]
pub struct DeleteInboxResponse {
    success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<&'static str>,
}

pub async fn delete(
    Authenticated(user): Authenticated<User>,
    input: ValidRequest<DeleteInboxRequest>,
) -> laravel::Result<Json<DeleteInboxResponse>> {
    let (form, _) = input.into_parts();
    let user_id = user.id;
    let response = |success, message| Json(DeleteInboxResponse { success, message });

    if user_id <= 0 {
        return Ok(response(false, None));
    }

    let source_type = form.source_type.as_deref().unwrap_or("user_inbox").trim();
    if form.bulk_action.as_deref() == Some("delete_all") {
        delete_all(user_id, user.division.as_deref().unwrap_or_default()).await?;
        return Ok(response(true, None));
    }

    let item_id = form.item_id.or(form.id).unwrap_or_default();
    if item_id <= 0 {
        return Ok(response(false, None));
    }

    if source_type == "user_inbox" {
        db::query!("DELETE FROM user_inbox WHERE id = {item_id} AND user_id = {user_id}")
            .delete()
            .await?;
        return Ok(response(true, None));
    }

    if !table_exists("user_inbox_state").await? {
        return Ok(response(false, Some("Tabel user_inbox_state belum tersedia.")));
    }
    if !matches!(source_type, "incoming_letter" | "meeting_minutes") {
        return Ok(response(false, None));
    }

    db::query!(
        "INSERT INTO user_inbox_state (user_id, item_type, item_id, is_read, is_deleted, read_at, deleted_at) VALUES ({user_id}, {source_type}, {item_id}, 1, 1, NOW(), NOW()) ON DUPLICATE KEY UPDATE is_read = 1, is_deleted = 1, read_at = COALESCE(read_at, NOW()), deleted_at = NOW()"
    )
    .insert()
    .await?;
    Ok(response(true, None))
}

#[laravel::input]
#[validate(authenticated)]
pub struct ReadInboxRequest {
    item_id: Option<i64>,
    id: Option<i64>,
    source_type: Option<String>,
    bulk_action: Option<String>,
}

pub async fn mark_read(
    Authenticated(user): Authenticated<User>,
    input: ValidRequest<ReadInboxRequest>,
) -> laravel::Result<Json<DeleteInboxResponse>> {
    let (form, _) = input.into_parts();
    let response = |success, message| Json(DeleteInboxResponse { success, message });
    if user.id <= 0 {
        return Ok(response(false, None));
    }

    let source_type = form.source_type.as_deref().unwrap_or("user_inbox").trim();
    if form.bulk_action.as_deref() == Some("mark_all") {
        mark_all_read(user.id, user.division.as_deref().unwrap_or_default()).await?;
        return Ok(response(true, None));
    }

    let item_id = form.item_id.or(form.id).unwrap_or_default();
    if item_id <= 0 {
        return Ok(response(false, None));
    }
    if source_type == "user_inbox" {
        db::query!("UPDATE user_inbox SET is_read = 1 WHERE id = {item_id} AND user_id = {user.id}")
            .update()
            .await?;
        return Ok(response(true, None));
    }
    if !table_exists("user_inbox_state").await? {
        return Ok(response(false, Some("Tabel user_inbox_state belum tersedia.")));
    }
    if !matches!(source_type, "incoming_letter" | "meeting_minutes") {
        return Ok(response(false, None));
    }

    db::query!(
        "INSERT INTO user_inbox_state (user_id, item_type, item_id, is_read, is_deleted, read_at, deleted_at) VALUES ({user.id}, {source_type}, {item_id}, 1, 0, NOW(), NULL) ON DUPLICATE KEY UPDATE is_read = 1, read_at = NOW()"
    )
    .insert()
    .await?;
    Ok(response(true, None))
}

async fn mark_all_read(user_id: i64, division: &str) -> laravel::Result<()> {
    let connection = db::default_connection()?;
    connection
        .transaction(async |tx| {
            if table_exists_in(tx, "user_inbox_state").await? {
                let normalized_division = normalize_division(division);
                let management = !normalized_division.is_empty() && normalized_division != "Medis";

                if table_exists_in(tx, "incoming_letters").await? {
                    if column_exists_in(tx, "incoming_letters", "division_scope").await? {
                        if management {
                            db::query!(tx, "INSERT INTO user_inbox_state (user_id, item_type, item_id, is_read, is_deleted, read_at, deleted_at) SELECT {user_id}, 'incoming_letter', l.id, 1, 0, NOW(), NULL FROM incoming_letters l WHERE l.division_scope IN ('All Divisi', 'All Divisi Manajemen', {normalized_division}) ON DUPLICATE KEY UPDATE is_read = 1, read_at = NOW()")
                                .insert().await?;
                        } else {
                            db::query!(tx, "INSERT INTO user_inbox_state (user_id, item_type, item_id, is_read, is_deleted, read_at, deleted_at) SELECT {user_id}, 'incoming_letter', l.id, 1, 0, NOW(), NULL FROM incoming_letters l WHERE l.division_scope IN ('All Divisi', {normalized_division}) ON DUPLICATE KEY UPDATE is_read = 1, read_at = NOW()")
                                .insert().await?;
                        }
                    } else if column_exists_in(tx, "incoming_letters", "target_user_id").await? {
                        db::query!(tx, "INSERT INTO user_inbox_state (user_id, item_type, item_id, is_read, is_deleted, read_at, deleted_at) SELECT {user_id}, 'incoming_letter', l.id, 1, 0, NOW(), NULL FROM incoming_letters l WHERE l.target_user_id = {user_id} ON DUPLICATE KEY UPDATE is_read = 1, read_at = NOW()")
                            .insert().await?;
                    }
                }

                if table_exists_in(tx, "meeting_minutes").await?
                    && column_exists_in(tx, "meeting_minutes", "division_scope").await?
                {
                    if management {
                        db::query!(tx, "INSERT INTO user_inbox_state (user_id, item_type, item_id, is_read, is_deleted, read_at, deleted_at) SELECT {user_id}, 'meeting_minutes', m.id, 1, 0, NOW(), NULL FROM meeting_minutes m WHERE m.division_scope IN ('All Divisi', 'All Divisi Manajemen', {normalized_division}) ON DUPLICATE KEY UPDATE is_read = 1, read_at = NOW()")
                            .insert().await?;
                    } else {
                        db::query!(tx, "INSERT INTO user_inbox_state (user_id, item_type, item_id, is_read, is_deleted, read_at, deleted_at) SELECT {user_id}, 'meeting_minutes', m.id, 1, 0, NOW(), NULL FROM meeting_minutes m WHERE m.division_scope IN ('All Divisi', {normalized_division}) ON DUPLICATE KEY UPDATE is_read = 1, read_at = NOW()")
                            .insert().await?;
                    }
                }
            }

            db::query!(tx, "UPDATE user_inbox SET is_read = 1 WHERE user_id = {user_id}")
                .update()
                .await?;
            Ok(())
        })
        .await
}

async fn delete_all(user_id: i64, division: &str) -> laravel::Result<()> {
    let connection = db::default_connection()?;
    connection
        .transaction(async |tx| {
            db::query!(tx, "DELETE FROM user_inbox WHERE user_id = {user_id}")
                .delete()
                .await?;

            if !table_exists_in(tx, "user_inbox_state").await? {
                return Ok(());
            }

            let normalized_division = normalize_division(division);
            let management = !normalized_division.is_empty() && normalized_division != "Medis";

            if table_exists_in(tx, "incoming_letters").await? {
                if column_exists_in(tx, "incoming_letters", "division_scope").await? {
                    if management {
                        db::query!(tx, "INSERT INTO user_inbox_state (user_id, item_type, item_id, is_read, is_deleted, read_at, deleted_at) SELECT {user_id}, 'incoming_letter', l.id, 1, 1, NOW(), NOW() FROM incoming_letters l WHERE l.division_scope IN ('All Divisi', 'All Divisi Manajemen', {normalized_division}) ON DUPLICATE KEY UPDATE is_read = 1, is_deleted = 1, read_at = COALESCE(user_inbox_state.read_at, NOW()), deleted_at = NOW()")
                            .insert().await?;
                    } else {
                        db::query!(tx, "INSERT INTO user_inbox_state (user_id, item_type, item_id, is_read, is_deleted, read_at, deleted_at) SELECT {user_id}, 'incoming_letter', l.id, 1, 1, NOW(), NOW() FROM incoming_letters l WHERE l.division_scope IN ('All Divisi', {normalized_division}) ON DUPLICATE KEY UPDATE is_read = 1, is_deleted = 1, read_at = COALESCE(user_inbox_state.read_at, NOW()), deleted_at = NOW()")
                            .insert().await?;
                    }
                } else {
                    db::query!(tx, "INSERT INTO user_inbox_state (user_id, item_type, item_id, is_read, is_deleted, read_at, deleted_at) SELECT {user_id}, 'incoming_letter', l.id, 1, 1, NOW(), NOW() FROM incoming_letters l WHERE l.target_user_id = {user_id} ON DUPLICATE KEY UPDATE is_read = 1, is_deleted = 1, read_at = COALESCE(user_inbox_state.read_at, NOW()), deleted_at = NOW()")
                        .insert().await?;
                }
            }

            if table_exists_in(tx, "meeting_minutes").await?
                && column_exists_in(tx, "meeting_minutes", "division_scope").await?
            {
                if management {
                    db::query!(tx, "INSERT INTO user_inbox_state (user_id, item_type, item_id, is_read, is_deleted, read_at, deleted_at) SELECT {user_id}, 'meeting_minutes', m.id, 1, 1, NOW(), NOW() FROM meeting_minutes m WHERE m.division_scope IN ('All Divisi', 'All Divisi Manajemen', {normalized_division}) ON DUPLICATE KEY UPDATE is_read = 1, is_deleted = 1, read_at = COALESCE(user_inbox_state.read_at, NOW()), deleted_at = NOW()")
                        .insert().await?;
                } else {
                    db::query!(tx, "INSERT INTO user_inbox_state (user_id, item_type, item_id, is_read, is_deleted, read_at, deleted_at) SELECT {user_id}, 'meeting_minutes', m.id, 1, 1, NOW(), NOW() FROM meeting_minutes m WHERE m.division_scope IN ('All Divisi', {normalized_division}) ON DUPLICATE KEY UPDATE is_read = 1, is_deleted = 1, read_at = COALESCE(user_inbox_state.read_at, NOW()), deleted_at = NOW()")
                        .insert().await?;
                }
            }
            Ok(())
        })
        .await
}

fn normalize_division(value: &str) -> String {
    let raw = value.split_whitespace().collect::<Vec<_>>().join(" ");
    match raw.to_ascii_lowercase().as_str() {
        "medis" | "medical" | "devisi medis" | "divisi medis" | "division medis" => "Medis".to_owned(),
        "executive" | "devisi executive" | "divisi executive" | "division executive" => "Executive".to_owned(),
        "secretary" | "sekertaris" | "sekretaris" | "devisi sekertaris" | "divisi sekertaris"
        | "division secretary" => "Secretary".to_owned(),
        "human capital" | "devisi human capital" | "divisi human capital" | "division human capital" => {
            "Human Capital".to_owned()
        }
        "human resource" | "devisi human resource" | "divisi human resource" | "division human resource" => {
            "Human Resource".to_owned()
        }
        "disciplinary committee"
        | "discipline committee"
        | "disiplin committee"
        | "disiplin committe"
        | "deivisi disiplin committe"
        | "devisi disiplin committe"
        | "divisi disiplin committe"
        | "division disciplinary committee" => "Disciplinary Committee".to_owned(),
        "general affair" | "devisi general affair" | "divisi general affair" | "division general affair" => {
            "General Affair".to_owned()
        }
        "medical affair"
        | "devisi medical affair"
        | "divisi medical affair"
        | "division medical affair"
        | "specialist medical authority"
        | "devisi specialist medical authority"
        | "divisi specialist medical authority"
        | "division specialist medical authority" => "Medical Affair".to_owned(),
        "forensic" | "forensik" | "devisi forensic" | "divisi forensic" | "division forensic" => "Forensic".to_owned(),
        _ => raw,
    }
}

async fn table_exists(table: &str) -> laravel::Result<bool> {
    let count: i64 = db::query!("SELECT COUNT(*) AS total FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name = {table}")
        .scalar().await?.unwrap_or_default();
    Ok(count > 0)
}

async fn table_exists_in(tx: &mut laravel::db::AnyTransaction<'_>, table: &str) -> laravel::Result<bool> {
    let count: i64 = db::query!(tx, "SELECT COUNT(*) AS total FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name = {table}")
        .scalar().await?.unwrap_or_default();
    Ok(count > 0)
}

async fn column_exists_in(
    tx: &mut laravel::db::AnyTransaction<'_>,
    table: &str,
    column: &str,
) -> laravel::Result<bool> {
    let count: i64 = db::query!(tx, "SELECT COUNT(*) AS total FROM information_schema.columns WHERE table_schema = DATABASE() AND table_name = {table} AND column_name = {column}")
        .scalar().await?.unwrap_or_default();
    Ok(count > 0)
}

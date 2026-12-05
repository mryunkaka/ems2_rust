use laravel::db;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde::Serialize;
use serde_json::Value;

use crate::models::User;

#[derive(Serialize)]
pub struct InboxListResponse {
    unread: i64,
    items: Vec<InboxListItem>,
}

#[derive(Serialize)]
pub struct InboxListItem {
    id: Value,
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

#[derive(laravel::db::FromRow)]
struct PersonalInboxRow {
    id: i64,
    title: String,
    message: String,
    is_read: i64,
    created_at: String,
    created_at_label: String,
    badge: String,
}

#[derive(laravel::db::FromRow)]
struct IncomingLetterRow {
    id: i64,
    letter_code: Option<String>,
    institution_name: Option<String>,
    sender_name: Option<String>,
    sender_phone: Option<String>,
    meeting_topic: Option<String>,
    appointment_date: Option<String>,
    appointment_time: Option<String>,
    target_name_snapshot: Option<String>,
    target_role_snapshot: Option<String>,
    notes: Option<String>,
    division_scope: Option<String>,
    created_at: String,
    is_read: i64,
}

#[derive(laravel::db::FromRow)]
struct MeetingMinutesRow {
    id: i64,
    meeting_title: Option<String>,
    meeting_date: Option<String>,
    meeting_time: Option<String>,
    participants: Option<String>,
    summary: Option<String>,
    decisions: Option<String>,
    follow_up: Option<String>,
    division_scope: Option<String>,
    created_at: String,
    is_read: i64,
}

pub async fn index(Authenticated(user): Authenticated<User>) -> laravel::Result<Json<InboxListResponse>> {
    if user.id <= 0 {
        return Ok(Json(InboxListResponse {
            unread: 0,
            items: Vec::new(),
        }));
    }

    let user_id = user.id;
    let mut items = Vec::new();
    if table_exists("user_inbox").await? {
        db::query!("UPDATE user_inbox SET is_read = 1 WHERE user_id = {user_id} AND is_read = 0 AND created_at <= (NOW() - INTERVAL 14 DAY)")
            .update().await?;
        db::query!("DELETE FROM user_inbox WHERE user_id = {user_id} AND created_at <= (NOW() - INTERVAL 28 DAY) AND type IS NOT NULL AND type NOT IN ('disciplinary_case', 'disciplinary_reduction', 'disciplinary_warning_letter')")
            .delete().await?;

        let rows: Vec<PersonalInboxRow> = db::query!("SELECT id, title, message, COALESCE(is_read, 0) AS is_read, COALESCE(CAST(created_at AS CHAR), '') AS created_at, COALESCE(DATE_FORMAT(created_at, '%d %b %Y %H:%i WIB'), '') AS created_at_label, CASE WHEN LOWER(TRIM(COALESCE(type, 'system'))) = 'birthday_evening' THEN 'ULANG TAHUN' ELSE 'SYSTEM' END AS badge FROM user_inbox WHERE user_id = {user_id} ORDER BY created_at DESC LIMIT 30")
            .select_as().await?;
        items.extend(rows.into_iter().map(|row| InboxListItem {
            id: Value::from(row.id),
            item_id: row.id,
            source_type: "user_inbox".to_owned(),
            title: row.title,
            message: row.message,
            is_read: row.is_read,
            created_at: row.created_at,
            created_at_label: row.created_at_label,
            delete_label: "Hapus".to_owned(),
            badge: row.badge,
        }));
    }

    if table_exists("user_inbox_state").await? {
        let division = normalize_division(user.division.as_deref().unwrap_or_default());
        let management = !division.is_empty() && division != "Medis";
        if table_exists("incoming_letters").await? {
            let has_scope = column_exists("incoming_letters", "division_scope").await?;
            if has_scope {
                if management {
                    db::query!("INSERT INTO user_inbox_state (user_id, item_type, item_id, is_read, is_deleted, read_at, deleted_at) SELECT {user_id}, 'incoming_letter', l.id, 1, 0, NOW(), NULL FROM incoming_letters l LEFT JOIN user_inbox_state s ON s.user_id = {user_id} AND s.item_type = 'incoming_letter' AND s.item_id = l.id WHERE l.division_scope IN ('All Divisi', 'All Divisi Manajemen', {division}) AND COALESCE(s.is_deleted, 0) = 0 AND l.submitted_at <= (NOW() - INTERVAL 14 DAY) ON DUPLICATE KEY UPDATE is_read = 1, read_at = COALESCE(user_inbox_state.read_at, NOW())")
                        .insert().await?;
                } else {
                    db::query!("INSERT INTO user_inbox_state (user_id, item_type, item_id, is_read, is_deleted, read_at, deleted_at) SELECT {user_id}, 'incoming_letter', l.id, 1, 0, NOW(), NULL FROM incoming_letters l LEFT JOIN user_inbox_state s ON s.user_id = {user_id} AND s.item_type = 'incoming_letter' AND s.item_id = l.id WHERE l.division_scope IN ('All Divisi', {division}) AND COALESCE(s.is_deleted, 0) = 0 AND l.submitted_at <= (NOW() - INTERVAL 14 DAY) ON DUPLICATE KEY UPDATE is_read = 1, read_at = COALESCE(user_inbox_state.read_at, NOW())")
                        .insert().await?;
                }
            } else {
                db::query!("INSERT INTO user_inbox_state (user_id, item_type, item_id, is_read, is_deleted, read_at, deleted_at) SELECT {user_id}, 'incoming_letter', l.id, 1, 0, NOW(), NULL FROM incoming_letters l LEFT JOIN user_inbox_state s ON s.user_id = {user_id} AND s.item_type = 'incoming_letter' AND s.item_id = l.id WHERE l.target_user_id = {user_id} AND COALESCE(s.is_deleted, 0) = 0 AND l.submitted_at <= (NOW() - INTERVAL 14 DAY) ON DUPLICATE KEY UPDATE is_read = 1, read_at = COALESCE(user_inbox_state.read_at, NOW())")
                    .insert().await?;
            }
            let rows: Vec<IncomingLetterRow> = if has_scope {
                if management {
                    db::query!("SELECT l.id, l.letter_code, l.institution_name, l.sender_name, l.sender_phone, l.meeting_topic, CAST(l.appointment_date AS CHAR) AS appointment_date, CAST(l.appointment_time AS CHAR) AS appointment_time, l.target_name_snapshot, l.target_role_snapshot, l.notes, l.division_scope, COALESCE(CAST(l.submitted_at AS CHAR), '') AS created_at, COALESCE(s.is_read, 0) AS is_read FROM incoming_letters l LEFT JOIN user_inbox_state s ON s.user_id = {user_id} AND s.item_type = 'incoming_letter' AND s.item_id = l.id WHERE l.division_scope IN ('All Divisi', 'All Divisi Manajemen', {division}) AND COALESCE(s.is_deleted, 0) = 0 ORDER BY l.submitted_at DESC LIMIT 20")
                        .select_as().await?
                } else {
                    db::query!("SELECT l.id, l.letter_code, l.institution_name, l.sender_name, l.sender_phone, l.meeting_topic, CAST(l.appointment_date AS CHAR) AS appointment_date, CAST(l.appointment_time AS CHAR) AS appointment_time, l.target_name_snapshot, l.target_role_snapshot, l.notes, l.division_scope, COALESCE(CAST(l.submitted_at AS CHAR), '') AS created_at, COALESCE(s.is_read, 0) AS is_read FROM incoming_letters l LEFT JOIN user_inbox_state s ON s.user_id = {user_id} AND s.item_type = 'incoming_letter' AND s.item_id = l.id WHERE l.division_scope IN ('All Divisi', {division}) AND COALESCE(s.is_deleted, 0) = 0 ORDER BY l.submitted_at DESC LIMIT 20")
                        .select_as().await?
                }
            } else {
                db::query!("SELECT l.id, l.letter_code, l.institution_name, l.sender_name, l.sender_phone, l.meeting_topic, CAST(l.appointment_date AS CHAR) AS appointment_date, CAST(l.appointment_time AS CHAR) AS appointment_time, l.target_name_snapshot, l.target_role_snapshot, l.notes, 'All Divisi' AS division_scope, COALESCE(CAST(l.submitted_at AS CHAR), '') AS created_at, COALESCE(s.is_read, 0) AS is_read FROM incoming_letters l LEFT JOIN user_inbox_state s ON s.user_id = {user_id} AND s.item_type = 'incoming_letter' AND s.item_id = l.id WHERE l.target_user_id = {user_id} AND COALESCE(s.is_deleted, 0) = 0 ORDER BY l.submitted_at DESC LIMIT 20")
                    .select_as().await?
            };
            items.extend(rows.into_iter().map(|row| {
                let id = row.id;
                InboxListItem {
                    id: Value::from(format!("incoming_letter:{id}")),
                    item_id: id,
                    source_type: "incoming_letter".to_owned(),
                    title: format!("Surat Masuk: {}", text_value(row.institution_name.as_deref(), "-")),
                    message: incoming_letter_message(&row),
                    is_read: row.is_read,
                    created_at_label: date_label(&row.created_at),
                    created_at: row.created_at,
                    delete_label: "Sembunyikan".to_owned(),
                    badge: "SURAT MASUK".to_owned(),
                }
            }));
        }

        if table_exists("meeting_minutes").await? && column_exists("meeting_minutes", "division_scope").await? {
            if management {
                db::query!("INSERT INTO user_inbox_state (user_id, item_type, item_id, is_read, is_deleted, read_at, deleted_at) SELECT {user_id}, 'meeting_minutes', m.id, 1, 0, NOW(), NULL FROM meeting_minutes m LEFT JOIN user_inbox_state s ON s.user_id = {user_id} AND s.item_type = 'meeting_minutes' AND s.item_id = m.id WHERE m.division_scope IN ('All Divisi', 'All Divisi Manajemen', {division}) AND COALESCE(s.is_deleted, 0) = 0 AND m.created_at <= (NOW() - INTERVAL 14 DAY) ON DUPLICATE KEY UPDATE is_read = 1, read_at = COALESCE(user_inbox_state.read_at, NOW())")
                    .insert().await?;
            } else {
                db::query!("INSERT INTO user_inbox_state (user_id, item_type, item_id, is_read, is_deleted, read_at, deleted_at) SELECT {user_id}, 'meeting_minutes', m.id, 1, 0, NOW(), NULL FROM meeting_minutes m LEFT JOIN user_inbox_state s ON s.user_id = {user_id} AND s.item_type = 'meeting_minutes' AND s.item_id = m.id WHERE m.division_scope IN ('All Divisi', {division}) AND COALESCE(s.is_deleted, 0) = 0 AND m.created_at <= (NOW() - INTERVAL 14 DAY) ON DUPLICATE KEY UPDATE is_read = 1, read_at = COALESCE(user_inbox_state.read_at, NOW())")
                    .insert().await?;
            }
            let rows: Vec<MeetingMinutesRow> = if management {
                db::query!("SELECT m.id, m.meeting_title, CAST(m.meeting_date AS CHAR) AS meeting_date, CAST(m.meeting_time AS CHAR) AS meeting_time, m.participants, m.summary, m.decisions, m.follow_up, m.division_scope, COALESCE(CAST(m.created_at AS CHAR), '') AS created_at, COALESCE(s.is_read, 0) AS is_read FROM meeting_minutes m LEFT JOIN user_inbox_state s ON s.user_id = {user_id} AND s.item_type = 'meeting_minutes' AND s.item_id = m.id WHERE m.division_scope IN ('All Divisi', 'All Divisi Manajemen', {division}) AND COALESCE(s.is_deleted, 0) = 0 ORDER BY m.created_at DESC LIMIT 20")
                    .select_as().await?
            } else {
                db::query!("SELECT m.id, m.meeting_title, CAST(m.meeting_date AS CHAR) AS meeting_date, CAST(m.meeting_time AS CHAR) AS meeting_time, m.participants, m.summary, m.decisions, m.follow_up, m.division_scope, COALESCE(CAST(m.created_at AS CHAR), '') AS created_at, COALESCE(s.is_read, 0) AS is_read FROM meeting_minutes m LEFT JOIN user_inbox_state s ON s.user_id = {user_id} AND s.item_type = 'meeting_minutes' AND s.item_id = m.id WHERE m.division_scope IN ('All Divisi', {division}) AND COALESCE(s.is_deleted, 0) = 0 ORDER BY m.created_at DESC LIMIT 20")
                    .select_as().await?
            };
            items.extend(rows.into_iter().map(|row| {
                let id = row.id;
                InboxListItem {
                    id: Value::from(format!("meeting_minutes:{id}")),
                    item_id: id,
                    source_type: "meeting_minutes".to_owned(),
                    title: format!("Notulen: {}", text_value(row.meeting_title.as_deref(), "-")),
                    message: meeting_minutes_message(&row),
                    is_read: row.is_read,
                    created_at_label: date_label(&row.created_at),
                    created_at: row.created_at,
                    delete_label: "Sembunyikan".to_owned(),
                    badge: "NOTULEN".to_owned(),
                }
            }));
        }
    }

    items.sort_by(|left, right| right.created_at.cmp(&left.created_at));
    items.truncate(30);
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

fn text_value(value: Option<&str>, fallback: &str) -> String {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(fallback)
        .to_owned()
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#039;")
}

fn html_field(label: &str, value: Option<&str>) -> String {
    format!(
        "<div class=\"card\"><div class=\"meta-text-xs mb-2\">{}</div><div class=\"text-sm text-slate-700 whitespace-pre-line\">{}</div></div>",
        escape_html(label),
        escape_html(&text_value(value, "-"))
    )
}

fn incoming_letter_message(row: &IncomingLetterRow) -> String {
    format!(
        "<div class=\"space-y-3\">{}{}{}{}{}{}{}{}{}{}</div>",
        html_field("Kode", row.letter_code.as_deref()),
        html_field("Divisi", row.division_scope.as_deref().or(Some("All Divisi"))),
        html_field(
            "Jadwal Temu",
            Some(&format!(
                "{} {} WIB",
                text_value(row.appointment_date.as_deref(), "-"),
                text_value(row.appointment_time.as_deref(), "-")
            ))
        ),
        html_field("Tujuan", row.target_name_snapshot.as_deref()),
        html_field("Jabatan Tujuan", row.target_role_snapshot.as_deref()),
        html_field("Instansi", row.institution_name.as_deref()),
        html_field("Pengirim", row.sender_name.as_deref()),
        html_field("Telepon Pengirim", row.sender_phone.as_deref()),
        html_field("Agenda / Keperluan", row.meeting_topic.as_deref()),
        html_field("Catatan", row.notes.as_deref())
    )
}

fn meeting_minutes_message(row: &MeetingMinutesRow) -> String {
    format!(
        "<div class=\"space-y-3\">{}{}{}{}{}{}{}{}</div>",
        html_field("Tanggal", row.meeting_date.as_deref()),
        html_field("Jam", row.meeting_time.as_deref()),
        html_field("Divisi", row.division_scope.as_deref()),
        html_field("Peserta", row.participants.as_deref()),
        html_field("Hasil Notulen", row.summary.as_deref()),
        html_field("Keputusan", row.decisions.as_deref()),
        html_field("Tindak Lanjut", row.follow_up.as_deref()),
        html_field("Judul", row.meeting_title.as_deref())
    )
}

fn date_label(value: &str) -> String {
    let Some((date, time)) = value.split_once(' ') else {
        return if value.is_empty() {
            "-".to_owned()
        } else {
            value.to_owned()
        };
    };
    let Some((year, month, day)) = date
        .split_once('-')
        .and_then(|(year, rest)| rest.split_once('-').map(|(month, day)| (year, month, day)))
    else {
        return value.to_owned();
    };
    let month = match month {
        "01" => "Jan",
        "02" => "Feb",
        "03" => "Mar",
        "04" => "Apr",
        "05" => "May",
        "06" => "Jun",
        "07" => "Jul",
        "08" => "Aug",
        "09" => "Sep",
        "10" => "Oct",
        "11" => "Nov",
        "12" => "Dec",
        _ => return value.to_owned(),
    };
    format!("{day} {month} {year} {} WIB", &time[..time.len().min(5)])
}

async fn table_exists(table: &str) -> laravel::Result<bool> {
    let count: i64 = db::query!("SELECT COUNT(*) AS total FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name = {table}")
        .scalar().await?.unwrap_or_default();
    Ok(count > 0)
}

async fn column_exists(table: &str, column: &str) -> laravel::Result<bool> {
    let count: i64 = db::query!("SELECT COUNT(*) AS total FROM information_schema.columns WHERE table_schema = DATABASE() AND table_name = {table} AND column_name = {column}")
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

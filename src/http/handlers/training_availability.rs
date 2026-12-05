use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::time::Duration;

use crate::models::User;

#[derive(laravel::db::FromRow, Serialize)]
struct OnlineUser {
    id: i64,
    full_name: String,
    role: String,
    position: Option<String>,
    batch: Option<i64>,
    division: Option<String>,
    online_seconds: i64,
}

#[derive(laravel::db::FromRow, Serialize)]
struct ActiveAssignment {
    group_id: i64,
    batch: i64,
    group_code: String,
    group_name: String,
    member_role: String,
}

#[derive(laravel::db::FromRow)]
struct TrainingGroup {
    id: i64,
    batch: i64,
    target_member_count: i64,
}

#[derive(laravel::db::FromRow)]
struct GroupMember {
    group_id: i64,
    user_id: i64,
    member_role: String,
    jenis_kelamin: Option<String>,
}

#[derive(laravel::db::FromRow)]
struct OnlineCandidate {
    id: i64,
    batch: Option<i64>,
    jenis_kelamin: Option<String>,
}

#[laravel::query]
pub struct AvailableManagerQuery {
    q: Option<String>,
    unit_code: Option<String>,
}

#[derive(laravel::db::FromRow, Serialize)]
struct AvailableManager {
    id: i64,
    full_name: String,
    role: String,
    position: Option<String>,
    division: Option<String>,
    batch: Option<i64>,
}

pub async fn search_available_managers(
    auth: laravel::auth::Auth<User>,
    Query(query): Query<AvailableManagerQuery>,
    request: Request,
) -> Response {
    let Ok(Some(user)) = auth.user().await else {
        return Json(serde_json::json!({
            "success": false,
            "message": "Unauthorized",
        }))
        .into_response()
        .with_status(StatusCode::UNAUTHORIZED);
    };

    let key = format!(
        "ems2:request:search_available_managers:user:{}:ip:{}",
        user.id,
        request.ip()
    );
    let limit = Limit::per(20, Duration::from_secs(60));
    match rate_limit::attempt(&key, limit).await {
        Ok(Ok(_)) => {}
        Ok(Err(blocked)) => {
            let retry_after: Duration = blocked.retry_after().into();
            let retry_after = retry_after.as_secs().max(1);
            return Json(serde_json::json!({
                "success": false,
                "message": "Pencarian terlalu sering. Coba lagi nanti.",
                "retry_after": retry_after,
            }))
            .into_response()
            .with_status(StatusCode::TOO_MANY_REQUESTS)
            .with_header("retry-after", retry_after.to_string());
        }
        Err(_) => {
            tracing::error!("Available manager search rate-limit check failed; details redacted.");
            return Json(serde_json::json!({
                "success": false,
                "message": "Pencarian sementara tidak tersedia.",
            }))
            .into_response()
            .with_status(StatusCode::SERVICE_UNAVAILABLE);
        }
    }

    if !matches!(tables_ready().await, Ok(true)) {
        return Json(Vec::<AvailableManager>::new()).into_response();
    }
    let search = query.q.unwrap_or_default().trim().to_owned();
    if search.chars().count() < 2 {
        return Json(Vec::<AvailableManager>::new()).into_response();
    }
    let unit_code = crate::http::handlers::auth::normalize_unit(query.unit_code.as_deref().unwrap_or("roxwood"));
    let pattern = format!("%{search}%");
    let rows: laravel::Result<Vec<AvailableManager>> = laravel::db::query!(
        "SELECT ur.id, ur.full_name, ur.role, ur.position, ur.division, ur.batch FROM user_rh ur INNER JOIN training_user_availability tua ON tua.user_id = ur.id WHERE tua.status = 'online' AND ur.is_active = 1 AND ur.role <> 'Staff' AND COALESCE(ur.unit_code, 'roxwood') = {unit_code} AND (LOWER(ur.full_name) LIKE LOWER({pattern}) OR LOWER(COALESCE(ur.position, '')) LIKE LOWER({pattern}) OR LOWER(COALESCE(ur.division, '')) LIKE LOWER({pattern})) ORDER BY ur.full_name ASC LIMIT 10"
    )
    .select_as()
    .await;

    match rows {
        Ok(rows) => Json(
            rows.into_iter()
                .map(|mut row| {
                    row.role = manager_role_label(&row.role);
                    row.position = Some(manager_position_label(row.position.as_deref().unwrap_or_default()));
                    row.division = Some(manager_division_label(row.division.as_deref()));
                    row
                })
                .collect::<Vec<_>>(),
        )
        .into_response(),
        Err(error) => {
            tracing::error!(error = %error, "Available manager search failed");
            Json(serde_json::json!({ "success": false, "message": "Pencarian gagal." }))
                .into_response()
                .with_status(StatusCode::SERVICE_UNAVAILABLE)
        }
    }
}

fn manager_role_label(role: &str) -> String {
    let normalized = role.trim().to_ascii_lowercase();
    match normalized.as_str() {
        "staff" => "Staff".to_owned(),
        "interviewer & trainer" | "interviewer and trainer" | "interviewer trainer" | "i&t" | "i & t" | "it" => {
            "Interviewer & Trainer".to_owned()
        }
        "probation manager" | "probation_manager" => "Probation Manager".to_owned(),
        "staff manager" | "assistant manager" | "assisten manager" => "Assisten Manager".to_owned(),
        "lead manager" => "Lead Manager".to_owned(),
        "manager" | "head manager" => "Head Manager".to_owned(),
        "vice director" => "Vice Director".to_owned(),
        "director" => "Director".to_owned(),
        _ => role
            .split_whitespace()
            .map(|part| {
                let mut chars = part.chars();
                chars
                    .next()
                    .map(|first| first.to_uppercase().to_string() + chars.as_str())
                    .unwrap_or_default()
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}

fn manager_position_label(position: &str) -> String {
    match crate::http::handlers::auth::normalize_position(Some(position)).as_str() {
        "trainee" => "Trainee".to_owned(),
        "paramedic" => "Paramedic".to_owned(),
        "co_asst" => "Co. Asst".to_owned(),
        "general_practitioner" => "Dokter Umum".to_owned(),
        "specialist" => "Dokter Spesialis".to_owned(),
        "" => "-".to_owned(),
        _ => position.to_owned(),
    }
}

fn manager_division_label(division: Option<&str>) -> String {
    let raw = division.unwrap_or_default().trim();
    let normalized = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    match normalized.as_str() {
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
        _ => raw.to_owned(),
    }
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    session: Session,
) -> laravel::Result<Json<serde_json::Value>> {
    if !tables_ready().await? {
        return Ok(Json(serde_json::json!({
            "success": true,
            "available": false,
            "message": "Modul availability belum dikonfigurasi pada database ini.",
            "status": "offline",
            "online_users": [],
            "assignments": [],
        })));
    }

    let user_id = user.id;
    let unit = effective_unit(&user, &session);
    if table_exists("training_groups").await? && table_exists("training_group_members").await? {
        laravel::db::transaction(async |tx| {
            auto_fill_groups(tx, unit).await?;
            Ok(())
        })
        .await?;
    }
    let status = laravel::db::query!("SELECT status FROM training_user_availability WHERE user_id = {user_id} LIMIT 1")
        .scalar::<String>()
        .await?
        .unwrap_or_else(|| "offline".to_owned());
    let online_users: Vec<OnlineUser> = laravel::db::query!(
        "SELECT ur.id, ur.full_name, ur.role, ur.position, ur.batch, ur.division, COALESCE((SELECT TIMESTAMPDIFF(SECOND, session_start, CURRENT_TIMESTAMP) FROM training_user_availability_sessions WHERE user_id = ur.id AND session_end IS NULL ORDER BY session_start DESC LIMIT 1), 0) AS online_seconds FROM user_rh ur INNER JOIN training_user_availability tua ON tua.user_id = ur.id WHERE tua.status = 'online' AND ur.is_active = 1 AND COALESCE(ur.unit_code, 'roxwood') = {unit} ORDER BY ur.role DESC, ur.full_name ASC"
    )
    .select_as()
    .await?;
    let assignments = if table_exists("training_groups").await? && table_exists("training_group_members").await? {
        laravel::db::query!(
            "SELECT tg.id AS group_id, tg.batch, tg.group_code, tg.group_name, tgm.member_role FROM training_group_members tgm INNER JOIN training_groups tg ON tg.id = tgm.group_id WHERE tgm.user_id = {user_id} AND tgm.is_active = 1 AND tg.status = 'active' ORDER BY tg.batch ASC, tg.id ASC"
        )
        .select_as::<ActiveAssignment>()
        .await?
    } else {
        Vec::new()
    };

    Ok(Json(serde_json::json!({
        "success": true,
        "available": true,
        "status": status,
        "online_users": online_users,
        "assignments": assignments,
    })))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    session: Session,
    request: Request,
) -> laravel::Result<Json<serde_json::Value>> {
    let body: serde_json::Value = request.parse()?;
    let Some(status) = body
        .get("status")
        .and_then(serde_json::Value::as_str)
        .filter(|status| is_valid_status(status))
    else {
        return Ok(Json(
            serde_json::json!({ "success": false, "message": "Status tidak valid." }),
        ));
    };
    if !tables_ready().await? {
        return Ok(Json(
            serde_json::json!({ "success": false, "message": "Tabel availability belum tersedia." }),
        ));
    }

    let user_id = user.id;
    let status = status.to_owned();
    let unit = effective_unit(&user, &session);
    laravel::db::transaction(async |tx| {
        laravel::db::query!(
            tx,
            "INSERT INTO training_user_availability (user_id, status, last_activity_at, last_confirm_at, current_session_number) VALUES ({user_id}, {status}, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, 0) ON DUPLICATE KEY UPDATE status = VALUES(status), last_activity_at = CURRENT_TIMESTAMP, last_confirm_at = CURRENT_TIMESTAMP, current_session_number = CASE WHEN VALUES(status) = 'offline' THEN 0 ELSE current_session_number END, updated_at = CURRENT_TIMESTAMP"
        )
        .insert()
        .await?;
        let locked: Option<i64> = laravel::db::query!(
            tx,
            "SELECT user_id FROM training_user_availability WHERE user_id = {user_id} FOR UPDATE"
        )
        .scalar()
        .await?;
        if locked != Some(user_id) {
            return Ok(());
        }
        if status == "online" {
            let open_session: Option<i64> = laravel::db::query!(
                tx,
                "SELECT id FROM training_user_availability_sessions WHERE user_id = {user_id} AND session_end IS NULL ORDER BY id DESC LIMIT 1 FOR UPDATE"
            )
            .scalar()
            .await?;
            if open_session.is_none() {
                let next_number: i64 = laravel::db::query!(
                    tx,
                    "SELECT COALESCE(MAX(session_number), 0) + 1 FROM training_user_availability_sessions WHERE user_id = {user_id}"
                )
                .scalar()
                .await?
                .unwrap_or(1);
                laravel::db::query!(
                    tx,
                    "INSERT INTO training_user_availability_sessions (user_id, session_start, session_number) VALUES ({user_id}, CURRENT_TIMESTAMP, {next_number})"
                )
                .insert()
                .await?;
                laravel::db::query!(
                    tx,
                    "UPDATE training_user_availability SET current_session_number = {next_number} WHERE user_id = {user_id}"
                )
                .update()
                .await?;
            }
        } else {
            laravel::db::query!(
                tx,
                "UPDATE training_user_availability_sessions SET session_end = CURRENT_TIMESTAMP, duration_seconds = GREATEST(0, TIMESTAMPDIFF(SECOND, session_start, CURRENT_TIMESTAMP)), end_reason = 'manual_offline' WHERE user_id = {user_id} AND session_end IS NULL"
            )
            .update()
            .await?;
        }
        if status == "online"
            && table_exists_on(tx, "training_groups").await?
            && table_exists_on(tx, "training_group_members").await?
        {
            auto_fill_groups(tx, unit).await?;
        }
        Ok(())
    })
    .await?;

    Ok(Json(serde_json::json!({ "success": true, "status": status })))
}

async fn tables_ready() -> laravel::Result<bool> {
    Ok(
        table_exists("training_user_availability").await?
            && table_exists("training_user_availability_sessions").await?,
    )
}

async fn table_exists(table: &str) -> laravel::Result<bool> {
    let count: i64 = laravel::db::query!(
        "SELECT COUNT(*) FROM information_schema.TABLES WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = {table}"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    Ok(count > 0)
}

async fn table_exists_on(tx: &mut laravel::db::AnyTransaction<'_>, table: &str) -> laravel::Result<bool> {
    let count: i64 = laravel::db::query!(
        tx,
        "SELECT COUNT(*) FROM information_schema.TABLES WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = {table}"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    Ok(count > 0)
}

async fn auto_fill_groups(tx: &mut laravel::db::AnyTransaction<'_>, unit: &str) -> laravel::Result<()> {
    let groups: Vec<TrainingGroup> = laravel::db::query!(
        tx,
        "SELECT id, batch, target_member_count FROM training_groups WHERE unit_code = {unit} AND status = 'active' ORDER BY batch ASC, id ASC FOR UPDATE"
    )
    .select_as()
    .await?;
    if groups.is_empty() {
        return Ok(());
    }

    let members: Vec<GroupMember> = laravel::db::query!(
        tx,
        "SELECT tgm.group_id, tgm.user_id, tgm.member_role, ur.jenis_kelamin FROM training_group_members tgm INNER JOIN training_groups tg ON tg.id = tgm.group_id INNER JOIN user_rh ur ON ur.id = tgm.user_id WHERE tg.unit_code = {unit} AND tg.status = 'active' AND tgm.is_active = 1"
    )
    .select_as()
    .await?;
    let mut assigned_trainees: HashSet<i64> = members
        .iter()
        .filter(|member| member.member_role == "trainee")
        .map(|member| member.user_id)
        .collect();
    let mut assigned_mentors: HashSet<i64> = members
        .iter()
        .filter(|member| member.member_role == "mentor")
        .map(|member| member.user_id)
        .collect();
    let mut trainees_by_group: HashMap<i64, Vec<Option<String>>> = HashMap::new();
    let mut mentors_by_group: HashMap<i64, usize> = HashMap::new();
    for member in members {
        if member.member_role == "trainee" {
            trainees_by_group
                .entry(member.group_id)
                .or_default()
                .push(member.jenis_kelamin);
        } else if member.member_role == "mentor" {
            *mentors_by_group.entry(member.group_id).or_default() += 1;
        }
    }

    let trainees: Vec<OnlineCandidate> = laravel::db::query!(
        tx,
        "SELECT ur.id, ur.batch, ur.jenis_kelamin FROM user_rh ur INNER JOIN training_user_availability tua ON tua.user_id = ur.id WHERE tua.status = 'online' AND ur.is_active = 1 AND ur.role = 'Staff' AND COALESCE(ur.unit_code, 'roxwood') = {unit} AND ur.position IN ('trainee', 'paramedic', 'co_asst') ORDER BY ur.full_name ASC"
    )
    .select_as()
    .await?;
    let mut assigned_batch: HashMap<i64, HashSet<i64>> = HashMap::new();
    for trainee in trainees.iter() {
        if let Some(batch) = trainee.batch
            && !assigned_trainees.contains(&trainee.id)
        {
            assigned_batch.entry(batch).or_default().insert(trainee.id);
        }
    }

    let batches: BTreeSet<i64> = groups.iter().map(|group| group.batch).collect();
    for batch in batches {
        let Some(candidates) = assigned_batch.get_mut(&batch) else {
            continue;
        };
        let mut ordered_groups: Vec<&TrainingGroup> = groups.iter().filter(|item| item.batch == batch).collect();
        let batch_trainees: Vec<&OnlineCandidate> = trainees
            .iter()
            .filter(|trainee| trainee.batch == Some(batch) && candidates.contains(&trainee.id))
            .collect();
        for trainee in batch_trainees {
            ordered_groups.sort_by(|left, right| {
                let left_members = trainees_by_group.get(&left.id).map(Vec::as_slice).unwrap_or_default();
                let right_members = trainees_by_group.get(&right.id).map(Vec::as_slice).unwrap_or_default();
                let left_female = female_count(left_members);
                let right_female = female_count(right_members);
                let left_count = left_members.len();
                let right_count = right_members.len();
                if is_female(trainee.jenis_kelamin.as_deref()) {
                    left_female.cmp(&right_female).then(left_count.cmp(&right_count))
                } else {
                    left_count.cmp(&right_count).then(left_female.cmp(&right_female))
                }
            });
            let Some(target) = ordered_groups.iter().find(|candidate| {
                trainees_by_group.get(&candidate.id).map_or(0, Vec::len) < candidate.target_member_count.max(0) as usize
            }) else {
                break;
            };
            let group_id = target.id;
            insert_group_member(tx, group_id, trainee.id, "trainee").await?;
            trainees_by_group
                .entry(group_id)
                .or_default()
                .push(trainee.jenis_kelamin.clone());
            assigned_trainees.insert(trainee.id);
            candidates.remove(&trainee.id);
        }
    }

    let managers: Vec<OnlineCandidate> = laravel::db::query!(
        tx,
        "SELECT ur.id, ur.batch, ur.jenis_kelamin FROM user_rh ur INNER JOIN training_user_availability tua ON tua.user_id = ur.id WHERE tua.status = 'online' AND ur.is_active = 1 AND ur.role <> 'Staff' AND COALESCE(ur.unit_code, 'roxwood') = {unit} ORDER BY ur.full_name ASC"
    )
    .select_as()
    .await?;
    for manager in managers {
        if assigned_mentors.contains(&manager.id) {
            continue;
        }
        let mut ordered_groups: Vec<&TrainingGroup> = groups.iter().collect();
        ordered_groups.sort_by_key(|group| mentors_by_group.get(&group.id).copied().unwrap_or_default());
        let Some(group) = ordered_groups
            .into_iter()
            .find(|group| mentors_by_group.get(&group.id).copied().unwrap_or_default() < 2)
        else {
            break;
        };
        insert_group_member(tx, group.id, manager.id, "mentor").await?;
        *mentors_by_group.entry(group.id).or_default() += 1;
        assigned_mentors.insert(manager.id);
    }
    Ok(())
}

async fn insert_group_member(
    tx: &mut laravel::db::AnyTransaction<'_>,
    group_id: i64,
    user_id: i64,
    member_role: &str,
) -> laravel::Result<()> {
    let assignment_source = "auto_online_fill";
    laravel::db::query!(
        tx,
        "INSERT INTO training_group_members (group_id, user_id, member_role, assignment_source, is_active, assigned_at) SELECT {group_id}, {user_id}, {member_role}, {assignment_source}, 1, CURRENT_TIMESTAMP WHERE NOT EXISTS (SELECT 1 FROM training_group_members WHERE group_id = {group_id} AND user_id = {user_id} AND member_role = {member_role} AND is_active = 1)"
    )
    .insert()
    .await?;
    Ok(())
}

fn is_female(gender: Option<&str>) -> bool {
    gender.is_some_and(|gender| gender.trim() == "Perempuan")
}

fn female_count(genders: &[Option<String>]) -> usize {
    genders.iter().filter(|gender| is_female(gender.as_deref())).count()
}

fn effective_unit(user: &User, session: &Session) -> &'static str {
    if user.can_view_all_units.unwrap_or(false) {
        session
            .get::<String>("ems_active_unit")
            .map(|unit| crate::http::handlers::auth::normalize_unit(&unit))
            .unwrap_or_else(|| {
                crate::http::handlers::auth::normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood"))
            })
    } else {
        crate::http::handlers::auth::normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood"))
    }
}

fn is_valid_status(status: &str) -> bool {
    matches!(status, "online" | "offline")
}

#[cfg(test)]
mod tests {
    use super::is_valid_status;

    #[test]
    fn accepts_only_the_two_legacy_availability_states() {
        assert!(is_valid_status("online"));
        assert!(is_valid_status("offline"));
        assert!(!is_valid_status("away"));
        assert!(!is_valid_status("ONLINE"));
        assert!(!is_valid_status(""));
    }
}

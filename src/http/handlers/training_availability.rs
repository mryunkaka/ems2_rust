use laravel::prelude::*;
use serde::Serialize;
use std::collections::{BTreeSet, HashMap, HashSet};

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

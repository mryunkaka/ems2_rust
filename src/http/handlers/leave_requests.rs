use laravel::auth::Auth;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde::Serialize;

use crate::authorization::{can_approve_cuti_resign, can_view_hr_history};
use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreLeaveRequest {
    action: String,
    request_id: Option<i64>,
    user_id: Option<i64>,
    status: Option<String>,
    status_change_reason: Option<String>,
    start_date: Option<String>,
    end_date: Option<String>,
    reason_ic: Option<String>,
    reason_ooc: Option<String>,
    manager_approval_reply: Option<String>,
    rejection_reason: Option<String>,
    ajax: Option<String>,
}

#[laravel::query]
pub struct LeaveTrackingQuery {
    status: Option<String>,
    batch: Option<i32>,
}

#[laravel::query]
pub struct LeaveDetailQuery {
    action: Option<String>,
    request_id: Option<i64>,
}

#[derive(Serialize, laravel::db::FromRow)]
struct LeaveRequestDetail {
    id: i64,
    #[serde(skip)]
    user_id: i64,
    request_code: Option<String>,
    full_name: String,
    position: Option<String>,
    batch: Option<i32>,
    role: String,
    status: String,
    created_at: Option<String>,
    updated_at: Option<String>,
    approved_by: Option<i64>,
    approved_by_name: Option<String>,
    approved_at: Option<String>,
    returned_to_work_at: Option<String>,
    returned_to_work_by: Option<i64>,
    start_date: Option<String>,
    end_date: Option<String>,
    actual_end_date: Option<String>,
    actual_days_used: Option<i32>,
    days_total: Option<i32>,
    reason_ic: Option<String>,
    reason_ooc: Option<String>,
    manager_approval_reply: Option<String>,
    rejection_reason: Option<String>,
    status_change_reason: Option<String>,
    status_changed_by: Option<i64>,
    status_changed_at: Option<String>,
}

#[derive(Serialize, laravel::db::FromRow)]
struct CutiRequest {
    id: i64,
    request_code: Option<String>,
    start_date: String,
    end_date: String,
    days_total: i32,
    reason_ic: Option<String>,
    reason_ooc: Option<String>,
    status: String,
    rejection_reason: Option<String>,
    manager_approval_reply: Option<String>,
    created_at: Option<String>,
    approved_by_name: Option<String>,
}

#[derive(Serialize, laravel::db::FromRow)]
struct ResignRequest {
    id: i64,
    request_code: Option<String>,
    reason_ic: Option<String>,
    reason_ooc: Option<String>,
    status: String,
    rejection_reason: Option<String>,
    created_at: Option<String>,
    approved_by_name: Option<String>,
}

#[derive(Serialize, laravel::db::FromRow)]
struct PendingCutiRequest {
    id: i64,
    request_code: Option<String>,
    start_date: String,
    end_date: String,
    days_total: i32,
    reason_ic: Option<String>,
    reason_ooc: Option<String>,
    created_at: Option<String>,
    full_name: String,
    position: Option<String>,
    role: String,
    batch: Option<i32>,
}

#[derive(Serialize, laravel::db::FromRow)]
struct PendingResignRequest {
    id: i64,
    request_code: Option<String>,
    reason_ic: Option<String>,
    reason_ooc: Option<String>,
    created_at: Option<String>,
    full_name: String,
    position: Option<String>,
    role: String,
    batch: Option<i32>,
}

#[derive(Serialize, laravel::db::FromRow)]
struct LeaveTrackingUser {
    id: i64,
    full_name: String,
    role: String,
    position: Option<String>,
    batch: Option<i32>,
    is_active: i32,
    cuti_start_date: Option<String>,
    cuti_end_date: Option<String>,
    cuti_days_total: Option<i32>,
    cuti_status: Option<String>,
    resign_reason: Option<String>,
    latest_cuti_status: Option<String>,
    total_cuti_approved: i64,
    total_resign_approved: i64,
}

#[derive(laravel::db::FromRow)]
struct EarlyReturnTarget {
    id: i64,
    full_name: String,
    position: Option<String>,
    cuti_start_date: Option<String>,
    cuti_end_date: Option<String>,
    cuti_days_total: Option<i32>,
    cuti_status: Option<String>,
}

#[derive(Serialize, laravel::db::FromRow)]
struct HistoryCutiRow {
    id: i64,
    user_id: i64,
    request_code: Option<String>,
    full_name: String,
    division: Option<String>,
    position: Option<String>,
    start_date: String,
    end_date: String,
    days_total: i32,
    status: String,
    created_at: Option<String>,
    approved_by_name: Option<String>,
    rejection_reason: Option<String>,
    status_change_reason: Option<String>,
    status_changed_at: Option<String>,
    manager_approval_reply: Option<String>,
    actual_end_date: Option<String>,
    actual_days_used: Option<i32>,
    returned_to_work_by_name: Option<String>,
    cuti_ended_at: Option<String>,
    cuti_original_days: Option<i32>,
    cuti_ended_by_name: Option<String>,
    is_early_return: bool,
    returned_effective_date: Option<String>,
    returned_by_name: Option<String>,
    days_used_after_return: Option<i32>,
}

#[derive(Serialize, laravel::db::FromRow)]
struct HistoryResignRow {
    id: i64,
    user_id: i64,
    request_code: Option<String>,
    full_name: String,
    division: Option<String>,
    position: Option<String>,
    reason_ic: Option<String>,
    reason_ooc: Option<String>,
    status: String,
    created_at: Option<String>,
    approved_by_name: Option<String>,
    rejection_reason: Option<String>,
    status_change_reason: Option<String>,
    status_changed_at: Option<String>,
}

#[derive(laravel::db::FromRow)]
struct LockedCutiRequest {
    user_id: i64,
    request_code: Option<String>,
    start_date: String,
    end_date: String,
    days_total: i32,
    status: String,
    full_name: String,
    position: Option<String>,
}

#[derive(laravel::db::FromRow)]
struct LockedResignRequest {
    user_id: i64,
    request_code: Option<String>,
    reason_ic: Option<String>,
    reason_ooc: Option<String>,
    status: String,
    full_name: String,
    position: Option<String>,
}

#[derive(Clone, Copy)]
enum DecisionFailure {
    InvalidRequest,
    NotFound,
    AlreadyProcessed,
}

pub async fn page(auth: Auth<User>, session: Session) -> laravel::Result<Response> {
    if auth.user().await?.is_none() {
        return Ok(Redirect::to("/login").into_response());
    }
    Ok(crate::http::handlers::frontend::shell(session.get("error"), session.get("success"), None).into_response())
}

pub async fn detail(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<LeaveDetailQuery>,
) -> laravel::Result<Response> {
    let Some(request_id) = query.request_id.filter(|id| *id > 0) else {
        return Ok(
            Json(serde_json::json!({"success": false, "error": "Request ID tidak valid"}))
                .into_response()
                .with_status(400)
                .with_header("cache-control", "no-store"),
        );
    };
    let can_approve = can_approve_cuti_resign(Some(&user.role));
    let detail = match query.action.as_deref() {
        Some("get_cuti_detail") => {
            laravel::db::query!(
                "SELECT c.id, c.user_id, c.request_code, u.full_name, u.position, u.batch, u.role, c.status, DATE_FORMAT(c.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, DATE_FORMAT(c.updated_at, '%Y-%m-%d %H:%i:%s') AS updated_at, c.approved_by, approver.full_name AS approved_by_name, DATE_FORMAT(c.approved_at, '%Y-%m-%d %H:%i:%s') AS approved_at, DATE_FORMAT(c.returned_to_work_at, '%Y-%m-%d %H:%i:%s') AS returned_to_work_at, c.returned_to_work_by, DATE_FORMAT(c.start_date, '%Y-%m-%d') AS start_date, DATE_FORMAT(c.end_date, '%Y-%m-%d') AS end_date, DATE_FORMAT(c.actual_end_date, '%Y-%m-%d') AS actual_end_date, c.actual_days_used, c.days_total, c.reason_ic, c.reason_ooc, c.manager_approval_reply, c.rejection_reason, c.status_change_reason, c.status_changed_by, DATE_FORMAT(c.status_changed_at, '%Y-%m-%d %H:%i:%s') AS status_changed_at FROM cuti_requests c INNER JOIN user_rh u ON u.id = c.user_id LEFT JOIN user_rh approver ON approver.id = c.approved_by WHERE c.id = {request_id} LIMIT 1"
            )
            .select_one_as::<LeaveRequestDetail>()
            .await?
        }
        Some("get_resign_detail") => {
            laravel::db::query!(
                "SELECT r.id, r.user_id, r.request_code, u.full_name, u.position, u.batch, u.role, r.status, DATE_FORMAT(r.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, DATE_FORMAT(r.updated_at, '%Y-%m-%d %H:%i:%s') AS updated_at, r.approved_by, approver.full_name AS approved_by_name, DATE_FORMAT(r.approved_at, '%Y-%m-%d %H:%i:%s') AS approved_at, NULL AS returned_to_work_at, NULL AS returned_to_work_by, NULL AS start_date, NULL AS end_date, NULL AS actual_end_date, NULL AS actual_days_used, NULL AS days_total, r.reason_ic, r.reason_ooc, NULL AS manager_approval_reply, r.rejection_reason, r.status_change_reason, r.status_changed_by, DATE_FORMAT(r.status_changed_at, '%Y-%m-%d %H:%i:%s') AS status_changed_at FROM resign_requests r INNER JOIN user_rh u ON u.id = r.user_id LEFT JOIN user_rh approver ON approver.id = r.approved_by WHERE r.id = {request_id} LIMIT 1"
            )
            .select_one_as::<LeaveRequestDetail>()
            .await?
        }
        _ => {
            return Ok(Json(serde_json::json!({"success": false, "error": "Action tidak dikenali"}))
                .into_response()
                .with_status(400)
                .with_header("cache-control", "no-store"));
        }
    };
    let Some(detail) = detail.filter(|detail| detail.user_id == user.id || can_approve) else {
        return Ok(
            Json(serde_json::json!({"success": false, "error": "Request tidak ditemukan"}))
                .into_response()
                .with_status(404)
                .with_header("cache-control", "no-store"),
        );
    };

    Ok(Json(serde_json::json!({"success": true, "data": detail}))
        .into_response()
        .with_header("cache-control", "no-store, no-cache, must-revalidate"))
}

pub async fn index(Authenticated(user): Authenticated<User>) -> laravel::Result<Response> {
    let cuti = laravel::db::query!(
        "SELECT c.id, c.request_code, DATE_FORMAT(c.start_date, '%Y-%m-%d') AS start_date, DATE_FORMAT(c.end_date, '%Y-%m-%d') AS end_date, c.days_total, c.reason_ic, c.reason_ooc, c.status, c.rejection_reason, c.manager_approval_reply, DATE_FORMAT(c.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, approver.full_name AS approved_by_name FROM cuti_requests c LEFT JOIN user_rh approver ON approver.id = c.approved_by WHERE c.user_id = {user.id} ORDER BY c.created_at DESC, c.id DESC LIMIT 50"
    )
    .select_as::<CutiRequest>()
    .await?;
    let resign = laravel::db::query!(
        "SELECT r.id, r.request_code, r.reason_ic, r.reason_ooc, r.status, r.rejection_reason, DATE_FORMAT(r.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, approver.full_name AS approved_by_name FROM resign_requests r LEFT JOIN user_rh approver ON approver.id = r.approved_by WHERE r.user_id = {user.id} ORDER BY r.created_at DESC, r.id DESC LIMIT 50"
    )
    .select_as::<ResignRequest>()
    .await?;
    let (pending_cuti, pending_resign) = if can_approve_cuti_resign(Some(&user.role)) {
        let cuti = laravel::db::query!(
            "SELECT c.id, c.request_code, DATE_FORMAT(c.start_date, '%Y-%m-%d') AS start_date, DATE_FORMAT(c.end_date, '%Y-%m-%d') AS end_date, c.days_total, c.reason_ic, c.reason_ooc, DATE_FORMAT(c.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, u.full_name, u.position, u.role, u.batch FROM cuti_requests c INNER JOIN user_rh u ON u.id = c.user_id WHERE c.status = 'pending' ORDER BY c.created_at ASC, c.id ASC LIMIT 100"
        )
        .select_as::<PendingCutiRequest>()
        .await?;
        let resign = laravel::db::query!(
            "SELECT r.id, r.request_code, r.reason_ic, r.reason_ooc, DATE_FORMAT(r.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, u.full_name, u.position, u.role, u.batch FROM resign_requests r INNER JOIN user_rh u ON u.id = r.user_id WHERE r.status = 'pending' ORDER BY r.created_at ASC, r.id ASC LIMIT 100"
        )
        .select_as::<PendingResignRequest>()
        .await?;
        (cuti, resign)
    } else {
        (Vec::new(), Vec::new())
    };
    Ok(Json(serde_json::json!({
        "cuti": cuti,
        "resign": resign,
        "can_approve": can_approve_cuti_resign(Some(&user.role)),
        "can_view_history": can_view_hr_history(Some(&user.full_name), user.division.as_deref()),
        "pending_cuti": pending_cuti,
        "pending_resign": pending_resign,
    }))
    .into_response()
    .with_header("cache-control", "no-store, no-cache, must-revalidate"))
}

pub async fn tracking(
    Authenticated(user): Authenticated<User>,
    Query(filters): Query<LeaveTrackingQuery>,
) -> laravel::Result<Response> {
    if !can_approve_cuti_resign(Some(&user.role)) {
        return Ok(
            Json(serde_json::json!({"message": "Anda tidak berwenang melihat monitoring cuti."}))
                .into_response()
                .with_status(403)
                .with_header("cache-control", "no-store"),
        );
    }

    let batch_filter = filters.batch.filter(|batch| (1..=26).contains(batch));
    let users = if let Some(batch) = batch_filter {
        laravel::db::query!(
            "SELECT u.id, u.full_name, u.role, u.position, u.batch, u.is_active, DATE_FORMAT(u.cuti_start_date, '%Y-%m-%d') AS cuti_start_date, DATE_FORMAT(u.cuti_end_date, '%Y-%m-%d') AS cuti_end_date, u.cuti_days_total, u.cuti_status, u.resign_reason, latest.status AS latest_cuti_status, (SELECT COUNT(*) FROM cuti_requests c WHERE c.user_id = u.id AND c.status = 'approved') AS total_cuti_approved, (SELECT COUNT(*) FROM resign_requests r WHERE r.user_id = u.id AND r.status = 'approved') AS total_resign_approved FROM user_rh u LEFT JOIN cuti_requests latest ON latest.id = (SELECT c2.id FROM cuti_requests c2 WHERE c2.user_id = u.id ORDER BY c2.created_at DESC, c2.id DESC LIMIT 1) WHERE u.batch = {batch} ORDER BY u.is_active DESC, u.cuti_status DESC, u.full_name ASC LIMIT 500"
        )
        .select_as::<LeaveTrackingUser>()
        .await?
    } else {
        laravel::db::query!(
            "SELECT u.id, u.full_name, u.role, u.position, u.batch, u.is_active, DATE_FORMAT(u.cuti_start_date, '%Y-%m-%d') AS cuti_start_date, DATE_FORMAT(u.cuti_end_date, '%Y-%m-%d') AS cuti_end_date, u.cuti_days_total, u.cuti_status, u.resign_reason, latest.status AS latest_cuti_status, (SELECT COUNT(*) FROM cuti_requests c WHERE c.user_id = u.id AND c.status = 'approved') AS total_cuti_approved, (SELECT COUNT(*) FROM resign_requests r WHERE r.user_id = u.id AND r.status = 'approved') AS total_resign_approved FROM user_rh u LEFT JOIN cuti_requests latest ON latest.id = (SELECT c2.id FROM cuti_requests c2 WHERE c2.user_id = u.id ORDER BY c2.created_at DESC, c2.id DESC LIMIT 1) ORDER BY u.is_active DESC, u.cuti_status DESC, u.full_name ASC LIMIT 500"
        )
        .select_as::<LeaveTrackingUser>()
        .await?
    };

    let jakarta = time::UtcOffset::from_hms(7, 0, 0).unwrap_or(time::UtcOffset::UTC);
    let today = time::OffsetDateTime::now_utc().to_offset(jakarta).date();
    let mut rows = Vec::new();
    for staff in users {
        let period = match (
            staff.cuti_status.as_deref(),
            staff.cuti_start_date.as_deref().and_then(parse_date),
            staff.cuti_end_date.as_deref().and_then(parse_date),
        ) {
            (Some("active"), Some(start), Some(end)) if start <= end && today < start => "scheduled",
            (Some("active"), Some(start), Some(end)) if start <= end && today > end => "completed",
            (Some("active"), Some(start), Some(end)) if start <= end => "active",
            _ => "none",
        };
        let matches_status = match filters.status.as_deref().unwrap_or("all") {
            "resigned" => staff.is_active == 0,
            "on_cuti" => period == "active",
            "active" => {
                staff.is_active != 0 && period != "active" && staff.latest_cuti_status.as_deref() != Some("pending")
            }
            _ => true,
        };
        if !matches_status {
            continue;
        }
        rows.push(serde_json::json!({
            "id": staff.id,
            "full_name": staff.full_name,
            "role": staff.role,
            "position": staff.position,
            "batch": staff.batch,
            "is_active": staff.is_active != 0,
            "cuti_start_date": staff.cuti_start_date,
            "cuti_end_date": staff.cuti_end_date,
            "cuti_days_total": staff.cuti_days_total,
            "cuti_status": staff.cuti_status,
            "cuti_period_status": period,
            "resign_reason": staff.resign_reason,
            "latest_cuti_status": staff.latest_cuti_status,
            "total_cuti_approved": staff.total_cuti_approved,
            "total_resign_approved": staff.total_resign_approved,
            "can_return_early": period == "active",
        }));
    }
    let total = rows.len();
    let resigned = rows.iter().filter(|row| row["is_active"] == false).count();
    let on_cuti = rows.iter().filter(|row| row["cuti_period_status"] == "active").count();
    let batches: Vec<i32> =
        laravel::db::query!("SELECT DISTINCT batch FROM user_rh WHERE batch IS NOT NULL ORDER BY batch ASC")
            .select_as::<(i32,)>()
            .await?
            .into_iter()
            .map(|(batch,)| batch)
            .collect();
    Ok(Json(serde_json::json!({
        "users": rows,
        "batches": batches,
        "stats": {"total": total, "resigned": resigned, "on_cuti": on_cuti, "active": total.saturating_sub(resigned + on_cuti)},
        "can_view_history": can_view_hr_history(Some(&user.full_name), user.division.as_deref()),
    }))
    .into_response()
    .with_header("cache-control", "no-store, no-cache, must-revalidate"))
}

pub async fn history(Authenticated(user): Authenticated<User>) -> laravel::Result<Response> {
    if !can_view_hr_history(Some(&user.full_name), user.division.as_deref()) {
        return Ok(Json(serde_json::json!({"message": "Akses division ditolak."}))
            .into_response()
            .with_status(403)
            .with_header("cache-control", "no-store"));
    }

    let mut cuti = laravel::db::query!(
        "SELECT c.id, c.user_id, c.request_code, u.full_name, u.division, u.position, DATE_FORMAT(c.start_date, '%Y-%m-%d') AS start_date, DATE_FORMAT(c.end_date, '%Y-%m-%d') AS end_date, c.days_total, c.status, DATE_FORMAT(c.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, approver.full_name AS approved_by_name, c.rejection_reason, c.status_change_reason, DATE_FORMAT(c.status_changed_at, '%Y-%m-%d %H:%i:%s') AS status_changed_at, c.manager_approval_reply, DATE_FORMAT(c.actual_end_date, '%Y-%m-%d') AS actual_end_date, c.actual_days_used, returned_by.full_name AS returned_to_work_by_name, DATE_FORMAT(u.cuti_ended_at, '%Y-%m-%d %H:%i:%s') AS cuti_ended_at, u.cuti_original_days, returner.full_name AS cuti_ended_by_name, 0 AS is_early_return, NULL AS returned_effective_date, NULL AS returned_by_name, NULL AS days_used_after_return FROM cuti_requests c INNER JOIN user_rh u ON u.id = c.user_id LEFT JOIN user_rh approver ON approver.id = c.approved_by LEFT JOIN user_rh returned_by ON returned_by.id = c.returned_to_work_by LEFT JOIN user_rh returner ON returner.id = u.cuti_ended_by ORDER BY c.created_at DESC, c.id DESC"
    )
    .select_as::<HistoryCutiRow>()
    .await?;

    for row in &mut cuti {
        if row.status != "approved" {
            continue;
        }
        let approved_days = row.days_total;
        let actual_days = row.actual_days_used.unwrap_or_default();
        let mut early = false;
        let mut returned_date = None;
        let mut returned_by = None;
        if let Some(actual_end) = row.actual_end_date.as_ref() {
            returned_date = Some(actual_end.clone());
            returned_by = row.returned_to_work_by_name.clone();
            early = actual_days > 0 && approved_days > 0 && actual_days < approved_days;
        } else if row.cuti_ended_at.is_some()
            && row.cuti_original_days.unwrap_or_default() > 0
            && row.cuti_original_days == Some(approved_days)
            && let (Some(start), Some(end)) = (parse_date(&row.start_date), parse_date(&row.end_date))
        {
            let used_days = (end - start).whole_days() as i32 + 1;
            early = used_days > 0 && used_days < approved_days;
            if early {
                returned_date = Some(row.end_date.clone());
                returned_by = row.cuti_ended_by_name.clone();
            }
        }
        row.is_early_return = early;
        row.returned_effective_date = returned_date;
        row.returned_by_name = returned_by;
        row.days_used_after_return = if early && actual_days > 0 {
            Some(actual_days)
        } else {
            None
        };
    }

    let resign = laravel::db::query!(
        "SELECT r.id, r.user_id, r.request_code, u.full_name, u.division, u.position, r.reason_ic, r.reason_ooc, r.status, DATE_FORMAT(r.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, approver.full_name AS approved_by_name, r.rejection_reason, r.status_change_reason, DATE_FORMAT(r.status_changed_at, '%Y-%m-%d %H:%i:%s') AS status_changed_at FROM resign_requests r INNER JOIN user_rh u ON u.id = r.user_id LEFT JOIN user_rh approver ON approver.id = r.approved_by ORDER BY r.created_at DESC, r.id DESC"
    )
    .select_as::<HistoryResignRow>()
    .await?;
    let total_requesters = cuti
        .iter()
        .map(|row| row.user_id)
        .collect::<std::collections::HashSet<_>>()
        .len();
    let approved = cuti.iter().filter(|row| row.status == "approved").count();
    let early_returns = cuti.iter().filter(|row| row.is_early_return).count();
    let total_requests = cuti.len();
    Ok(Json(serde_json::json!({
        "cuti": cuti,
        "resign": resign,
        "stats": {
            "total_requesters": total_requesters,
            "total_requests": total_requests,
            "approved": approved,
            "early_returns": early_returns,
        },
        "can_edit_status": can_approve_cuti_resign(Some(&user.role)),
    }))
    .into_response()
    .with_header("cache-control", "no-store, no-cache, must-revalidate"))
}

pub async fn process(
    Authenticated(user): Authenticated<User>,
    input: ValidRequest<StoreLeaveRequest>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    let legacy_tracking_json = request.path() == "/dashboard/tracking_cuti_resign_action.php";
    let wants_json = legacy_tracking_json
        || form.ajax.as_deref() == Some("1")
        || request
            .header("accept")
            .is_some_and(|accept| accept.contains("application/json"))
        || request
            .header("x-requested-with")
            .is_some_and(|value| value.eq_ignore_ascii_case("xmlhttprequest"));
    if matches!(
        form.action.as_str(),
        "approve_cuti" | "reject_cuti" | "approve_resign" | "reject_resign"
    ) {
        return process_decision(&user, &form, wants_json).await;
    }
    if matches!(form.action.as_str(), "edit_cuti_status" | "edit_resign_status") {
        return process_status_correction(&user, &form, wants_json).await;
    }
    if form.action == "return_cuti" {
        return process_early_return(&user, &form, wants_json).await;
    }
    let tab = if form.action == "submit_resign" {
        "resign"
    } else {
        "cuti"
    };
    let page = format!("/hr/leave-requests?tab={tab}");
    let reason_ic = form.reason_ic.as_deref().unwrap_or_default().trim().to_owned();
    let reason_ooc = form.reason_ooc.as_deref().unwrap_or_default().trim().to_owned();
    if reason_ic.is_empty() || reason_ooc.is_empty() {
        return Ok(Redirect::to(page)
            .with("error", "Alasan IC dan OOC wajib diisi.")
            .into_response());
    }

    match form.action.as_str() {
        "submit_cuti" => {
            let (Some(start), Some(end)) = (form.start_date.as_deref(), form.end_date.as_deref()) else {
                return Ok(Redirect::to(page)
                    .with("error", "Tanggal cuti wajib diisi.")
                    .into_response());
            };
            let (Some(start_date), Some(end_date)) = (parse_date(start), parse_date(end)) else {
                return Ok(Redirect::to(page)
                    .with("error", "Format tanggal tidak valid.")
                    .into_response());
            };
            if start_date > end_date {
                return Ok(Redirect::to(page)
                    .with("error", "Tanggal mulai tidak boleh setelah tanggal selesai.")
                    .into_response());
            }
            let jakarta = time::UtcOffset::from_hms(7, 0, 0).unwrap_or(time::UtcOffset::UTC);
            if start_date < time::OffsetDateTime::now_utc().to_offset(jakarta).date() {
                return Ok(Redirect::to(page)
                    .with("error", "Tanggal mulai tidak boleh di masa lalu.")
                    .into_response());
            }
            let days_total = (end_date - start_date).whole_days() as i32 + 1;
            let start_date = format_date(start_date);
            let end_date = format_date(end_date);
            let request_code = request_code("CT")?;
            laravel::db::query!(
                "INSERT INTO cuti_requests (user_id, request_code, start_date, end_date, days_total, reason_ic, reason_ooc, status) VALUES ({user.id}, {request_code}, {start_date}, {end_date}, {days_total}, {reason_ic}, {reason_ooc}, 'pending')"
            )
            .insert()
            .await?;
            let message = format!("Pengajuan cuti berhasil dikirim dengan kode {request_code}.");
            Ok(submission_response(
                wants_json,
                &page,
                &message,
                format!("{message} Menunggu approval."),
            ))
        }
        "submit_resign" => {
            let request_code = request_code("RS")?;
            laravel::db::query!(
                "INSERT INTO resign_requests (user_id, request_code, reason_ic, reason_ooc, status) VALUES ({user.id}, {request_code}, {reason_ic}, {reason_ooc}, 'pending')"
            )
            .insert()
            .await?;
            let message = format!("Pengajuan resign berhasil dikirim dengan kode {request_code}.");
            Ok(submission_response(
                wants_json,
                &page,
                &message,
                format!("{message} Menunggu approval."),
            ))
        }
        _ => Ok(Redirect::to(page)
            .with("error", "Jenis pengajuan tidak valid.")
            .into_response()),
    }
}

async fn process_decision(user: &User, form: &StoreLeaveRequest, wants_json: bool) -> laravel::Result<Response> {
    if !can_approve_cuti_resign(Some(&user.role)) {
        return Ok(decision_response(
            wants_json,
            false,
            403,
            "Anda tidak berwenang melakukan approval.",
        ));
    }
    let Some(request_id) = form.request_id.filter(|id| *id > 0) else {
        return Ok(decision_response(wants_json, false, 400, "Request ID tidak valid."));
    };
    let manager_reply = form.manager_approval_reply.as_deref().unwrap_or_default().trim();
    let rejection_reason = form.rejection_reason.as_deref().unwrap_or_default().trim();
    match form.action.as_str() {
        "approve_cuti" if manager_reply.chars().count() < 20 => {
            return Ok(decision_response(
                wants_json,
                false,
                422,
                "Balasan persetujuan wajib diisi minimal 20 karakter.",
            ));
        }
        "reject_cuti" | "reject_resign" if rejection_reason.is_empty() => {
            return Ok(decision_response(
                wants_json,
                false,
                422,
                "Alasan penolakan wajib diisi.",
            ));
        }
        "approve_cuti" | "reject_cuti" | "approve_resign" | "reject_resign" => {}
        _ => return Ok(decision_response(wants_json, false, 400, "Jenis approval tidak valid.")),
    }

    let approver_id = user.id;
    let action = form.action.as_str();
    let connection = laravel::db::default_connection()?;
    let result = connection
        .transaction(async |tx| {
            match action {
                "approve_cuti" | "reject_cuti" => {
                    let request = laravel::db::query!(
                        tx,
                        "SELECT c.user_id, c.request_code, DATE_FORMAT(c.start_date, '%Y-%m-%d') AS start_date, DATE_FORMAT(c.end_date, '%Y-%m-%d') AS end_date, c.days_total, c.status, u.full_name, u.position FROM cuti_requests c INNER JOIN user_rh u ON u.id = c.user_id WHERE c.id = {request_id} FOR UPDATE"
                    )
                    .select_one_as::<LockedCutiRequest>()
                    .await?;
                    let Some(request) = request else {
                        return Ok(Err(DecisionFailure::NotFound));
                    };
                    if request.status != "pending" {
                        return Ok(Err(DecisionFailure::AlreadyProcessed));
                    }

                    let target_user_id = request.user_id;
                    if action == "approve_cuti" {
                        laravel::db::query!(
                            tx,
                            "UPDATE cuti_requests SET status = 'approved', approved_by = {approver_id}, approved_at = NOW(), manager_approval_reply = {manager_reply} WHERE id = {request_id} AND status = 'pending'"
                        )
                        .update()
                        .await?;
                        laravel::db::query!(
                            tx,
                            "UPDATE user_rh SET cuti_start_date = {request.start_date}, cuti_end_date = {request.end_date}, cuti_days_total = {request.days_total}, cuti_status = 'active', cuti_approved_by = {approver_id}, cuti_approved_at = NOW() WHERE id = {target_user_id}"
                        )
                        .update()
                        .await?;
                    } else {
                        laravel::db::query!(
                            tx,
                            "UPDATE cuti_requests SET status = 'rejected', approved_by = {approver_id}, approved_at = NOW(), rejection_reason = {rejection_reason} WHERE id = {request_id} AND status = 'pending'"
                        )
                        .update()
                        .await?;
                    }
                    write_account_log(tx, &request.full_name, request.position.as_deref(), target_user_id).await?;
                    let code = request.request_code.as_deref().unwrap_or("(tanpa kode)");
                    let message = if action == "approve_cuti" {
                        format!("Pengajuan cuti {code} berhasil disetujui.")
                    } else {
                        format!("Pengajuan cuti {code} berhasil ditolak.")
                    };
                    Ok(Ok(message))
                }
                "approve_resign" | "reject_resign" => {
                    let request = laravel::db::query!(
                        tx,
                        "SELECT r.user_id, r.request_code, r.reason_ic, r.reason_ooc, r.status, u.full_name, u.position FROM resign_requests r INNER JOIN user_rh u ON u.id = r.user_id WHERE r.id = {request_id} FOR UPDATE"
                    )
                    .select_one_as::<LockedResignRequest>()
                    .await?;
                    let Some(request) = request else {
                        return Ok(Err(DecisionFailure::NotFound));
                    };
                    if request.status != "pending" {
                        return Ok(Err(DecisionFailure::AlreadyProcessed));
                    }

                    let target_user_id = request.user_id;
                    if action == "approve_resign" {
                        laravel::db::query!(
                            tx,
                            "UPDATE resign_requests SET status = 'approved', approved_by = {approver_id}, approved_at = NOW() WHERE id = {request_id} AND status = 'pending'"
                        )
                        .update()
                        .await?;
                        let resign_reason = format!(
                            "IC: {}\nOOC: {}",
                            request.reason_ic.as_deref().unwrap_or_default(),
                            request.reason_ooc.as_deref().unwrap_or_default()
                        );
                        laravel::db::query!(
                            tx,
                            "UPDATE user_rh SET is_active = 0, resign_reason = {resign_reason}, resigned_by = {approver_id}, resigned_at = NOW() WHERE id = {target_user_id}"
                        )
                        .update()
                        .await?;
                        laravel::db::query!(tx, "DELETE FROM remember_tokens WHERE user_id = {target_user_id}")
                            .delete()
                            .await?;
                    } else {
                        laravel::db::query!(
                            tx,
                            "UPDATE resign_requests SET status = 'rejected', approved_by = {approver_id}, approved_at = NOW(), rejection_reason = {rejection_reason} WHERE id = {request_id} AND status = 'pending'"
                        )
                        .update()
                        .await?;
                    }
                    write_account_log(tx, &request.full_name, request.position.as_deref(), target_user_id).await?;
                    let code = request.request_code.as_deref().unwrap_or("(tanpa kode)");
                    let message = if action == "approve_resign" {
                        format!("Pengajuan resign {code} disetujui; akun pemohon dinonaktifkan.")
                    } else {
                        format!("Pengajuan resign {code} berhasil ditolak.")
                    };
                    Ok(Ok(message))
                }
                _ => Ok(Err(DecisionFailure::InvalidRequest)),
            }
        })
        .await?;

    match result {
        Ok(message) => Ok(decision_response(wants_json, true, 200, &message)),
        Err(failure) => {
            let (status, message) = match failure {
                DecisionFailure::InvalidRequest => (400, "Jenis approval tidak valid."),
                DecisionFailure::NotFound => (404, "Pengajuan tidak ditemukan."),
                DecisionFailure::AlreadyProcessed => (409, "Pengajuan sudah diproses."),
            };
            Ok(decision_response(wants_json, false, status, message))
        }
    }
}

async fn process_early_return(user: &User, form: &StoreLeaveRequest, wants_json: bool) -> laravel::Result<Response> {
    if !can_approve_cuti_resign(Some(&user.role)) {
        return Ok(tracking_action_response(
            wants_json,
            false,
            403,
            "Anda tidak berwenang melakukan aksi ini.",
        ));
    }
    let Some(target_user_id) = form.user_id.filter(|id| *id > 0) else {
        return Ok(tracking_action_response(wants_json, false, 400, "User ID tidak valid."));
    };
    let actor_id = user.id;
    let today = {
        let jakarta = time::UtcOffset::from_hms(7, 0, 0).unwrap_or(time::UtcOffset::UTC);
        format_date(time::OffsetDateTime::now_utc().to_offset(jakarta).date())
    };
    let connection = laravel::db::default_connection()?;
    let result = connection
        .transaction(async |tx| {
            let target = laravel::db::query!(
                tx,
                "SELECT id, full_name, position, DATE_FORMAT(cuti_start_date, '%Y-%m-%d') AS cuti_start_date, DATE_FORMAT(cuti_end_date, '%Y-%m-%d') AS cuti_end_date, cuti_days_total, cuti_status FROM user_rh WHERE id = {target_user_id} FOR UPDATE"
            )
            .select_one_as::<EarlyReturnTarget>()
            .await?;
            let Some(target) = target else {
                return Ok(Err(DecisionFailure::NotFound));
            };
            if target.cuti_status.as_deref() != Some("active") {
                return Ok(Err(DecisionFailure::AlreadyProcessed));
            }
            let (Some(start_text), Some(end_text)) = (
                target.cuti_start_date.as_deref(),
                target.cuti_end_date.as_deref(),
            ) else {
                return Ok(Err(DecisionFailure::InvalidRequest));
            };
            let (Some(start), Some(end), Some(today_date)) =
                (parse_date(start_text), parse_date(end_text), parse_date(&today))
            else {
                return Ok(Err(DecisionFailure::InvalidRequest));
            };
            if start > end {
                return Ok(Err(DecisionFailure::InvalidRequest));
            }
            let days_used = if today_date < start {
                0
            } else {
                ((std::cmp::min(today_date, end) - start).whole_days() + 1) as i32
            };
            let original_days = target.cuti_days_total.unwrap_or_default().max(0);
            let days_cut = original_days.saturating_sub(days_used);

            laravel::db::query!(
                tx,
                "UPDATE user_rh SET cuti_status = 'inactive', cuti_end_date = {today}, cuti_days_total = {days_used} WHERE id = {target_user_id} AND cuti_status = 'active'"
            )
            .update()
            .await?;

            if tracking_column_exists(tx, "user_rh", "cuti_original_days").await? {
                laravel::db::query!(tx, "UPDATE user_rh SET cuti_original_days = {original_days} WHERE id = {target_user_id}")
                    .update()
                    .await?;
            }
            if tracking_column_exists(tx, "user_rh", "cuti_ended_at").await? {
                laravel::db::query!(tx, "UPDATE user_rh SET cuti_ended_at = CONVERT_TZ(UTC_TIMESTAMP(), '+00:00', '+07:00') WHERE id = {target_user_id}")
                    .update()
                    .await?;
            }
            if tracking_column_exists(tx, "user_rh", "cuti_ended_by").await? {
                laravel::db::query!(tx, "UPDATE user_rh SET cuti_ended_by = {actor_id} WHERE id = {target_user_id}")
                    .update()
                    .await?;
            }

            let has_request = tracking_column_exists(tx, "cuti_requests", "actual_end_date").await?
                || tracking_column_exists(tx, "cuti_requests", "returned_to_work_at").await?
                || tracking_column_exists(tx, "cuti_requests", "returned_to_work_by").await?
                || tracking_column_exists(tx, "cuti_requests", "actual_days_used").await?;
            if has_request {
                let start_text = start_text.to_owned();
                let end_text = end_text.to_owned();
                if tracking_column_exists(tx, "cuti_requests", "actual_end_date").await? {
                    laravel::db::query!(tx, "UPDATE cuti_requests SET actual_end_date = {today} WHERE user_id = {target_user_id} AND start_date = {start_text} AND end_date = {end_text} AND status = 'approved' ORDER BY approved_at DESC, id DESC LIMIT 1")
                        .update().await?;
                }
                if tracking_column_exists(tx, "cuti_requests", "returned_to_work_at").await? {
                    laravel::db::query!(tx, "UPDATE cuti_requests SET returned_to_work_at = CONVERT_TZ(UTC_TIMESTAMP(), '+00:00', '+07:00') WHERE user_id = {target_user_id} AND start_date = {start_text} AND end_date = {end_text} AND status = 'approved' ORDER BY approved_at DESC, id DESC LIMIT 1")
                        .update().await?;
                }
                if tracking_column_exists(tx, "cuti_requests", "returned_to_work_by").await? {
                    laravel::db::query!(tx, "UPDATE cuti_requests SET returned_to_work_by = {actor_id} WHERE user_id = {target_user_id} AND start_date = {start_text} AND end_date = {end_text} AND status = 'approved' ORDER BY approved_at DESC, id DESC LIMIT 1")
                        .update().await?;
                }
                if tracking_column_exists(tx, "cuti_requests", "actual_days_used").await? {
                    laravel::db::query!(tx, "UPDATE cuti_requests SET actual_days_used = {days_used} WHERE user_id = {target_user_id} AND start_date = {start_text} AND end_date = {end_text} AND status = 'approved' ORDER BY approved_at DESC, id DESC LIMIT 1")
                        .update().await?;
                }
            }

            write_account_log(tx, &target.full_name, target.position.as_deref(), target.id).await?;
            Ok(Ok(format!(
                "{} kembali bekerja. Cuti tercatat {} dari {} hari ({} hari dipotong).",
                target.full_name, days_used, original_days, days_cut
            )))
        })
        .await?;
    match result {
        Ok(message) => Ok(tracking_action_response(wants_json, true, 200, &message)),
        Err(failure) => {
            let (status, message) = match failure {
                DecisionFailure::InvalidRequest => (422, "Data periode cuti tidak valid."),
                DecisionFailure::NotFound => (404, "Data pegawai tidak ditemukan."),
                DecisionFailure::AlreadyProcessed => (409, "Pegawai tidak sedang dalam status cuti aktif."),
            };
            Ok(tracking_action_response(wants_json, false, status, message))
        }
    }
}

async fn tracking_column_exists(
    tx: &mut laravel::db::AnyTransaction<'_>,
    table: &str,
    column: &str,
) -> laravel::Result<bool> {
    let count: i64 = laravel::db::query!(
        tx,
        "SELECT COUNT(*) FROM INFORMATION_SCHEMA.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = {table} AND COLUMN_NAME = {column}"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    Ok(count > 0)
}

fn tracking_action_response(wants_json: bool, success: bool, status: u16, message: &str) -> Response {
    if wants_json {
        return Json(serde_json::json!({"success": success, "message": message}))
            .into_response()
            .with_status(status)
            .with_header("cache-control", "no-store");
    }
    let key = if success { "success" } else { "error" };
    Redirect::to("/hr/leave-tracking").with(key, message).into_response()
}

async fn write_account_log(
    tx: &mut laravel::db::AnyTransaction<'_>,
    full_name: &str,
    position: Option<&str>,
    target_user_id: i64,
) -> laravel::Result<()> {
    let position = position.unwrap_or_default();
    laravel::db::query!(
        tx,
        "INSERT INTO account_logs (user_id, full_name_after, position_after, pin_changed, created_at) VALUES ({target_user_id}, {full_name}, {position}, 0, NOW())"
    )
    .insert()
    .await?;
    Ok(())
}

async fn process_status_correction(
    user: &User,
    form: &StoreLeaveRequest,
    wants_json: bool,
) -> laravel::Result<Response> {
    if !can_approve_cuti_resign(Some(&user.role)) {
        return Ok(history_action_response(
            wants_json,
            false,
            403,
            "Anda tidak berwenang mengubah status.",
        ));
    }
    let Some(request_id) = form.request_id.filter(|id| *id > 0) else {
        return Ok(history_action_response(
            wants_json,
            false,
            400,
            "Request ID tidak valid.",
        ));
    };
    let Some(new_status) = form
        .status
        .as_deref()
        .filter(|status| matches!(*status, "pending" | "approved" | "rejected"))
    else {
        return Ok(history_action_response(
            wants_json,
            false,
            400,
            "Status baru tidak valid.",
        ));
    };
    let change_reason = form.status_change_reason.as_deref().unwrap_or_default().trim();
    if change_reason.is_empty() {
        return Ok(history_action_response(
            wants_json,
            false,
            422,
            "Alasan perubahan status wajib diisi.",
        ));
    }

    let actor_id = user.id;
    let action = form.action.as_str();
    let connection = laravel::db::default_connection()?;
    let result = connection
        .transaction(async |tx| {
            match action {
                "edit_cuti_status" => {
                    let request = laravel::db::query!(
                        tx,
                        "SELECT c.user_id, c.request_code, DATE_FORMAT(c.start_date, '%Y-%m-%d') AS start_date, DATE_FORMAT(c.end_date, '%Y-%m-%d') AS end_date, c.days_total, c.status, u.full_name, u.position FROM cuti_requests c INNER JOIN user_rh u ON u.id = c.user_id WHERE c.id = {request_id} FOR UPDATE"
                    )
                    .select_one_as::<LockedCutiRequest>()
                    .await?;
                    let Some(request) = request else {
                        return Ok(Err(DecisionFailure::NotFound));
                    };
                    let old_status = request.status.as_str();
                    laravel::db::query!(
                        tx,
                        "UPDATE cuti_requests SET status = {new_status}, approved_by = IF({new_status} = 'approved', {actor_id}, NULL), approved_at = IF({new_status} = 'approved', NOW(), NULL), rejection_reason = IF({new_status} = 'rejected', {change_reason}, NULL), status_change_reason = {change_reason}, status_changed_by = {actor_id}, status_changed_at = NOW(), updated_at = NOW() WHERE id = {request_id}"
                    )
                    .update()
                    .await?;
                    let target_user_id = request.user_id;
                    if new_status == "approved" {
                        laravel::db::query!(
                            tx,
                            "UPDATE user_rh SET cuti_start_date = {request.start_date}, cuti_end_date = {request.end_date}, cuti_days_total = {request.days_total}, cuti_status = 'active', cuti_approved_by = {actor_id}, cuti_approved_at = NOW() WHERE id = {target_user_id}"
                        )
                        .update()
                        .await?;
                    } else if old_status == "approved" {
                        laravel::db::query!(
                            tx,
                            "UPDATE user_rh SET cuti_start_date = NULL, cuti_end_date = NULL, cuti_days_total = NULL, cuti_status = 'inactive', cuti_approved_by = NULL, cuti_approved_at = NULL WHERE id = {target_user_id} AND cuti_status = 'active' AND cuti_start_date = {request.start_date} AND cuti_end_date = {request.end_date}"
                        )
                        .update()
                        .await?;
                    }
                    write_account_log(tx, &request.full_name, request.position.as_deref(), target_user_id).await?;
                    let code = request.request_code.as_deref().unwrap_or("(tanpa kode)");
                    Ok(Ok(format!("Status {code} diubah dari {old_status} menjadi {new_status}.")))
                }
                "edit_resign_status" => {
                    let request = laravel::db::query!(
                        tx,
                        "SELECT r.user_id, r.request_code, r.reason_ic, r.reason_ooc, r.status, u.full_name, u.position FROM resign_requests r INNER JOIN user_rh u ON u.id = r.user_id WHERE r.id = {request_id} FOR UPDATE"
                    )
                    .select_one_as::<LockedResignRequest>()
                    .await?;
                    let Some(request) = request else {
                        return Ok(Err(DecisionFailure::NotFound));
                    };
                    let old_status = request.status.as_str();
                    laravel::db::query!(
                        tx,
                        "UPDATE resign_requests SET status = {new_status}, approved_by = IF({new_status} = 'approved', {actor_id}, NULL), approved_at = IF({new_status} = 'approved', NOW(), NULL), rejection_reason = IF({new_status} = 'rejected', {change_reason}, NULL), status_change_reason = {change_reason}, status_changed_by = {actor_id}, status_changed_at = NOW(), updated_at = NOW() WHERE id = {request_id}"
                    )
                    .update()
                    .await?;
                    let target_user_id = request.user_id;
                    let resign_reason = format!(
                        "IC: {}\nOOC: {}",
                        request.reason_ic.as_deref().unwrap_or_default(),
                        request.reason_ooc.as_deref().unwrap_or_default()
                    );
                    if new_status == "approved" {
                        laravel::db::query!(
                            tx,
                            "UPDATE user_rh SET is_active = 0, resign_reason = {resign_reason}, resigned_by = {actor_id}, resigned_at = NOW() WHERE id = {target_user_id}"
                        )
                        .update()
                        .await?;
                        laravel::db::query!(tx, "DELETE FROM remember_tokens WHERE user_id = {target_user_id}")
                            .delete()
                            .await?;
                    } else if old_status == "approved" {
                        laravel::db::query!(
                            tx,
                            "UPDATE user_rh SET is_active = 1, resign_reason = NULL, resigned_by = NULL, resigned_at = NULL WHERE id = {target_user_id} AND is_active = 0 AND resign_reason = {resign_reason}"
                        )
                        .update()
                        .await?;
                    }
                    write_account_log(tx, &request.full_name, request.position.as_deref(), target_user_id).await?;
                    let code = request.request_code.as_deref().unwrap_or("(tanpa kode)");
                    Ok(Ok(format!("Status {code} diubah dari {old_status} menjadi {new_status}.")))
                }
                _ => Ok(Err(DecisionFailure::InvalidRequest)),
            }
        })
        .await?;
    match result {
        Ok(message) => Ok(history_action_response(wants_json, true, 200, &message)),
        Err(failure) => {
            let (status, message) = match failure {
                DecisionFailure::InvalidRequest => (400, "Jenis perubahan status tidak valid."),
                DecisionFailure::NotFound => (404, "Pengajuan tidak ditemukan."),
                DecisionFailure::AlreadyProcessed => (409, "Pengajuan sudah diproses."),
            };
            Ok(history_action_response(wants_json, false, status, message))
        }
    }
}

fn history_action_response(wants_json: bool, success: bool, status: u16, message: &str) -> Response {
    if wants_json {
        return Json(serde_json::json!({"success": success, "message": message}))
            .into_response()
            .with_status(status)
            .with_header("cache-control", "no-store");
    }
    let key = if success { "success" } else { "error" };
    Redirect::to("/hr/leave-history").with(key, message).into_response()
}

fn decision_response(wants_json: bool, success: bool, status: u16, message: &str) -> Response {
    if wants_json {
        return Json(serde_json::json!({"success": success, "message": message}))
            .into_response()
            .with_status(status)
            .with_header("cache-control", "no-store");
    }
    let key = if success { "success" } else { "error" };
    Redirect::to("/hr/leave-requests?tab=approval")
        .with(key, message)
        .into_response()
}

fn submission_response(wants_json: bool, page: &str, json_message: &str, flash_message: String) -> Response {
    if wants_json {
        return Json(serde_json::json!({"success": true, "message": json_message}))
            .into_response()
            .with_header("cache-control", "no-store");
    }
    Redirect::to(page).with("success", flash_message).into_response()
}

fn parse_date(value: &str) -> Option<time::Date> {
    let format = time::format_description::parse_borrowed::<1>("[year]-[month]-[day]").ok()?;
    time::Date::parse(value, &format).ok()
}

fn format_date(date: time::Date) -> String {
    format!("{:04}-{:02}-{:02}", date.year(), u8::from(date.month()), date.day())
}

fn request_code(prefix: &str) -> laravel::Result<String> {
    let jakarta = time::UtcOffset::from_hms(7, 0, 0).unwrap_or(time::UtcOffset::UTC);
    let today = time::OffsetDateTime::now_utc().to_offset(jakarta).date();
    let mut random = [0_u8; 2];
    getrandom::fill(&mut random).map_err(|_| laravel::Error::msg("Gagal membuat kode pengajuan."))?;
    Ok(format!(
        "{prefix}-{:04}{:02}{:02}-{:02X}{:02X}",
        today.year(),
        u8::from(today.month()),
        today.day(),
        random[0],
        random[1]
    ))
}

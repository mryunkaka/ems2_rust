use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde::Serialize;

use crate::authorization::can_approve_cuti_resign;
use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreLeaveRequest {
    action: String,
    request_id: Option<i64>,
    start_date: Option<String>,
    end_date: Option<String>,
    reason_ic: Option<String>,
    reason_ooc: Option<String>,
    manager_approval_reply: Option<String>,
    rejection_reason: Option<String>,
    ajax: Option<String>,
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

pub async fn page(Authenticated(_user): Authenticated<User>, session: Session) -> laravel::view::Html {
    crate::http::handlers::frontend::shell(session.get("error"), session.get("success"), None)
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
        "pending_cuti": pending_cuti,
        "pending_resign": pending_resign,
    }))
    .into_response()
    .with_header("cache-control", "no-store, no-cache, must-revalidate"))
}

pub async fn process(
    Authenticated(user): Authenticated<User>,
    input: ValidRequest<StoreLeaveRequest>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    let wants_json = form.ajax.as_deref() == Some("1")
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

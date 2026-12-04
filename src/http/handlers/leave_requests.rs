use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde::Serialize;

use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreLeaveRequest {
    action: String,
    start_date: Option<String>,
    end_date: Option<String>,
    reason_ic: Option<String>,
    reason_ooc: Option<String>,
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
    Ok(Json(serde_json::json!({
        "cuti": cuti,
        "resign": resign,
    }))
    .into_response()
    .with_header("cache-control", "no-store, no-cache, must-revalidate"))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    input: ValidRequest<StoreLeaveRequest>,
) -> laravel::Result<Redirect> {
    let (form, _) = input.into_parts();
    let tab = if form.action == "submit_resign" {
        "resign"
    } else {
        "cuti"
    };
    let page = format!("/hr/leave-requests?tab={tab}");
    let reason_ic = form.reason_ic.unwrap_or_default().trim().to_owned();
    let reason_ooc = form.reason_ooc.unwrap_or_default().trim().to_owned();
    if reason_ic.is_empty() || reason_ooc.is_empty() {
        return Ok(Redirect::to(page).with("error", "Alasan IC dan OOC wajib diisi."));
    }

    match form.action.as_str() {
        "submit_cuti" => {
            let (Some(start), Some(end)) = (form.start_date.as_deref(), form.end_date.as_deref()) else {
                return Ok(Redirect::to(page).with("error", "Tanggal cuti wajib diisi."));
            };
            let (Some(start_date), Some(end_date)) = (parse_date(start), parse_date(end)) else {
                return Ok(Redirect::to(page).with("error", "Format tanggal tidak valid."));
            };
            if start_date > end_date {
                return Ok(Redirect::to(page).with("error", "Tanggal mulai tidak boleh setelah tanggal selesai."));
            }
            let jakarta = time::UtcOffset::from_hms(7, 0, 0).unwrap_or(time::UtcOffset::UTC);
            if start_date < time::OffsetDateTime::now_utc().to_offset(jakarta).date() {
                return Ok(Redirect::to(page).with("error", "Tanggal mulai tidak boleh di masa lalu."));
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
            Ok(Redirect::to(page).with(
                "success",
                format!("Pengajuan cuti berhasil dikirim dengan kode {request_code}. Menunggu approval."),
            ))
        }
        "submit_resign" => {
            let request_code = request_code("RS")?;
            laravel::db::query!(
                "INSERT INTO resign_requests (user_id, request_code, reason_ic, reason_ooc, status) VALUES ({user.id}, {request_code}, {reason_ic}, {reason_ooc}, 'pending')"
            )
            .insert()
            .await?;
            Ok(Redirect::to(page).with(
                "success",
                format!("Pengajuan resign berhasil dikirim dengan kode {request_code}. Menunggu approval."),
            ))
        }
        _ => Ok(Redirect::to(page).with("error", "Jenis pengajuan tidak valid.")),
    }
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

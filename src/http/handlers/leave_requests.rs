use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{IntoResponse, Json, Params, Query, Redirect, StatusCode, Valid};
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::{Value, json};

use crate::models::UserRh;

#[laravel::input]
#[validate(authenticated)]
pub struct LeaveInput {
    #[validate(required, date)]
    start_date: String,
    #[validate(required, date)]
    end_date: String,
    #[validate(required, max_length(4000))]
    reason_ic: String,
    #[validate(required, max_length(4000))]
    reason_ooc: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ResignInput {
    #[validate(required, max_length(4000))]
    reason_ic: String,
    #[validate(required, max_length(4000))]
    reason_ooc: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct DecisionInput {
    #[validate(required, one_of("approved", "rejected"))]
    status: String,
    #[validate(max_length(2000))]
    reason: Option<String>,
}

#[laravel::query]
pub struct LeaveTabs {
    tab: Option<String>,
}

#[derive(Serialize)]
struct Request {
    id: i32,
    kind: String,
    code: Option<String>,
    name: String,
    position: Option<String>,
    batch: Option<i32>,
    role: Option<String>,
    start: Option<String>,
    end: Option<String>,
    days: Option<i32>,
    reason_ic: Option<String>,
    reason_ooc: Option<String>,
    status: String,
    created: String,
    reviewer: Option<String>,
    reviewed: Option<String>,
    reply: Option<String>,
}

#[laravel::query]
pub struct DetailQuery {
    action: Option<String>,
    request_id: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyAction {
    action: String,
    request_id: Option<i32>,
    start_date: Option<String>,
    end_date: Option<String>,
    reason_ic: Option<String>,
    reason_ooc: Option<String>,
    manager_approval_reply: Option<String>,
    rejection_reason: Option<String>,
    status: Option<String>,
    status_change_reason: Option<String>,
    ajax: Option<String>,
}

fn legacy_error(status: StatusCode, message: &str) -> laravel::http::Response {
    (status, Json(json!({"success":false,"error":message}))).into_response()
}

pub async fn legacy_action(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyAction>,
) -> laravel::Result<laravel::http::Response> {
    let action = form.action.as_str();
    if action == "submit_cuti" || action == "submit_resign" {
        let ic = form.reason_ic.unwrap_or_default();
        let ooc = form.reason_ooc.unwrap_or_default();
        if ic.trim().is_empty() || ooc.trim().is_empty() || ic.chars().count() > 4000 || ooc.chars().count() > 4000 {
            return Ok(legacy_error(
                StatusCode::UNPROCESSABLE_ENTITY,
                "Alasan IC dan OOC wajib diisi, maksimal 4000 karakter.",
            ));
        }
        let (code, label) = if action == "submit_cuti" {
            let start = form.start_date.unwrap_or_default();
            let end = form.end_date.unwrap_or_default();
            let date_valid = |s: &str| {
                chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
                    .is_ok_and(|date| date.format("%Y-%m-%d").to_string() == s)
            };
            if !date_valid(&start) || !date_valid(&end) {
                return Ok(legacy_error(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "Format tanggal tidak valid.",
                ));
            }
            let valid = db::query!("SELECT {start}::date >= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date AND {end}::date >= {start}::date AS valid")
                .select_one().await?.expect("date validation").try_get::<bool>("valid")?;
            if !valid {
                return Ok(legacy_error(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "Tanggal mulai tidak boleh di masa lalu atau setelah tanggal selesai.",
                ));
            }
            (
                submit_leave(
                    &user,
                    LeaveInput {
                        start_date: start,
                        end_date: end,
                        reason_ic: ic,
                        reason_ooc: ooc,
                    },
                )
                .await?,
                "cuti",
            )
        } else {
            (
                submit_resign(
                    &user,
                    ResignInput {
                        reason_ic: ic,
                        reason_ooc: ooc,
                    },
                )
                .await?,
                "resign",
            )
        };
        if form
            .ajax
            .as_deref()
            .is_none_or(|value| value.is_empty() || value == "0")
        {
            let destination = if label == "resign" {
                "/dashboard/leave-requests?tab=resign"
            } else {
                "/dashboard/leave-requests"
            };
            return Ok(Redirect::to(destination)
                .with(
                    "status",
                    format!("Pengajuan {label} {code} berhasil dikirim. Menunggu approval."),
                )
                .into_response());
        }
        return Ok(Json(
            json!({"success":true,"message":format!("Pengajuan {label} berhasil dikirim dengan kode {code}")}),
        )
        .into_response());
    }
    let id = form.request_id.filter(|id| *id > 0).unwrap_or(0);
    if id == 0 {
        return Ok(legacy_error(StatusCode::BAD_REQUEST, "Request ID tidak valid."));
    }
    if !can_review(&user) {
        return Ok(legacy_error(
            StatusCode::FORBIDDEN,
            "Anda tidak berwenang melakukan approval.",
        ));
    }
    match action {
        "approve_cuti" | "reject_cuti" | "approve_resign" | "reject_resign" => {
            let kind = if action.ends_with("cuti") { "leave" } else { "resign" };
            let approved = action.starts_with("approve");
            let reason = if approved {
                form.manager_approval_reply
            } else {
                form.rejection_reason
            };
            if reason.as_ref().is_some_and(|s| s.chars().count() > 2000) {
                return Ok(legacy_error(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "Alasan maksimal 2000 karakter.",
                ));
            }
            let length = reason.as_deref().unwrap_or("").trim().chars().count();
            if (!approved && length == 0) || (approved && kind == "leave" && length < 20) {
                return Ok(legacy_error(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "Alasan wajib diisi. Balasan persetujuan cuti minimal 20 karakter.",
                ));
            }
            let changed = apply_decision(
                &user,
                kind,
                id,
                DecisionInput {
                    status: if approved { "approved" } else { "rejected" }.to_owned(),
                    reason,
                },
            )
            .await?;
            let (code, name) = match changed {
                Decision::Applied(code, name) => (code, name),
                Decision::Missing => {
                    return Ok(legacy_error(
                        StatusCode::NOT_FOUND,
                        "Request tidak ditemukan atau sudah diproses.",
                    ));
                }
                Decision::Overlap => {
                    return Ok(legacy_error(
                        StatusCode::UNPROCESSABLE_ENTITY,
                        "Periode bertabrakan dengan cuti yang telah disetujui.",
                    ));
                }
            };
            let message = match (kind, approved) {
                ("leave", true) => format!("Pengajuan cuti {code} berhasil disetujui"),
                ("leave", false) => format!("Pengajuan cuti {code} berhasil ditolak"),
                (_, true) => format!("Pengajuan resign {code} berhasil disetujui. User {name} telah dinonaktifkan."),
                (_, false) => format!("Pengajuan resign {code} berhasil ditolak"),
            };
            return Ok(Json(json!({"success":true,"message":message})).into_response());
        }
        "edit_cuti_status" | "edit_resign_status" => {
            let status = form.status.unwrap_or_default();
            let reason = form.status_change_reason.unwrap_or_default();
            if !matches!(status.as_str(), "pending" | "approved" | "rejected")
                || reason.trim().is_empty()
                || reason.chars().count() > 2000
            {
                return Ok(legacy_error(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "Status atau alasan perubahan tidak valid.",
                ));
            }
            let input = super::leave_monitoring::HistoryStatusInput { status, reason };
            let correction = if action == "edit_cuti_status" {
                super::leave_monitoring::apply_leave_correction(&user, id, input).await?
            } else {
                super::leave_monitoring::apply_resign_correction(&user, id, input).await?
            };
            match correction {
                super::leave_monitoring::Correction::Missing => {
                    return Ok(legacy_error(StatusCode::NOT_FOUND, "Request tidak ditemukan."));
                }
                super::leave_monitoring::Correction::Overlap => {
                    return Ok(legacy_error(
                        StatusCode::UNPROCESSABLE_ENTITY,
                        "Periode bertabrakan dengan cuti yang telah disetujui.",
                    ));
                }
                super::leave_monitoring::Correction::Updated => {}
            }
        }
        _ => return Ok(legacy_error(StatusCode::BAD_REQUEST, "Action tidak dikenali.")),
    }
    Ok(Json(json!({"success":true,"message":"Perubahan pengajuan berhasil disimpan."})).into_response())
}

pub async fn legacy_detail(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<DetailQuery>,
) -> laravel::Result<laravel::http::Response> {
    let kind = match query.action.as_deref().map(str::trim) {
        Some("get_cuti_detail") => "leave",
        Some("get_resign_detail") => "resign",
        _ => return Ok(legacy_error(StatusCode::BAD_REQUEST, "Action tidak dikenali")),
    };
    let Some(id) = query
        .request_id
        .as_deref()
        .and_then(|id| id.parse::<i32>().ok())
        .filter(|id| *id > 0)
    else {
        return Ok(legacy_error(StatusCode::BAD_REQUEST, "Request ID tidak valid"));
    };
    let actor = user.id as i32;
    let reviewer = can_review(&user);
    let row = db::query!(
        r#"WITH requests AS (
        SELECT id,user_id,'leave' AS kind,to_jsonb(r) AS data,approved_by FROM cuti_requests r
        UNION ALL
        SELECT id,user_id,'resign',to_jsonb(r),approved_by FROM resign_requests r
      ) SELECT (r.data || jsonb_build_object('full_name',u.full_name,'position',u.position,
        'batch',u.batch,'role',u.role,'approved_by_name',a.full_name))::text AS data
      FROM requests r JOIN user_rh u ON u.id=r.user_id
      LEFT JOIN user_rh a ON a.id=r.approved_by
      WHERE r.id={id} AND r.kind={kind} AND (r.user_id={actor} OR {reviewer})"#
    )
    .select_one()
    .await?;
    let Some(row) = row else {
        return Ok(legacy_error(StatusCode::NOT_FOUND, "Request tidak ditemukan"));
    };
    let data: String = row.try_get("data")?;
    let data: Value = serde_json::from_str(&data).map_err(|e| laravel::Error::msg(e.to_string()))?;
    Ok(Json(json!({"success": true, "data": data})).into_response())
}

pub async fn index(Authenticated(user): Authenticated<UserRh>, Query(tabs): Query<LeaveTabs>) -> laravel::Result<Page> {
    let can_review = can_review(&user);
    let tab = match tabs.tab.as_deref() {
        Some("resign") => "resign",
        Some("approval") if can_review => "approval",
        _ => "cuti",
    };
    let requests = list(&user, false).await?;
    let pending = if can_review {
        list(&user, true).await?
    } else {
        Vec::new()
    };
    let today = db::query!("SELECT (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date::text AS today")
        .select_one()
        .await?
        .expect("current date")
        .try_get::<String>("today")?;
    Ok(inertia::render(
        "LeaveRequests",
        props! { requests, pending, can_review, today, tab },
    ))
}

pub async fn leave(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LeaveInput>,
) -> laravel::Result<Redirect> {
    let code = submit_leave(&user, form).await?;
    Ok(Redirect::to("/dashboard/leave-requests").with(
        "status",
        format!("Pengajuan cuti {code} berhasil dikirim. Menunggu approval."),
    ))
}

async fn submit_leave(user: &UserRh, form: LeaveInput) -> laravel::Result<String> {
    if form.reason_ic.trim().is_empty() || form.reason_ooc.trim().is_empty() {
        invalid!(reason_ic => "Alasan IC dan OOC wajib diisi.");
    }
    let id = user.id as i32;
    let start = &form.start_date;
    let end = &form.end_date;
    let ic = form.reason_ic.trim();
    let ooc = form.reason_ooc.trim();
    let saved = db::transaction(async |tx| {
        db::query!(tx, "SELECT id FROM user_rh WHERE id = {id} FOR UPDATE")
            .select_one()
            .await?;
        let valid = db::query!(
            tx,
            r#"SELECT ({start}::date >= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date
          AND {end}::date >= {start}::date) AS valid"#
        )
        .select_one()
        .await?
        .expect("date validation");
        if !valid.try_get::<bool>("valid")? {
            return Ok(None);
        }
        db::query!(tx, "SELECT 1 FROM pg_advisory_xact_lock(837210)")
            .select_one()
            .await?;
        let inserted = db::query!(
            tx,
            r#"WITH codes AS MATERIALIZED (
          SELECT 'CU-' || TO_CHAR(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta','YYYYMMDD') || '-' ||
            UPPER(LPAD(TO_HEX(FLOOR(random()*65536)::integer),4,'0')) AS code FROM generate_series(1,100)
        ) INSERT INTO cuti_requests (user_id,request_code,start_date,end_date,days_total,
          reason_ic,reason_ooc,status,created_at,updated_at)
          SELECT {id},code,{start}::date,{end}::date,({end}::date - {start}::date + 1),{ic},{ooc},'pending',
            CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
          FROM codes WHERE NOT EXISTS (SELECT 1 FROM cuti_requests WHERE request_code=code) LIMIT 1
          RETURNING request_code"#
        )
        .select_one()
        .await?;
        Ok(inserted.map(|row| row.try_get::<String>("request_code")).transpose()?)
    })
    .await?;
    let Some(code) = saved else {
        invalid!(start_date => "Tanggal mulai tidak boleh di masa lalu atau setelah tanggal selesai.");
    };
    Ok(code)
}

pub async fn resign(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<ResignInput>,
) -> laravel::Result<Redirect> {
    let code = submit_resign(&user, form).await?;
    Ok(Redirect::to("/dashboard/leave-requests?tab=resign").with(
        "status",
        format!("Pengajuan resign {code} berhasil dikirim. Menunggu approval."),
    ))
}

async fn submit_resign(user: &UserRh, form: ResignInput) -> laravel::Result<String> {
    if form.reason_ic.trim().is_empty() || form.reason_ooc.trim().is_empty() {
        invalid!(reason_ic => "Alasan IC dan OOC wajib diisi.");
    }
    let id = user.id as i32;
    let ic = form.reason_ic.trim();
    let ooc = form.reason_ooc.trim();
    let saved = db::transaction(async |tx| {
        db::query!(tx, "SELECT id FROM user_rh WHERE id = {id} FOR UPDATE")
            .select_one()
            .await?;
        db::query!(tx, "SELECT 1 FROM pg_advisory_xact_lock(837211)")
            .select_one()
            .await?;
        let inserted = db::query!(
            tx,
            r#"WITH codes AS MATERIALIZED (
          SELECT 'RE-' || TO_CHAR(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta','YYYYMMDD') || '-' ||
            UPPER(LPAD(TO_HEX(FLOOR(random()*65536)::integer),4,'0')) AS code FROM generate_series(1,100)
        ) INSERT INTO resign_requests (user_id,request_code,reason_ic,reason_ooc,status,created_at,updated_at)
          SELECT {id},code,{ic},{ooc},'pending',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
            CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
          FROM codes WHERE NOT EXISTS (SELECT 1 FROM resign_requests WHERE request_code=code) LIMIT 1
          RETURNING request_code"#
        )
        .select_one()
        .await?;
        Ok(inserted.map(|row| row.try_get::<String>("request_code")).transpose()?)
    })
    .await?;
    let Some(code) = saved else {
        invalid!(reason_ic => "Pengajuan resign gagal disimpan.");
    };
    Ok(code)
}

pub async fn decide(
    Authenticated(manager): Authenticated<UserRh>,
    Params((kind, id)): Params<(String, i32)>,
    Valid(form): Valid<DecisionInput>,
) -> laravel::Result<Redirect> {
    match apply_decision(&manager, &kind, id, form).await? {
        Decision::Applied(..) => {}
        Decision::Missing => laravel::abort!(404),
        Decision::Overlap => invalid!(status => "Periode bertabrakan dengan cuti yang telah disetujui."),
    }
    Ok(Redirect::to("/dashboard/leave-requests?tab=approval").with("status", "Keputusan berhasil disimpan."))
}

enum Decision {
    Applied(String, String),
    Missing,
    Overlap,
}

async fn apply_decision(manager: &UserRh, kind: &str, id: i32, form: DecisionInput) -> laravel::Result<Decision> {
    if !can_review(manager) {
        laravel::abort!(403);
    }
    if kind != "leave" && kind != "resign" {
        laravel::abort!(404);
    }
    let reason = form.reason.as_deref().unwrap_or("").trim().to_owned();
    if form.status == "rejected" && reason.is_empty() {
        invalid!(reason => "Alasan penolakan wajib diisi.");
    }
    if kind == "leave" && form.status == "approved" && reason.chars().count() < 20 {
        invalid!(reason => "Balasan persetujuan minimal 20 karakter.");
    }
    let status = &form.status;
    let actor = manager.id as i32;
    let changed = db::transaction(async |tx| {
        let row = if kind == "leave" {
            db::query!(
                tx,
                r#"SELECT r.user_id, coalesce(r.request_code,'') AS request_code, u.full_name, r.start_date::text AS start_date, r.end_date::text AS end_date
              FROM cuti_requests r JOIN user_rh u ON u.id = r.user_id
              WHERE r.id = {id} AND r.status = 'pending' FOR UPDATE OF r, u"#
            )
            .select_one()
            .await?
        } else {
            db::query!(
                tx,
                r#"SELECT r.user_id, coalesce(r.request_code,'') AS request_code, u.full_name, NULL::text AS start_date, NULL::text AS end_date
              FROM resign_requests r JOIN user_rh u ON u.id = r.user_id
              WHERE r.id = {id} AND r.status = 'pending' FOR UPDATE OF r, u"#
            )
            .select_one()
            .await?
        };
        let Some(row) = row else {
            return Ok(Decision::Missing);
        };
        let target: i32 = row.try_get("user_id")?;
        if kind == "leave" {
            if form.status == "approved" {
                let overlap = db::query!(tx, r#"SELECT existing.id FROM cuti_requests existing
                  JOIN cuti_requests incoming ON incoming.id={id}
                  WHERE existing.user_id={target} AND existing.id<>{id} AND existing.status='approved'
                    AND existing.start_date<=incoming.end_date
                    AND COALESCE(existing.actual_end_date,existing.end_date)>=incoming.start_date
                  LIMIT 1"#).select_one().await?;
                if overlap.is_some() {
                    return Ok(Decision::Overlap);
                }
            }
            db::query!(
                tx,
                r#"UPDATE cuti_requests SET status = {status}, approved_by = {actor},
              approved_at = CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
              rejection_reason = CASE WHEN {status} = 'rejected' THEN {reason} ELSE NULL END,
              manager_approval_reply = CASE WHEN {status} = 'approved' THEN {reason} ELSE NULL END,
              updated_at = CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' WHERE id = {id}"#
            )
            .statement()
            .await?;
            if form.status == "approved" {
                db::query!(tx, r#"UPDATE user_rh u SET cuti_status='active', cuti_start_date=r.start_date,
                  cuti_end_date=r.end_date, cuti_days_total=r.days_total, cuti_approved_by={actor},
                  cuti_approved_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
                  FROM cuti_requests r WHERE r.id={id} AND u.id=r.user_id"#).statement().await?;
            }
            db::query!(tx, r#"INSERT INTO account_logs (user_id,full_name_after,position_after,pin_changed,created_at)
              SELECT id,full_name,coalesce(position,''),0,CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' FROM user_rh WHERE id={target}"#)
              .statement().await?;
        } else {
            db::query!(
                tx,
                r#"UPDATE resign_requests SET status = {status}, approved_by = {actor},
              approved_at = CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
              rejection_reason = CASE WHEN {status} = 'rejected' THEN {reason} ELSE NULL END,
              updated_at = CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' WHERE id = {id}"#
            )
            .statement()
            .await?;
            if form.status == "approved" {
                db::query!(
                    tx,
                    r#"UPDATE user_rh SET is_active = 0, resigned_at = CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
                  resigned_by = {actor}, remember_token = NULL,
                  resign_reason = (SELECT 'IC: ' || coalesce(reason_ic,'') || chr(10) || 'OOC: ' || coalesce(reason_ooc,'') FROM resign_requests WHERE id = {id})
                  WHERE id = {target}"#
                )
                .statement()
                .await?;
                revoke_resigned_sessions(tx, target).await?;
            }
            db::query!(tx, r#"INSERT INTO account_logs (user_id,full_name_after,position_after,pin_changed,created_at)
              SELECT id,full_name,position,0,CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' FROM user_rh WHERE id={target}"#)
                .statement().await?;
        }
        let message = format!(
            "Pengajuan {} Anda telah {}. {}",
            if kind == "leave" { "cuti" } else { "resign" },
            if form.status == "approved" {
                "disetujui"
            } else {
                "ditolak"
            },
            reason
        );
        db::query!(
            tx,
            r#"INSERT INTO user_inbox (user_id, title, message, type, is_read, created_at)
            VALUES ({target}, 'Hasil Pengajuan', LEFT({message},255), 'leave_request', 0,
            CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')"#
        )
        .statement()
        .await?;
        Ok(Decision::Applied(row.try_get::<String>("request_code")?, row.try_get::<String>("full_name")?))
    })
    .await?;
    Ok(changed)
}

pub(super) async fn revoke_resigned_sessions(tx: &mut db::AnyTransaction<'_>, target: i32) -> laravel::Result<()> {
    db::query!(tx, "DELETE FROM sessions WHERE user_id={target}")
        .statement()
        .await?;
    db::query!(tx, "DELETE FROM remember_tokens WHERE user_id={target}")
        .statement()
        .await?;
    db::query!(
        tx,
        "UPDATE login_devices SET expires_at=CURRENT_TIMESTAMP WHERE user_id={target}"
    )
    .statement()
    .await?;
    db::query!(tx, "UPDATE user_rh SET remember_token=NULL WHERE id={target}")
        .statement()
        .await?;
    Ok(())
}

async fn list(user: &UserRh, pending: bool) -> laravel::Result<Vec<Request>> {
    let actor = user.id as i32;
    let rows = db::query!(
        r#"WITH requests AS (
        SELECT id, user_id, 'leave' AS kind, request_code, start_date, end_date, days_total,
          reason_ic, reason_ooc, status, created_at, approved_by, approved_at,
          COALESCE(rejection_reason, manager_approval_reply) AS reply FROM cuti_requests
        UNION ALL
        SELECT id, user_id, 'resign', request_code, NULL::date, NULL::date, NULL::integer,
          reason_ic, reason_ooc, status, created_at, approved_by, approved_at, rejection_reason FROM resign_requests
      ), ranked AS (
        SELECT *, row_number() OVER (PARTITION BY kind ORDER BY
          CASE WHEN {pending} THEN created_at END ASC,
          CASE WHEN NOT {pending} THEN created_at END DESC, id DESC) AS row_num
        FROM requests WHERE CASE WHEN {pending} THEN status='pending' ELSE user_id={actor} END
      ) SELECT r.id, r.kind, r.request_code, u.full_name, u.position, u.batch, u.role,
        r.start_date::text AS start_date, r.end_date::text AS end_date, r.days_total,
        r.reason_ic, r.reason_ooc, r.status, TO_CHAR(r.created_at,'YYYY-MM-DD HH24:MI') AS created,
        reviewer.full_name AS reviewer, TO_CHAR(r.approved_at,'YYYY-MM-DD HH24:MI') AS reviewed, r.reply
      FROM ranked r JOIN user_rh u ON u.id = r.user_id LEFT JOIN user_rh reviewer ON reviewer.id = r.approved_by
      WHERE r.row_num <= CASE WHEN {pending} THEN 100 ELSE 50 END
      ORDER BY CASE WHEN {pending} THEN r.created_at END ASC,
        CASE WHEN NOT {pending} THEN r.created_at END DESC, r.id DESC"#
    )
    .select()
    .await?;
    rows.into_iter()
        .map(|r| -> laravel::Result<Request> {
            Ok(Request {
                id: r.try_get("id")?,
                kind: r.try_get("kind")?,
                code: r.try_get("request_code")?,
                name: r.try_get("full_name")?,
                position: r.try_get("position")?,
                batch: r.try_get("batch")?,
                role: r.try_get("role")?,
                start: r.try_get("start_date")?,
                end: r.try_get("end_date")?,
                days: r.try_get("days_total")?,
                reason_ic: r.try_get("reason_ic")?,
                reason_ooc: r.try_get("reason_ooc")?,
                status: r.try_get("status")?,
                created: r.try_get("created")?,
                reviewer: r.try_get("reviewer")?,
                reviewed: r.try_get("reviewed")?,
                reply: r.try_get("reply")?,
            })
        })
        .collect()
}

pub fn can_review(user: &UserRh) -> bool {
    let role = crate::http::middleware::normalize_role(&user.role);
    matches!(
        role.as_str(),
        "probation manager" | "assisten manager" | "lead manager" | "head manager" | "vice director" | "director"
    )
}

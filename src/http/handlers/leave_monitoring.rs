use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::Query;
use laravel::prelude::{IntoResponse, Json, StatusCode};
use serde::Serialize;
use serde_json::json;

use crate::http::handlers::leave_requests::can_review;
use crate::models::UserRh;

#[laravel::query]
pub struct MonitoringFilters {
    #[validate(one_of("all", "active", "on_cuti", "resigned", "pending", "scheduled"))]
    status: Option<String>,
    #[validate(min_value(0))]
    batch: Option<i32>,
}

#[derive(Serialize)]
struct Medic {
    id: i32,
    name: String,
    division: Option<String>,
    position: Option<String>,
    batch: Option<i32>,
    status: String,
    on_leave: bool,
    start: Option<String>,
    end: Option<String>,
    latest_request_id: Option<i32>,
    latest_resign_id: Option<i32>,
    latest_resign_status: Option<String>,
    latest_resign_code: Option<String>,
    latest_code: Option<String>,
    latest_status: Option<String>,
    latest_start: Option<String>,
    latest_end: Option<String>,
    latest_days: Option<i32>,
    latest_created: Option<String>,
    reason_ic: Option<String>,
    reason_ooc: Option<String>,
    rejection_reason: Option<String>,
    approved_count: i64,
    resigned_at: Option<String>,
    resigned_by: Option<String>,
    resign_reason: Option<String>,
    returned_at: Option<String>,
    returned_by: Option<String>,
    approved_by: Option<String>,
}

#[derive(Serialize)]
struct History {
    id: i32,
    user_id: i32,
    active: bool,
    name: String,
    division: Option<String>,
    position: Option<String>,
    code: Option<String>,
    start: String,
    end: String,
    days: i32,
    status: String,
    created: String,
    approver: Option<String>,
    returned: Option<String>,
    confirmed_by: Option<String>,
    early: bool,
    used_days: Option<i32>,
    reason: Option<String>,
    changed_at: Option<String>,
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<MonitoringFilters>,
) -> laravel::Result<Page> {
    if !can_review(&user) {
        laravel::abort!(403);
    }
    let status = filters.status.as_deref().unwrap_or("all");
    let batch = filters.batch;
    let rows = db::query!(r#"WITH users AS (
        SELECT * FROM user_rh
        WHERE ({batch}::integer IS NULL OR batch={batch}::integer)
          AND ({status} <> 'resigned' OR is_active=0)
          AND ({status} NOT IN ('active','on_cuti','pending','scheduled') OR is_active=1)
        ORDER BY is_active DESC, cuti_status DESC NULLS LAST, full_name, id LIMIT 500
      ) SELECT u.id, u.full_name, u.division, u.position, u.batch,
        CASE WHEN u.is_active = 0 THEN 'Resigned'
          WHEN r.status = 'pending' THEN 'Pending'
          WHEN u.cuti_status = 'active' AND u.cuti_start_date <= u.cuti_end_date
            AND (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date BETWEEN u.cuti_start_date AND u.cuti_end_date THEN 'On Leave'
          WHEN u.cuti_status = 'active' AND u.cuti_start_date <= u.cuti_end_date
            AND (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date < u.cuti_start_date THEN 'Scheduled'
          ELSE 'Active' END AS status,
        coalesce(u.cuti_status='active' AND (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date
          BETWEEN u.cuti_start_date AND u.cuti_end_date, false) AS on_leave,
        u.cuti_start_date::text AS start_date, u.cuti_end_date::text AS end_date,
        r.id AS latest_request_id, r.request_code AS latest_code, r.status AS latest_status,
        rr.id AS latest_resign_id, rr.status AS latest_resign_status, rr.request_code AS latest_resign_code,
        r.start_date::text AS latest_start, r.end_date::text AS latest_end, r.days_total AS latest_days,
        to_char(r.created_at,'YYYY-MM-DD HH24:MI') AS latest_created,
        r.reason_ic, r.reason_ooc, r.rejection_reason,
        (SELECT count(*) FROM cuti_requests c WHERE c.user_id=u.id AND c.status='approved') AS approved_count,
        to_char(u.resigned_at,'YYYY-MM-DD HH24:MI') AS resigned_at, resigner.full_name AS resigned_by,
        u.resign_reason, to_char(u.cuti_ended_at,'YYYY-MM-DD HH24:MI') AS returned_at,
        returner.full_name AS returned_by, approver.full_name AS approved_by
      FROM users u
      LEFT JOIN LATERAL (SELECT * FROM resign_requests q WHERE q.user_id=u.id
        ORDER BY q.created_at DESC,q.id DESC LIMIT 1) rr ON true
      LEFT JOIN LATERAL (SELECT * FROM cuti_requests c WHERE c.user_id=u.id
        ORDER BY c.created_at DESC, c.id DESC LIMIT 1) r ON true
      LEFT JOIN user_rh resigner ON resigner.id=u.resigned_by
      LEFT JOIN user_rh returner ON returner.id=u.cuti_ended_by
      LEFT JOIN user_rh approver ON approver.id=u.cuti_approved_by
      ORDER BY CASE WHEN u.is_active=0 THEN 3 WHEN r.status='pending' THEN 0
        WHEN u.cuti_status='active' AND u.cuti_start_date<=u.cuti_end_date
          AND (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date<u.cuti_start_date THEN 1
        WHEN u.cuti_status='active' AND u.cuti_start_date<=u.cuti_end_date
          AND (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date BETWEEN u.cuti_start_date AND u.cuti_end_date THEN 2
        ELSE 4 END, r.created_at DESC NULLS LAST, u.full_name, u.id"#).select().await?;
    let medics = rows
        .into_iter()
        .map(|r| -> laravel::Result<Medic> {
            Ok(Medic {
                id: r.try_get("id")?,
                name: r.try_get("full_name")?,
                division: r.try_get("division")?,
                position: r.try_get("position")?,
                batch: r.try_get("batch")?,
                status: r.try_get("status")?,
                on_leave: r.try_get("on_leave")?,
                start: r.try_get("start_date")?,
                end: r.try_get("end_date")?,
                latest_request_id: r.try_get("latest_request_id")?,
                latest_resign_id: r.try_get("latest_resign_id")?,
                latest_resign_status: r.try_get("latest_resign_status")?,
                latest_resign_code: r.try_get("latest_resign_code")?,
                latest_code: r.try_get("latest_code")?,
                latest_status: r.try_get("latest_status")?,
                latest_start: r.try_get("latest_start")?,
                latest_end: r.try_get("latest_end")?,
                latest_days: r.try_get("latest_days")?,
                latest_created: r.try_get("latest_created")?,
                reason_ic: r.try_get("reason_ic")?,
                reason_ooc: r.try_get("reason_ooc")?,
                rejection_reason: r.try_get("rejection_reason")?,
                approved_count: r.try_get("approved_count")?,
                resigned_at: r.try_get("resigned_at")?,
                resigned_by: r.try_get("resigned_by")?,
                resign_reason: r.try_get("resign_reason")?,
                returned_at: r.try_get("returned_at")?,
                returned_by: r.try_get("returned_by")?,
                approved_by: r.try_get("approved_by")?,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;
    let today = db::query!("SELECT (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date::text AS today")
        .select_one()
        .await?
        .expect("current date")
        .try_get::<String>("today")?;
    let batches = db::query!("SELECT DISTINCT batch FROM user_rh WHERE batch IS NOT NULL ORDER BY batch")
        .select()
        .await?
        .into_iter()
        .map(|row| row.try_get::<i32>("batch"))
        .collect::<laravel::Result<Vec<_>>>()?;
    Ok(inertia::render(
        "LeaveMonitoring",
        props! { medics, today, batches, filters => serde_json::json!({ "status": status, "batch": batch }) },
    ))
}

pub async fn history(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    if !can_view_history(&user).await? {
        laravel::abort!(403);
    }
    let can_edit = can_review(&user);
    let rows = db::query!(
        r#"SELECT r.id, r.user_id, (u.is_active = 1) AS active, u.full_name, u.division, u.position, r.request_code,
        r.start_date::text AS start_date, r.end_date::text AS end_date, r.days_total, r.status,
        TO_CHAR(r.created_at,'YYYY-MM-DD HH24:MI') AS created, approver.full_name AS approver,
        CASE WHEN r.status='approved' THEN COALESCE(r.actual_end_date,
          CASE WHEN returned.legacy_early THEN r.end_date END)::text END AS returned,
        CASE WHEN r.status='approved' AND r.actual_end_date IS NOT NULL THEN confirmer.full_name
          WHEN returned.legacy_early THEN legacy_confirmer.full_name END AS confirmed_by,
        CASE WHEN r.status='approved' AND r.actual_end_date IS NOT NULL
          THEN coalesce(r.actual_days_used,0)>0 AND r.actual_days_used<r.days_total
          ELSE coalesce(returned.legacy_early,false) END AS early,
        r.actual_days_used AS used_days, COALESCE(r.status_change_reason,r.rejection_reason) AS status_change_reason,
        to_char(r.status_changed_at,'YYYY-MM-DD HH24:MI') AS changed_at
        FROM cuti_requests r JOIN user_rh u ON u.id = r.user_id
        CROSS JOIN LATERAL (SELECT r.status='approved' AND r.actual_end_date IS NULL
          AND u.cuti_ended_at IS NOT NULL AND u.cuti_original_days>0 AND u.cuti_original_days=r.days_total
          AND abs(r.end_date-r.start_date)+1 < r.days_total AS legacy_early) returned
        LEFT JOIN user_rh approver ON approver.id = r.approved_by
        LEFT JOIN user_rh confirmer ON confirmer.id = r.returned_to_work_by
        LEFT JOIN user_rh legacy_confirmer ON legacy_confirmer.id = u.cuti_ended_by
        ORDER BY r.created_at DESC, r.id DESC"#
    )
    .select()
    .await?;
    let history = rows
        .into_iter()
        .map(|r| -> laravel::Result<History> {
            Ok(History {
                id: r.try_get("id")?,
                user_id: r.try_get("user_id")?,
                active: r.try_get::<Option<bool>>("active")?.unwrap_or(false),
                name: r.try_get("full_name")?,
                division: r.try_get("division")?,
                position: r.try_get("position")?,
                code: r.try_get("request_code")?,
                start: r.try_get("start_date")?,
                end: r.try_get("end_date")?,
                days: r.try_get("days_total")?,
                status: r.try_get("status")?,
                created: r.try_get("created")?,
                approver: r.try_get("approver")?,
                returned: r.try_get("returned")?,
                confirmed_by: r.try_get("confirmed_by")?,
                early: r.try_get::<Option<bool>>("early")?.unwrap_or(false),
                used_days: r.try_get("used_days")?,
                reason: r.try_get("status_change_reason")?,
                changed_at: r.try_get("changed_at")?,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;
    Ok(inertia::render("LeaveHistory", props! { history, can_edit }))
}

#[laravel::input]
#[validate(authenticated)]
pub struct ReturnInput {
    #[validate(max_length(2000))]
    notes: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyReturnInput {
    action: String,
    user_id: Option<i32>,
    notes: Option<String>,
}

pub async fn legacy_return(
    Authenticated(manager): Authenticated<UserRh>,
    laravel::prelude::Valid(form): laravel::prelude::Valid<LegacyReturnInput>,
) -> laravel::Result<laravel::http::Response> {
    let error =
        |status: StatusCode, message: &str| (status, Json(json!({"success":false,"error":message}))).into_response();
    if !can_review(&manager) {
        return Ok(error(StatusCode::FORBIDDEN, "Anda tidak berwenang melakukan aksi ini."));
    }
    if form.action != "kembali_cuti" {
        return Ok(error(StatusCode::BAD_REQUEST, "Action tidak dikenali."));
    }
    let Some(target) = form.user_id.filter(|id| *id > 0) else {
        return Ok(error(StatusCode::BAD_REQUEST, "User ID tidak valid."));
    };
    let notes = form.notes.unwrap_or_default();
    if notes.chars().count() > 2000 {
        return Ok(error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Catatan maksimal 2000 karakter.",
        ));
    }
    let Some((name, original, used)) = end_leave(&manager, target, &notes).await? else {
        return Ok(error(
            StatusCode::NOT_FOUND,
            "User tidak sedang cuti atau data tidak ditemukan.",
        ));
    };
    let message = format!(
        "{name} berhasil dikembalikan ke kerja. Cuti dipotong dari {original} hari menjadi {used} hari (dipotong {} hari).",
        (original - used).max(0)
    );
    Ok(Json(json!({"success":true,"message":message})).into_response())
}

#[laravel::input]
#[validate(authenticated)]
pub struct HistoryStatusInput {
    #[validate(required, one_of("pending", "approved", "rejected"))]
    pub status: String,
    #[validate(required, max_length(2000))]
    pub reason: String,
}

pub async fn expire_leaves() -> laravel::Result<i64> {
    db::transaction(async |tx| {
        let rows = db::query!(tx, r#"SELECT id,full_name,cuti_end_date::text AS end_date,cuti_days_total
          FROM user_rh WHERE cuti_status='active' AND cuti_end_date < (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date
          FOR UPDATE SKIP LOCKED"#).select().await?;
        let count = rows.len() as i64;
        for row in rows {
            let id: i32 = row.try_get("id")?;
            let name: String = row.try_get("full_name")?;
            let end: String = row.try_get("end_date")?;
            let days: Option<i32> = row.try_get("cuti_days_total")?;
            db::query!(tx, r#"UPDATE user_rh SET cuti_status='inactive',cuti_start_date=NULL,
              cuti_end_date=NULL,cuti_days_total=NULL,cuti_approved_by=NULL,cuti_approved_at=NULL
              WHERE id={id}"#).statement().await?;
            db::query!(tx, r#"INSERT INTO account_update_logs
              (target_user_id,target_name,action_type,summary,created_at)
              VALUES ({id},{name},'cuti_expired',LEFT('Cuti berakhir ' || {end} || ', hari: ' || coalesce({days}::text,'-'),255),
                CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')"#).statement().await?;
            db::query!(tx, r#"INSERT INTO account_logs
              (user_id,full_name_after,position_after,pin_changed,created_at)
              SELECT id,full_name,position,0,CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' FROM user_rh WHERE id={id}"#)
              .statement().await?;
        }
        Ok(count)
    }).await
}

pub async fn return_to_work(
    Authenticated(manager): Authenticated<UserRh>,
    laravel::prelude::Params(target): laravel::prelude::Params<i32>,
    laravel::prelude::Valid(form): laravel::prelude::Valid<ReturnInput>,
) -> laravel::Result<laravel::prelude::Redirect> {
    if end_leave(&manager, target, &form.notes.unwrap_or_default())
        .await?
        .is_none()
    {
        laravel::abort!(404);
    }
    Ok(laravel::prelude::Redirect::to("/dashboard/leave-monitoring")
        .with("status", "Status kembali bekerja berhasil disimpan."))
}

async fn end_leave(manager: &UserRh, target: i32, notes: &str) -> laravel::Result<Option<(String, i32, i32)>> {
    if !can_review(manager) {
        laravel::abort!(403);
    }
    let actor = manager.id as i32;
    let changed = db::transaction(async |tx| {
        let row = db::query!(tx, r#"SELECT full_name,coalesce(cuti_days_total,0) AS original,
          greatest(0,least((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date,cuti_end_date)-cuti_start_date+1) AS used
          FROM user_rh WHERE id={target} AND cuti_status='active'
          AND cuti_start_date IS NOT NULL AND cuti_end_date IS NOT NULL FOR UPDATE"#).select_one().await?;
        let Some(row) = row else { return Ok(None); };
        let result = (row.try_get::<String>("full_name")?, row.try_get::<i32>("original")?, row.try_get::<i32>("used")?);
        db::query!(tx, r#"WITH dates AS (
          SELECT cuti_start_date AS start_date, cuti_end_date AS end_date,
            (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date AS today,
            cuti_days_total AS original_days FROM user_rh WHERE id={target}
        ), used AS (
          SELECT *, GREATEST(0, LEAST(today,end_date) - start_date + 1) AS days_used FROM dates
        ) UPDATE cuti_requests r SET returned_to_work_at = CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
          returned_to_work_by={actor}, actual_end_date=d.today, actual_days_used=d.days_used,
          status_change_reason={notes}, status_changed_by={actor},
          status_changed_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
          updated_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
          FROM used d WHERE r.id=(SELECT id FROM cuti_requests WHERE user_id={target}
            AND start_date=d.start_date AND end_date=d.end_date AND status='approved'
            ORDER BY approved_at DESC NULLS LAST,id DESC LIMIT 1)"#).statement().await?;
        db::query!(tx, r#"UPDATE user_rh SET cuti_status='inactive',
          cuti_original_days=cuti_days_total,
          cuti_days_total=GREATEST(0, LEAST((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date,cuti_end_date) - cuti_start_date + 1),
          cuti_end_date=(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date,
          cuti_ended_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta', cuti_ended_by={actor}
          WHERE id={target}"#).statement().await?;
        db::query!(tx, r#"INSERT INTO account_logs (user_id,full_name_after,position_after,pin_changed,created_at)
          SELECT id,full_name,'',0,CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' FROM user_rh WHERE id={target}"#)
          .statement().await?;
        db::query!(tx, r#"INSERT INTO user_inbox (user_id, title, message, type, is_read, created_at)
          VALUES ({target}, 'Kembali Bekerja', 'Masa cuti Anda telah diakhiri oleh manajemen.', 'leave_request', 0,
          CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')"#).statement().await?;
        Ok(Some(result))
    }).await?;
    Ok(changed)
}

pub async fn update_history(
    Authenticated(manager): Authenticated<UserRh>,
    laravel::prelude::Params(id): laravel::prelude::Params<i32>,
    laravel::prelude::Valid(form): laravel::prelude::Valid<HistoryStatusInput>,
) -> laravel::Result<laravel::prelude::Redirect> {
    correct_leave(&manager, id, form).await
}

pub(super) enum Correction {
    Updated,
    Missing,
    Overlap,
}

pub(super) async fn correct_leave(
    manager: &UserRh,
    id: i32,
    form: HistoryStatusInput,
) -> laravel::Result<laravel::prelude::Redirect> {
    match apply_leave_correction(manager, id, form).await? {
        Correction::Missing => laravel::abort!(404),
        Correction::Overlap => {
            laravel::validation::invalid!(status => "Periode bertabrakan dengan cuti yang telah disetujui.")
        }
        Correction::Updated => Ok(laravel::prelude::Redirect::to("/dashboard/leave-history")
            .with("status", "Status cuti berhasil diperbarui.")),
    }
}

pub(super) async fn apply_leave_correction(
    manager: &UserRh,
    id: i32,
    form: HistoryStatusInput,
) -> laravel::Result<Correction> {
    if !can_review(manager) {
        laravel::abort!(403);
    }
    let reason = form.reason.trim();
    if reason.is_empty() {
        laravel::validation::invalid!(reason => "Alasan perubahan wajib diisi.");
    }
    let actor = manager.id as i32;
    let status = &form.status;
    let result = db::transaction(async |tx| {
        let row = db::query!(tx, r#"SELECT r.user_id, r.status, r.start_date::text AS start_date, r.end_date::text AS end_date
          FROM cuti_requests r JOIN user_rh u ON u.id = r.user_id
          WHERE r.id = {id}
          FOR UPDATE OF r, u"#).select_one().await?;
        let Some(row) = row else { return Ok(0); };
        let target: i32 = row.try_get("user_id")?;
        let old_status: String = row.try_get("status")?;
        let start: String = row.try_get("start_date")?;
        let end: String = row.try_get("end_date")?;
        if status == "approved" {
            let overlap = db::query!(tx, r#"SELECT id FROM cuti_requests WHERE user_id = {target} AND id <> {id}
              AND status = 'approved' AND start_date <= {end}::date AND COALESCE(actual_end_date,end_date) >= {start}::date LIMIT 1"#)
              .select_one().await?;
            if overlap.is_some() { return Ok(1); }
        }
        db::query!(tx, r#"UPDATE cuti_requests SET status = {status}, status_change_reason = {reason},
          status_changed_by = {actor}, status_changed_at = CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
          approved_by = CASE WHEN {status} = 'approved' THEN {actor} ELSE NULL END,
          approved_at = CASE WHEN {status} = 'approved' THEN CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' ELSE NULL END,
          rejection_reason = CASE WHEN {status} = 'rejected' THEN {reason} ELSE NULL END,
          updated_at = CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' WHERE id = {id}"#).statement().await?;
        let cleared = if old_status == "approved" && status != "approved" {
            db::query!(tx, r#"UPDATE user_rh SET cuti_status = 'inactive', cuti_start_date=NULL, cuti_end_date=NULL,
              cuti_days_total=NULL, cuti_original_days=NULL, cuti_approved_by=NULL, cuti_approved_at=NULL,
              cuti_ended_at=NULL, cuti_ended_by=NULL
              WHERE id = {target} AND cuti_status = 'active'
                AND cuti_start_date={start}::date AND cuti_end_date={end}::date RETURNING id"#)
              .select_one().await?.is_some()
        } else { false };
        if status == "approved" || cleared {
          db::query!(tx, r#"WITH next_leave AS (
          SELECT start_date, end_date, days_total, approved_by, approved_at FROM cuti_requests
          WHERE user_id = {target} AND status = 'approved' AND returned_to_work_at IS NULL
            AND end_date >= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date
          ORDER BY start_date, id LIMIT 1
        ) UPDATE user_rh u SET cuti_status = 'active', cuti_start_date = n.start_date, cuti_end_date = n.end_date,
          cuti_days_total = n.days_total, cuti_original_days = n.days_total, cuti_approved_by = n.approved_by,
          cuti_approved_at = n.approved_at, cuti_ended_at = NULL, cuti_ended_by = NULL
          FROM next_leave n WHERE u.id = {target} AND
            (u.cuti_status IS DISTINCT FROM 'active' OR
             (u.cuti_start_date=n.start_date AND u.cuti_end_date=n.end_date))"#).statement().await?;
        }
        db::query!(tx, r#"INSERT INTO account_logs (user_id,full_name_after,position_after,pin_changed,created_at)
          SELECT id,full_name,coalesce(position,''),0,CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
          FROM user_rh WHERE id={target}"#).statement().await?;
        db::query!(tx, r#"INSERT INTO user_inbox (user_id, title, message, type, is_read, created_at)
          VALUES ({target}, 'Perubahan Status Cuti', LEFT({reason},255), 'leave_request', 0,
          CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')"#).statement().await?;
        Ok(2)
    }).await?;
    Ok(match result {
        0 => Correction::Missing,
        1 => Correction::Overlap,
        _ => Correction::Updated,
    })
}

pub async fn update_resign_status(
    Authenticated(manager): Authenticated<UserRh>,
    laravel::prelude::Params(id): laravel::prelude::Params<i32>,
    laravel::prelude::Valid(form): laravel::prelude::Valid<HistoryStatusInput>,
) -> laravel::Result<laravel::prelude::Redirect> {
    correct_resign(&manager, id, form).await
}

pub(super) async fn correct_resign(
    manager: &UserRh,
    id: i32,
    form: HistoryStatusInput,
) -> laravel::Result<laravel::prelude::Redirect> {
    match apply_resign_correction(manager, id, form).await? {
        Correction::Missing => laravel::abort!(404),
        Correction::Overlap => unreachable!(),
        Correction::Updated => Ok(laravel::prelude::Redirect::to("/dashboard/leave-monitoring")
            .with("status", "Status resign berhasil diperbarui.")),
    }
}

pub(super) async fn apply_resign_correction(
    manager: &UserRh,
    id: i32,
    form: HistoryStatusInput,
) -> laravel::Result<Correction> {
    if !can_review(manager) {
        laravel::abort!(403);
    }
    let reason = form.reason.trim();
    if reason.is_empty() {
        laravel::validation::invalid!(reason => "Alasan perubahan wajib diisi.");
    }
    let actor = manager.id as i32;
    let status = &form.status;
    let changed = db::transaction(async |tx| {
        let row = db::query!(tx, r#"SELECT r.user_id,r.status FROM resign_requests r
          JOIN user_rh u ON u.id=r.user_id WHERE r.id={id} FOR UPDATE OF r,u"#)
          .select_one().await?;
        let Some(row) = row else { return Ok(false); };
        let target: i32 = row.try_get("user_id")?;
        let old: String = row.try_get("status")?;
        db::query!(tx, r#"UPDATE resign_requests SET status={status},status_change_reason={reason},
          status_changed_by={actor},status_changed_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
          approved_by=CASE WHEN {status}='approved' THEN {actor} ELSE NULL END,
          approved_at=CASE WHEN {status}='approved' THEN CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' ELSE NULL END,
          rejection_reason=CASE WHEN {status}='rejected' THEN {reason} ELSE NULL END,
          updated_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' WHERE id={id}"#).statement().await?;
        if status == "approved" {
            db::query!(tx, r#"UPDATE user_rh u SET is_active=0,resigned_by={actor},
              resigned_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
              resign_reason='IC: ' || coalesce(r.reason_ic,'') || chr(10) || 'OOC: ' || coalesce(r.reason_ooc,'')
              FROM resign_requests r WHERE r.id={id} AND u.id=r.user_id"#).statement().await?;
            super::leave_requests::revoke_resigned_sessions(tx, target).await?;
        } else if old == "approved" {
            db::query!(tx, r#"UPDATE user_rh u SET is_active=1,resign_reason=NULL,resigned_by=NULL,resigned_at=NULL
              FROM resign_requests r WHERE r.id={id} AND u.id=r.user_id AND u.is_active=0
              AND u.resign_reason='IC: ' || coalesce(r.reason_ic,'') || chr(10) || 'OOC: ' || coalesce(r.reason_ooc,'')"#)
              .statement().await?;
        }
        db::query!(tx, r#"INSERT INTO account_logs (user_id,full_name_after,position_after,pin_changed,created_at)
          SELECT id,full_name,position,0,CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' FROM user_rh WHERE id={target}"#)
          .statement().await?;
        db::query!(tx, r#"INSERT INTO user_inbox (user_id,title,message,type,is_read,created_at)
          VALUES ({target},'Perubahan Status Resign',LEFT({reason},255),'leave_request',0,
          CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')"#).statement().await?;
        Ok(true)
    }).await?;
    Ok(if changed {
        Correction::Updated
    } else {
        Correction::Missing
    })
}

async fn can_view_history(user: &UserRh) -> laravel::Result<bool> {
    if user.is_programmer_roxwood() {
        return Ok(true);
    }
    let id = user.id as i32;
    let row = db::query!("SELECT division FROM user_rh WHERE id={id}")
        .select_one()
        .await?
        .expect("authenticated user");
    let division: Option<String> = row.try_get("division")?;
    let division = division
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    let division = division
        .strip_prefix("division ")
        .or_else(|| division.strip_prefix("divisi "))
        .or_else(|| division.strip_prefix("devisi "))
        .unwrap_or(&division);
    Ok(matches!(
        division,
        "human resource" | "human capital" | "executive" | "secretary" | "sekertaris" | "sekretaris"
    ))
}

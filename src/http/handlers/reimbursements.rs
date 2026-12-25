use laravel::auth::Authenticated;
use laravel::db;
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{IntoResponse, Json, OrAbort, Params, Query, Redirect, StatusCode, Valid};
use laravel::storage::{self, FileResponse};
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::json;

use crate::models::UserRh;

#[laravel::query]
pub struct ReimbursementFilters {
    #[validate(one_of(
        "today",
        "yesterday",
        "last7",
        "week1",
        "week2",
        "week3",
        "week4",
        "month1",
        "custom"
    ))]
    range: Option<String>,
    #[validate(date)]
    from: Option<String>,
    #[validate(date)]
    to: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ReimbursementInput {
    #[validate(required, one_of("instansi", "restoran", "toko", "vendor", "lainnya"))]
    billing_source_type: String,
    #[validate(required, max_length(255))]
    billing_source_name: String,
    #[validate(required, max_length(255))]
    item_name: String,
    #[validate(required, min_value(1), max_value(100000))]
    qty: i32,
    #[validate(required, max_length(18))]
    price: String,
    #[validate(image, max_kilobytes(8192))]
    receipt_file: Option<UploadedFile>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyReimbursement {
    code: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyReimbursementInput {
    #[validate(required, max_length(50))]
    reimbursement_code: String,
    #[validate(required, one_of("instansi", "restoran", "toko", "vendor", "lainnya"))]
    billing_source_type: String,
    #[validate(required, max_length(255))]
    billing_source_name: String,
    #[validate(required, max_length(255))]
    item_name: String,
    #[validate(required, min_value(1), max_value(100000))]
    qty: i32,
    #[validate(required, max_length(18))]
    price: String,
    #[validate(image, max_kilobytes(8192))]
    receipt_file: Option<UploadedFile>,
}

pub async fn legacy_store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyReimbursementInput>,
) -> laravel::Result<Redirect> {
    let code = form.reimbursement_code;
    if !code
        .strip_prefix("REIMB-")
        .is_some_and(|date| chrono::NaiveDateTime::parse_from_str(date, "%Y%m%d-%H%M%S").is_ok() && date.len() == 15)
    {
        invalid!(reimbursement_code => "Kode reimbursement tidak valid.");
    }
    save(
        &user,
        ReimbursementInput {
            billing_source_type: form.billing_source_type,
            billing_source_name: form.billing_source_name,
            item_name: form.item_name,
            qty: form.qty,
            price: form.price,
            receipt_file: form.receipt_file,
        },
        Some(code),
    )
    .await?;
    Ok(Redirect::to("/dashboard/reimbursements?range=week4").with("status", "Reimbursement berhasil disimpan."))
}

pub async fn legacy_pay(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyReimbursement>,
) -> laravel::Result<laravel::http::Response> {
    if !can_pay(&user) {
        laravel::abort!(403);
    }
    let code = form
        .code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_abort(400)?;
    if !pay_code(code, user.id as i64).await? {
        laravel::abort!(404);
    }
    Ok("OK".into_response())
}

pub async fn legacy_delete(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyReimbursement>,
) -> laravel::Result<laravel::http::Response> {
    let error = |status: StatusCode, message: &str| {
        (status, Json(json!({"success": false, "message": message}))).into_response()
    };
    if !is_director(&user) {
        return Ok(error(
            StatusCode::FORBIDDEN,
            "Hanya Director dan Vice Director yang dapat menghapus reimbursement.",
        ));
    }
    let Some(code) = form.code.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(error(StatusCode::BAD_REQUEST, "Kode reimbursement tidak valid."));
    };
    if !delete_code(code).await? {
        return Ok(error(StatusCode::NOT_FOUND, "Data reimbursement tidak ditemukan."));
    }
    Ok(Json(json!({"success": true, "message": "Reimbursement berhasil dihapus permanen."})).into_response())
}

#[derive(Serialize)]
struct Item {
    id: i64,
    name: String,
    qty: i32,
    price: String,
    amount: String,
    has_receipt: bool,
    local_receipt: bool,
}

#[derive(Serialize)]
struct Reimbursement {
    id: i64,
    code: String,
    date: String,
    source_type: String,
    source_name: String,
    creator: String,
    status: String,
    paid_by: Option<String>,
    paid_at: Option<String>,
    total: String,
    can_delete: bool,
    items: Vec<Item>,
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<ReimbursementFilters>,
) -> laravel::Result<Page> {
    let range = filters.range.as_deref().unwrap_or("week3");
    if range == "custom" && (filters.from.is_none() || filters.to.is_none() || filters.from > filters.to) {
        invalid!(from => "Pilih rentang tanggal yang valid.");
    }
    let from = if range == "custom" { filters.from.clone() } else { None };
    let to = if range == "custom" { filters.to.clone() } else { None };
    let (start, finish) = super::date_ranges::calendar_period(range, from.as_deref(), to.as_deref()).await?;
    let can_pay = can_pay(&user);
    let can_delete = is_director(&user);
    let rows = db::query!(
        r#"SELECT r.id, r.reimbursement_code,
             MAX(r.billing_source_type) OVER (PARTITION BY r.reimbursement_code) AS billing_source_type,
             MAX(r.billing_source_name) OVER (PARTITION BY r.reimbursement_code) AS billing_source_name,
             r.item_name, COALESCE(r.qty, 1) AS qty, COALESCE(r.price, 0)::text AS price,
             r.amount::text AS amount, MAX(r.status) OVER (PARTITION BY r.reimbursement_code) AS status,
             r.created_by, r.receipt_file,
             TO_CHAR((MIN(r.created_at) OVER (PARTITION BY r.reimbursement_code)) AT TIME ZONE 'Asia/Jakarta',
               'YYYY-MM-DD HH24:MI') AS created_at,
             COALESCE(MAX(creator.full_name) OVER (PARTITION BY r.reimbursement_code), '—') AS creator,
             MAX(payer.full_name) OVER (PARTITION BY r.reimbursement_code) AS payer,
             TO_CHAR(MAX(r.paid_at) OVER (PARTITION BY r.reimbursement_code), 'YYYY-MM-DD HH24:MI') AS paid_at,
             SUM(r.amount) OVER (PARTITION BY r.reimbursement_code)::text AS total
           FROM reimbursements r
           LEFT JOIN user_rh creator ON creator.id = r.created_by
           LEFT JOIN user_rh payer ON payer.id = r.paid_by
           WHERE (r.created_at AT TIME ZONE 'Asia/Jakarta')::date BETWEEN {start}::date AND {finish}::date
           ORDER BY MIN(r.created_at) OVER (PARTITION BY r.reimbursement_code) DESC, r.reimbursement_code, r.id"#
    )
    .select()
    .await?;
    let mut groups: Vec<Reimbursement> = Vec::new();
    for row in rows {
        let code: String = row.try_get("reimbursement_code")?;
        let id: i64 = row.try_get("id")?;
        let receipt: Option<String> = row.try_get("receipt_file")?;
        let local_receipt = match receipt.as_deref().filter(|path| is_legacy_receipt(path)) {
            Some(path) => storage::exists(path).await?,
            None => receipt
                .as_deref()
                .is_some_and(|path| path.starts_with("reimbursement-receipts/") && !path.contains("..")),
        };
        let item = Item {
            id,
            name: row.try_get("item_name")?,
            qty: row.try_get("qty")?,
            price: row.try_get("price")?,
            amount: row.try_get("amount")?,
            has_receipt: receipt.as_ref().is_some_and(|p| !p.is_empty()),
            local_receipt,
        };
        if let Some(group) = groups.iter_mut().find(|g| g.code == code) {
            group.items.push(item);
            continue;
        }
        let status: String = row.try_get("status")?;
        groups.push(Reimbursement {
            id,
            code,
            date: row.try_get("created_at")?,
            source_type: row.try_get("billing_source_type")?,
            source_name: row.try_get("billing_source_name")?,
            creator: row.try_get("creator")?,
            paid_by: row.try_get("payer")?,
            paid_at: row.try_get("paid_at")?,
            total: row.try_get("total")?,
            can_delete,
            status,
            items: vec![item],
        });
    }
    Ok(inertia::render(
        "Reimbursements",
        props! { reimbursements => groups, range, from, to, can_pay, can_delete },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<ReimbursementInput>,
) -> laravel::Result<Redirect> {
    save(&user, form, None).await?;
    Ok(Redirect::to("/dashboard/reimbursements").with("status", "Reimbursement berhasil diajukan."))
}

async fn save(user: &UserRh, form: ReimbursementInput, code: Option<String>) -> laravel::Result<()> {
    let Some(price) = cents(&form.price) else {
        invalid!(price => "Harga harus berupa angka nonnegatif dengan maksimal dua desimal.");
    };
    if price
        .checked_mul(i64::from(form.qty))
        .is_none_or(|total| total > 999_999_999_999_999)
    {
        invalid!(price => "Total melebihi batas nominal.");
    }
    let receipt = match form.receipt_file {
        Some(file) => Some(file.store("reimbursement-receipts").disk("local").await?),
        None => None,
    };
    let user_id = user.id as i64;
    let result = db::transaction(async |tx| {
        let effective_code = if let Some(ref code) = code {
            code.clone()
        } else {
            let mut available = None;
            for offset in 0..60_i32 {
                let candidate: String = db::query!(
                    tx,
                    "SELECT 'REIMB-' || TO_CHAR((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') + {offset} * INTERVAL '1 second', 'YYYYMMDD-HH24MISS') AS code"
                ).select_one().await?.or_abort(500)?.try_get("code")?;
                db::query!(tx, "SELECT pg_advisory_xact_lock(hashtextextended({candidate}, 0))").statement().await?;
                let exists = db::query!(tx, "SELECT id FROM reimbursements WHERE reimbursement_code={candidate} LIMIT 1")
                    .select_one().await?;
                if exists.is_none() {
                    available = Some(candidate);
                    break;
                }
            }
            available.ok_or_else(|| laravel::Error::msg("Kode reimbursement belum tersedia. Coba lagi sebentar."))?
        };
        if let Some(ref code) = code {
            db::query!(tx, "SELECT pg_advisory_xact_lock(hashtextextended({code}, 0))").statement().await?;
            let conflict = db::query!(tx, r#"SELECT id FROM reimbursements WHERE reimbursement_code = {code}
                AND (created_by <> {user_id} OR status <> 'submitted' OR billing_source_type <> {form.billing_source_type}
                    OR billing_source_name <> {form.billing_source_name}) LIMIT 1"#)
                .select_one().await?;
            if conflict.is_some() {
                return Ok(false);
            }
        }
        db::query!(tx,
        r#"INSERT INTO reimbursements (reimbursement_code, billing_source_type, billing_source_name,
             item_name, qty, price, amount, receipt_file, status, created_by, submitted_at)
           VALUES ({effective_code},
             {form.billing_source_type}, {form.billing_source_name}, {form.item_name}, {form.qty},
             {price}::numeric / 100, {price}::numeric * {form.qty} / 100, {receipt},
             'submitted', {user_id}, CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')"#
    )
        .statement().await?;
        Ok(true)
    }).await;
    match result {
        Ok(true) => Ok(()),
        other => {
            if let Some(path) = receipt.as_deref() {
                let _ = storage::disk("local")?.delete(path).await;
            }
            match other {
                Err(error) => Err(error),
                _ => invalid!(reimbursement_code => "Kode reimbursement sudah digunakan untuk pengajuan lain."),
            }
        }
    }
}

pub async fn pay(Authenticated(user): Authenticated<UserRh>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    if !can_pay(&user) {
        laravel::abort!(403);
    }
    let code = reimbursement_code(id).await?;
    if !pay_code(&code, user.id as i64).await? {
        laravel::abort!(409);
    }
    Ok(Redirect::to("/dashboard/reimbursements").with("status", "Reimbursement ditandai sudah dibayar."))
}

async fn pay_code(code: &str, actor: i64) -> laravel::Result<bool> {
    db::transaction(async |tx| {
        db::query!(tx, "SELECT pg_advisory_xact_lock(hashtextextended({code}, 0))")
            .statement()
            .await?;
        let updated = db::query!(
            tx,
            r#"UPDATE reimbursements SET status = 'paid', paid_by = {actor},
           paid_at = CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
           WHERE reimbursement_code = {code} AND status = 'submitted' RETURNING id"#
        )
        .select()
        .await?;
        Ok(!updated.is_empty())
    })
    .await
}

pub async fn destroy(Authenticated(user): Authenticated<UserRh>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    if !is_director(&user) {
        laravel::abort!(403);
    }
    let code = reimbursement_code(id).await?;
    delete_code(&code).await?;
    Ok(Redirect::to("/dashboard/reimbursements").with("status", "Reimbursement berhasil dihapus."))
}

async fn delete_code(code: &str) -> laravel::Result<bool> {
    let deleted = db::transaction(async |tx| {
        db::query!(tx, "SELECT pg_advisory_xact_lock(hashtextextended({code}, 0))")
            .statement()
            .await?;
        db::query!(
            tx,
            r#"DELETE FROM reimbursements WHERE reimbursement_code = {code} RETURNING receipt_file"#
        )
        .select()
        .await
    })
    .await?;
    let found = !deleted.is_empty();
    for row in deleted {
        let path: Option<String> = row.try_get("receipt_file")?;
        if let Some(path) = path
            .as_deref()
            .filter(|p| p.starts_with("reimbursement-receipts/") && !p.contains(".."))
        {
            let referenced: bool =
                db::query!("SELECT EXISTS(SELECT 1 FROM reimbursements WHERE receipt_file={path}) AS referenced")
                    .select_one()
                    .await?
                    .expect("receipt reference")
                    .try_get("referenced")?;
            if !referenced {
                storage::disk("local")?.delete(path).await?;
            }
        }
    }
    Ok(found)
}

pub async fn receipt(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i64>,
) -> laravel::Result<FileResponse> {
    let _ = user;
    let row = db::query!("SELECT receipt_file FROM reimbursements WHERE id={id}")
        .select_one()
        .await?
        .or_abort(404)?;
    let path: Option<String> = row.try_get("receipt_file")?;
    let path = path
        .filter(|p| {
            (p.starts_with("reimbursement-receipts/") && !p.contains("..") && !p.contains('\\')) || is_legacy_receipt(p)
        })
        .or_abort(404)?;
    storage::response(&path)
}

fn is_legacy_receipt(path: &str) -> bool {
    let Some(relative) = path.strip_prefix("storage/reimbursements/") else {
        return false;
    };
    let Some((code, filename)) = relative.split_once('/') else {
        return false;
    };
    !code.is_empty()
        && code
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        && matches!(
            filename.to_ascii_lowercase().as_str(),
            "receipt.jpg" | "receipt.jpeg" | "receipt.png"
        )
}

async fn reimbursement_code(id: i64) -> laravel::Result<String> {
    let row = db::query!("SELECT reimbursement_code FROM reimbursements WHERE id = {id}")
        .select_one()
        .await?
        .or_abort(404)?;
    Ok(row.try_get("reimbursement_code")?)
}

fn cents(value: &str) -> Option<i64> {
    let (whole, fraction) = value.trim().split_once('.').unwrap_or((value.trim(), ""));
    if whole.is_empty()
        || !whole.bytes().all(|c| c.is_ascii_digit())
        || fraction.len() > 2
        || !fraction.bytes().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let whole: i64 = whole.parse().ok()?;
    let fraction: i64 = format!("{fraction:0<2}").parse().ok()?;
    let result = whole.checked_mul(100)?.checked_add(fraction)?;
    (result <= 999_999_999_999_999).then_some(result)
}

fn can_pay(user: &UserRh) -> bool {
    matches!(
        user.role.trim().to_ascii_lowercase().as_str(),
        "manager" | "director" | "vice director"
    )
}

fn is_director(user: &UserRh) -> bool {
    matches!(
        user.role.trim().to_ascii_lowercase().as_str(),
        "director" | "vice director"
    )
}

use laravel::db;
use laravel::prelude::*;
use serde::Serialize;

use crate::models::User;

#[laravel::query]
pub struct SalaryQuery {
    range: Option<String>,
    from: Option<String>,
    to: Option<String>,
    unit: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SalaryResponse {
    unit: String,
    range: String,
    from: String,
    to: String,
    is_staff: bool,
    can_view_all_units: bool,
    summary: Option<SalarySummary>,
    rows: Vec<SalaryRow>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SalarySummary {
    total_medics: i64,
    total_transactions: i64,
    total_items: i64,
    total_revenue: i64,
    total_bonus: i64,
    total_paid_bonus: i64,
    remaining_bonus: i64,
    paid_percent: i64,
}

#[derive(Serialize, laravel::db::FromRow)]
#[serde(rename_all = "camelCase")]
struct SalaryRow {
    id: i64,
    medic_user_id: Option<i64>,
    medic_name: String,
    medic_position: Option<String>,
    period_start: String,
    period_end: String,
    total_transactions: i64,
    total_items: i64,
    total_revenue: i64,
    bonus: i64,
    status: String,
    paid_by: Option<String>,
    paid_at: Option<String>,
}

#[derive(laravel::db::FromRow)]
struct SummaryRow {
    total_medics: Option<i64>,
    total_transactions: Option<i64>,
    total_items: Option<i64>,
    total_revenue: Option<i64>,
    total_bonus: Option<i64>,
    total_paid_bonus: Option<i64>,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    session: Session,
    Query(query): Query<SalaryQuery>,
) -> laravel::Result<Response> {
    let position = crate::http::handlers::auth::normalize_position(user.position.as_deref());
    if position == "trainee" {
        return Ok(error_response(403, "Akun trainee tidak dapat mengakses data gaji."));
    }

    let is_staff = user.role.trim().eq_ignore_ascii_case("staff");
    let unit = effective_unit(&user, &session, query.unit.as_deref());
    if !user.can_view_all_units.unwrap_or(false) && !page_access_allowed(&user, unit) {
        return Ok(Redirect::to("/dashboard").into_response());
    }

    let requested_range = query.range.as_deref();
    let range = requested_range.unwrap_or("week3");
    let range = if matches!(range, "week1" | "week2" | "week3" | "week4" | "custom") {
        range
    } else if requested_range.is_some() {
        "week4"
    } else {
        "week3"
    };
    let date_range = match crate::pharmacy::export::date_range(
        Some(range),
        query.from.as_deref(),
        query.to.as_deref(),
        time::OffsetDateTime::now_utc(),
    ) {
        Ok(range) => range,
        Err(_) => return Ok(error_response(422, "Rentang tanggal gaji tidak valid.")),
    };

    let salary_has_unit_code = column_exists("salary", "unit_code").await?;
    let summary = if is_staff {
        None
    } else {
        Some(load_summary(&date_range.start, &date_range.end, unit, salary_has_unit_code).await?)
    };
    let rows = load_rows(
        &date_range.start,
        &date_range.end,
        unit,
        user.id,
        is_staff,
        salary_has_unit_code,
    )
    .await?;

    Ok(Json(SalaryResponse {
        unit: unit.to_owned(),
        range: range.to_owned(),
        from: date_range.start[..10].to_owned(),
        to: date_range.end[..10].to_owned(),
        is_staff,
        can_view_all_units: user.can_view_all_units.unwrap_or(false),
        summary,
        rows,
    })
    .into_response()
    .with_header("cache-control", "private, no-store, max-age=0, must-revalidate"))
}

pub(crate) fn page_access_allowed(user: &User, unit: &str) -> bool {
    let position = crate::http::handlers::auth::normalize_position(user.position.as_deref());
    if position == "trainee" {
        return false;
    }
    let division = crate::http::handlers::auth::resolve_division(user.division.as_deref(), &position);
    let medical_position = matches!(
        position.as_str(),
        "trainee" | "paramedic" | "co_asst" | "general_practitioner" | "specialist"
    );
    !(unit == "alta" && division == "Medis" && medical_position)
}

async fn load_summary(from: &str, to: &str, unit: &str, has_unit: bool) -> laravel::Result<SalarySummary> {
    let row = if has_unit {
        db::query!(
            "SELECT COUNT(DISTINCT medic_user_id) AS total_medics, COALESCE(SUM(total_transaksi), 0) AS total_transactions, COALESCE(SUM(total_item), 0) AS total_items, COALESCE(SUM(total_rupiah), 0) AS total_revenue, COALESCE(SUM(bonus_40), 0) AS total_bonus, COALESCE(SUM(CASE WHEN status = 'paid' THEN bonus_40 ELSE 0 END), 0) AS total_paid_bonus FROM salary WHERE period_end BETWEEN {from} AND {to} AND unit_code = {unit}"
        )
        .select_one_as::<SummaryRow>()
        .await?
    } else {
        db::query!(
            "SELECT COUNT(DISTINCT medic_user_id) AS total_medics, COALESCE(SUM(total_transaksi), 0) AS total_transactions, COALESCE(SUM(total_item), 0) AS total_items, COALESCE(SUM(total_rupiah), 0) AS total_revenue, COALESCE(SUM(bonus_40), 0) AS total_bonus, COALESCE(SUM(CASE WHEN status = 'paid' THEN bonus_40 ELSE 0 END), 0) AS total_paid_bonus FROM salary WHERE period_end BETWEEN {from} AND {to}"
        )
        .select_one_as::<SummaryRow>()
        .await?
    }
    .unwrap_or(SummaryRow {
        total_medics: Some(0),
        total_transactions: Some(0),
        total_items: Some(0),
        total_revenue: Some(0),
        total_bonus: Some(0),
        total_paid_bonus: Some(0),
    });
    let total_bonus = row.total_bonus.unwrap_or_default();
    let total_paid_bonus = row.total_paid_bonus.unwrap_or_default();
    let paid_percent = if total_bonus > 0 {
        (((total_paid_bonus as f64 / total_bonus as f64) * 100.0).round() as i64).min(100)
    } else {
        0
    };
    Ok(SalarySummary {
        total_medics: row.total_medics.unwrap_or_default(),
        total_transactions: row.total_transactions.unwrap_or_default(),
        total_items: row.total_items.unwrap_or_default(),
        total_revenue: row.total_revenue.unwrap_or_default(),
        total_bonus,
        total_paid_bonus,
        remaining_bonus: total_bonus - total_paid_bonus,
        paid_percent,
    })
}

async fn load_rows(
    from: &str,
    to: &str,
    unit: &str,
    user_id: i64,
    is_staff: bool,
    has_unit: bool,
) -> laravel::Result<Vec<SalaryRow>> {
    let rows = match (is_staff, has_unit) {
        (true, true) => db::query!(
            "SELECT id, medic_user_id, medic_name, medic_jabatan AS medic_position, DATE_FORMAT(period_start, '%Y-%m-%d') AS period_start, DATE_FORMAT(period_end, '%Y-%m-%d') AS period_end, total_transaksi AS total_transactions, total_item AS total_items, total_rupiah AS total_revenue, bonus_40 AS bonus, status, paid_by, DATE_FORMAT(paid_at, '%Y-%m-%d %H:%i:%s') AS paid_at FROM salary WHERE medic_user_id = {user_id} AND unit_code = {unit} ORDER BY period_end DESC"
        )
        .select_as::<SalaryRow>()
        .await?,
        (true, false) => db::query!(
            "SELECT id, medic_user_id, medic_name, medic_jabatan AS medic_position, DATE_FORMAT(period_start, '%Y-%m-%d') AS period_start, DATE_FORMAT(period_end, '%Y-%m-%d') AS period_end, total_transaksi AS total_transactions, total_item AS total_items, total_rupiah AS total_revenue, bonus_40 AS bonus, status, paid_by, DATE_FORMAT(paid_at, '%Y-%m-%d %H:%i:%s') AS paid_at FROM salary WHERE medic_user_id = {user_id} ORDER BY period_end DESC"
        )
        .select_as::<SalaryRow>()
        .await?,
        (false, true) => db::query!(
            "SELECT id, medic_user_id, medic_name, medic_jabatan AS medic_position, DATE_FORMAT(period_start, '%Y-%m-%d') AS period_start, DATE_FORMAT(period_end, '%Y-%m-%d') AS period_end, total_transaksi AS total_transactions, total_item AS total_items, total_rupiah AS total_revenue, bonus_40 AS bonus, status, paid_by, DATE_FORMAT(paid_at, '%Y-%m-%d %H:%i:%s') AS paid_at FROM salary WHERE period_end BETWEEN {from} AND {to} AND unit_code = {unit} ORDER BY period_end DESC"
        )
        .select_as::<SalaryRow>()
        .await?,
        (false, false) => db::query!(
            "SELECT id, medic_user_id, medic_name, medic_jabatan AS medic_position, DATE_FORMAT(period_start, '%Y-%m-%d') AS period_start, DATE_FORMAT(period_end, '%Y-%m-%d') AS period_end, total_transaksi AS total_transactions, total_item AS total_items, total_rupiah AS total_revenue, bonus_40 AS bonus, status, paid_by, DATE_FORMAT(paid_at, '%Y-%m-%d %H:%i:%s') AS paid_at FROM salary WHERE period_end BETWEEN {from} AND {to} ORDER BY period_end DESC"
        )
        .select_as::<SalaryRow>()
        .await?,
    };
    Ok(rows)
}

async fn column_exists(table: &str, column: &str) -> laravel::Result<bool> {
    let count: i64 = db::query!(
        "SELECT COUNT(*) FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = {table} AND COLUMN_NAME = {column}"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    Ok(count > 0)
}

fn effective_unit(user: &User, session: &Session, requested: Option<&str>) -> &'static str {
    let user_unit = crate::http::handlers::auth::normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood"));
    if !user.can_view_all_units.unwrap_or(false) {
        return user_unit;
    }
    if let Some(unit) = requested.filter(|unit| matches!(unit.trim().to_ascii_lowercase().as_str(), "alta" | "roxwood"))
    {
        return crate::http::handlers::auth::normalize_unit(unit);
    }
    session
        .get::<String>("ems_active_unit")
        .map(|unit| crate::http::handlers::auth::normalize_unit(&unit))
        .unwrap_or(user_unit)
}

fn error_response(status: u16, message: &str) -> Response {
    Json(serde_json::json!({"success": false, "message": message}))
        .into_response()
        .with_status(status)
        .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
}

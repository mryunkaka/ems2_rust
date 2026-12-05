use laravel::prelude::*;
use serde::Serialize;

use crate::authorization::can_access_pharmacy_recap;
use crate::http::handlers::auth as auth_handlers;
use crate::models::User;

#[laravel::query]
pub struct ConsumerSalesQuery {
    q: Option<String>,
    start_date: Option<String>,
    end_date: Option<String>,
}

#[laravel::query]
pub struct ConsumerIdentityQuery {
    id: Option<i64>,
}

#[derive(laravel::db::FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
struct ConsumerSale {
    created_at: String,
    consumer_name: Option<String>,
    medic_name: Option<String>,
    medic_jabatan: Option<String>,
    qty_bandage: i64,
    qty_ifaks: i64,
    qty_painkiller: i64,
    total_item: i64,
    price: i64,
    identity_id: Option<i64>,
    citizen_id: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ConsumerSalesResponse {
    sales: Vec<ConsumerSale>,
    query: String,
    start_date: Option<String>,
    end_date: Option<String>,
    searched: bool,
    import_allowed: bool,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<ConsumerSalesQuery>,
    session: Session,
) -> Response {
    if !can_access_pharmacy_recap(user.position.as_deref())
        || auth_handlers::user_is_on_cuti(user.id).await.unwrap_or(true)
    {
        return Json(serde_json::json!({"message": "Akses data konsumen ditolak."}))
            .into_response()
            .with_status(403);
    }

    let q = query.q.unwrap_or_default().trim().chars().take(100).collect::<String>();
    let start_date = query.start_date.filter(|value| !value.trim().is_empty());
    let end_date = query.end_date.filter(|value| !value.trim().is_empty());
    if start_date.as_deref().is_some_and(|date| !valid_date(date))
        || end_date.as_deref().is_some_and(|date| !valid_date(date))
        || start_date.is_some() != end_date.is_some()
    {
        return Json(serde_json::json!({"message": "Rentang tanggal tidak valid."}))
            .into_response()
            .with_status(400);
    }
    if let (Some(start), Some(end)) = (start_date.as_deref(), end_date.as_deref())
        && start > end
    {
        return Json(serde_json::json!({"message": "Tanggal awal harus sebelum tanggal akhir."}))
            .into_response()
            .with_status(400);
    }

    let searched = !q.is_empty() || start_date.is_some();
    if !searched {
        return Json(ConsumerSalesResponse {
            sales: Vec::new(),
            query: q,
            start_date,
            end_date,
            searched,
            import_allowed: !user.role.trim().eq_ignore_ascii_case("staff"),
        })
        .into_response();
    }

    let unit = effective_unit(&user, &session);
    let pattern = format!("%{q}%");
    let rows = match fetch_sales(&q, &pattern, start_date.as_deref(), end_date.as_deref(), unit).await {
        Ok(rows) => rows,
        Err(_) => {
            tracing::error!("Consumer sales search failed");
            return Json(serde_json::json!({"message": "Data transaksi konsumen belum dapat dimuat."}))
                .into_response()
                .with_status(503);
        }
    };

    Json(ConsumerSalesResponse {
        sales: rows,
        query: q,
        start_date,
        end_date,
        searched,
        import_allowed: !user.role.trim().eq_ignore_ascii_case("staff"),
    })
    .into_response()
}

#[derive(laravel::db::FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
struct IdentityRecord {
    first_name: String,
    last_name: String,
    citizen_id: String,
    dob: Option<String>,
    sex: Option<String>,
    nationality: Option<String>,
    image_path: Option<String>,
}

#[derive(laravel::db::FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
struct IdentityVersion {
    first_name: String,
    last_name: String,
    citizen_id: String,
    change_reason: Option<String>,
    created_at: String,
    image_path: Option<String>,
}

pub async fn identity_detail(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<ConsumerIdentityQuery>,
    session: Session,
) -> Response {
    let Some(identity_id) = query.id.filter(|id| *id > 0) else {
        return Json(serde_json::json!({"message": "Identity ID tidak valid."}))
            .into_response()
            .with_status(400);
    };
    if !can_access_pharmacy_recap(user.position.as_deref())
        || auth_handlers::user_is_on_cuti(user.id).await.unwrap_or(true)
    {
        return Json(serde_json::json!({"message": "Akses data identitas ditolak."}))
            .into_response()
            .with_status(403);
    }
    let unit = effective_unit(&user, &session);
    let visible = match has_column("sales", "unit_code").await {
        Ok(true) => laravel::db::query!("SELECT COUNT(*) AS total FROM sales WHERE identity_id = {identity_id} AND COALESCE(unit_code, 'roxwood') = {unit}")
            .scalar::<i64>().await.unwrap_or_default().unwrap_or_default() > 0,
        Ok(false) => false,
        Err(_) => {
            tracing::error!("Consumer identity scope lookup failed");
            false
        }
    };
    if !visible {
        return Json(serde_json::json!({"message": "Data konsumen tidak ditemukan."}))
            .into_response()
            .with_status(404);
    }
    let master = match laravel::db::query!("SELECT first_name, last_name, citizen_id, DATE_FORMAT(dob, '%Y-%m-%d') AS dob, sex, nationality, image_path FROM identity_master WHERE id = {identity_id} LIMIT 1")
        .select_one_as::<IdentityRecord>().await
    {
        Ok(Some(master)) => master,
        Ok(None) => return Json(serde_json::json!({"message": "Data konsumen tidak ditemukan."})).into_response().with_status(404),
        Err(_) => {
            tracing::error!("Consumer identity detail failed");
            return Json(serde_json::json!({"message": "Data identitas belum dapat dimuat."})).into_response().with_status(503);
        }
    };
    let versions = match laravel::db::query!("SELECT first_name, last_name, citizen_id, change_reason, DATE_FORMAT(created_at, '%Y-%m-%d %H:%i:%s') AS created_at, image_path FROM identity_versions WHERE identity_id = {identity_id} ORDER BY created_at DESC, id DESC")
        .select_as::<IdentityVersion>().await
    {
        Ok(versions) => versions,
        Err(_) => {
            tracing::error!("Consumer identity history failed");
            return Json(serde_json::json!({"message": "Riwayat identitas belum dapat dimuat."})).into_response().with_status(503);
        }
    };
    let master = identity_with_image_url(master);
    let versions = versions
        .into_iter()
        .map(identity_version_with_image_url)
        .collect::<Vec<_>>();
    Json(serde_json::json!({"master": master, "versions": versions})).into_response()
}

fn identity_image_url(path: Option<&str>) -> Option<String> {
    let path = path?.trim().trim_start_matches('/');
    let path = if path.starts_with("storage/identity/") {
        path.to_owned()
    } else {
        format!("storage/identity/{path}")
    };
    let relative = path.strip_prefix("storage/identity/")?;
    if relative.is_empty()
        || relative
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
        || !relative
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.' | '/'))
    {
        return None;
    }
    Some(format!(
        "/ajax/secure_file.php?path=storage%2Fidentity%2F{}",
        relative.replace('/', "%2F")
    ))
}

fn identity_with_image_url(mut record: IdentityRecord) -> IdentityRecord {
    record.image_path = identity_image_url(record.image_path.as_deref());
    record
}

fn identity_version_with_image_url(mut record: IdentityVersion) -> IdentityVersion {
    record.image_path = identity_image_url(record.image_path.as_deref());
    record
}

async fn fetch_sales(
    q: &str,
    pattern: &str,
    start_date: Option<&str>,
    end_date: Option<&str>,
    unit: &str,
) -> laravel::Result<Vec<ConsumerSale>> {
    let has_sales_unit = has_column("sales", "unit_code").await?;
    let has_identity = has_table("identity_master").await?
        && has_column("sales", "identity_id").await?
        && has_column("identity_master", "citizen_id").await?;
    let date_filter = start_date.is_some() && end_date.is_some();
    let from = start_date.unwrap_or_default().to_owned();
    let until = end_date.unwrap_or_default().to_owned();

    match (has_sales_unit, has_identity, date_filter, q.is_empty()) {
        (true, true, true, false) => laravel::db::query!("SELECT DATE_FORMAT(s.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, s.consumer_name, s.medic_name, s.medic_jabatan, COALESCE(s.qty_bandage, 0) AS qty_bandage, COALESCE(s.qty_ifaks, 0) AS qty_ifaks, COALESCE(s.qty_painkiller, 0) AS qty_painkiller, (COALESCE(s.qty_bandage, 0) + COALESCE(s.qty_ifaks, 0) + COALESCE(s.qty_painkiller, 0)) AS total_item, s.price, s.identity_id, im.citizen_id FROM sales s LEFT JOIN identity_master im ON im.id = s.identity_id WHERE COALESCE(s.unit_code, 'roxwood') = {unit} AND (s.consumer_name LIKE {pattern} OR im.citizen_id LIKE {pattern} OR s.medic_name LIKE {pattern}) AND DATE(s.created_at) BETWEEN {from} AND {until} ORDER BY s.created_at DESC LIMIT 200").select_as::<ConsumerSale>().await,
        (true, true, true, true) => laravel::db::query!("SELECT DATE_FORMAT(s.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, s.consumer_name, s.medic_name, s.medic_jabatan, COALESCE(s.qty_bandage, 0) AS qty_bandage, COALESCE(s.qty_ifaks, 0) AS qty_ifaks, COALESCE(s.qty_painkiller, 0) AS qty_painkiller, (COALESCE(s.qty_bandage, 0) + COALESCE(s.qty_ifaks, 0) + COALESCE(s.qty_painkiller, 0)) AS total_item, s.price, s.identity_id, im.citizen_id FROM sales s LEFT JOIN identity_master im ON im.id = s.identity_id WHERE COALESCE(s.unit_code, 'roxwood') = {unit} AND DATE(s.created_at) BETWEEN {from} AND {until} ORDER BY s.created_at DESC LIMIT 200").select_as::<ConsumerSale>().await,
        (true, true, false, false) => laravel::db::query!("SELECT DATE_FORMAT(s.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, s.consumer_name, s.medic_name, s.medic_jabatan, COALESCE(s.qty_bandage, 0) AS qty_bandage, COALESCE(s.qty_ifaks, 0) AS qty_ifaks, COALESCE(s.qty_painkiller, 0) AS qty_painkiller, (COALESCE(s.qty_bandage, 0) + COALESCE(s.qty_ifaks, 0) + COALESCE(s.qty_painkiller, 0)) AS total_item, s.price, s.identity_id, im.citizen_id FROM sales s LEFT JOIN identity_master im ON im.id = s.identity_id WHERE COALESCE(s.unit_code, 'roxwood') = {unit} AND (s.consumer_name LIKE {pattern} OR im.citizen_id LIKE {pattern} OR s.medic_name LIKE {pattern}) ORDER BY s.created_at DESC LIMIT 200").select_as::<ConsumerSale>().await,
        (true, true, false, true) => Ok(Vec::new()),
        (true, false, true, false) => laravel::db::query!("SELECT DATE_FORMAT(s.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, s.consumer_name, s.medic_name, s.medic_jabatan, COALESCE(s.qty_bandage, 0) AS qty_bandage, COALESCE(s.qty_ifaks, 0) AS qty_ifaks, COALESCE(s.qty_painkiller, 0) AS qty_painkiller, (COALESCE(s.qty_bandage, 0) + COALESCE(s.qty_ifaks, 0) + COALESCE(s.qty_painkiller, 0)) AS total_item, s.price, NULL AS identity_id, NULL AS citizen_id FROM sales s WHERE COALESCE(s.unit_code, 'roxwood') = {unit} AND (s.consumer_name LIKE {pattern} OR s.medic_name LIKE {pattern}) AND DATE(s.created_at) BETWEEN {from} AND {until} ORDER BY s.created_at DESC LIMIT 200").select_as::<ConsumerSale>().await,
        (true, false, true, true) => laravel::db::query!("SELECT DATE_FORMAT(s.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, s.consumer_name, s.medic_name, s.medic_jabatan, COALESCE(s.qty_bandage, 0) AS qty_bandage, COALESCE(s.qty_ifaks, 0) AS qty_ifaks, COALESCE(s.qty_painkiller, 0) AS qty_painkiller, (COALESCE(s.qty_bandage, 0) + COALESCE(s.qty_ifaks, 0) + COALESCE(s.qty_painkiller, 0)) AS total_item, s.price, NULL AS identity_id, NULL AS citizen_id FROM sales s WHERE COALESCE(s.unit_code, 'roxwood') = {unit} AND DATE(s.created_at) BETWEEN {from} AND {until} ORDER BY s.created_at DESC LIMIT 200").select_as::<ConsumerSale>().await,
        (true, false, false, false) => laravel::db::query!("SELECT DATE_FORMAT(s.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, s.consumer_name, s.medic_name, s.medic_jabatan, COALESCE(s.qty_bandage, 0) AS qty_bandage, COALESCE(s.qty_ifaks, 0) AS qty_ifaks, COALESCE(s.qty_painkiller, 0) AS qty_painkiller, (COALESCE(s.qty_bandage, 0) + COALESCE(s.qty_ifaks, 0) + COALESCE(s.qty_painkiller, 0)) AS total_item, s.price, NULL AS identity_id, NULL AS citizen_id FROM sales s WHERE COALESCE(s.unit_code, 'roxwood') = {unit} AND (s.consumer_name LIKE {pattern} OR s.medic_name LIKE {pattern}) ORDER BY s.created_at DESC LIMIT 200").select_as::<ConsumerSale>().await,
        (true, false, false, true) => Ok(Vec::new()),
        (false, true, true, false) => laravel::db::query!("SELECT DATE_FORMAT(s.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, s.consumer_name, s.medic_name, s.medic_jabatan, COALESCE(s.qty_bandage, 0) AS qty_bandage, COALESCE(s.qty_ifaks, 0) AS qty_ifaks, COALESCE(s.qty_painkiller, 0) AS qty_painkiller, (COALESCE(s.qty_bandage, 0) + COALESCE(s.qty_ifaks, 0) + COALESCE(s.qty_painkiller, 0)) AS total_item, s.price, s.identity_id, im.citizen_id FROM sales s LEFT JOIN identity_master im ON im.id = s.identity_id WHERE (s.consumer_name LIKE {pattern} OR im.citizen_id LIKE {pattern} OR s.medic_name LIKE {pattern}) AND DATE(s.created_at) BETWEEN {from} AND {until} ORDER BY s.created_at DESC LIMIT 200").select_as::<ConsumerSale>().await,
        (false, true, true, true) => laravel::db::query!("SELECT DATE_FORMAT(s.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, s.consumer_name, s.medic_name, s.medic_jabatan, COALESCE(s.qty_bandage, 0) AS qty_bandage, COALESCE(s.qty_ifaks, 0) AS qty_ifaks, COALESCE(s.qty_painkiller, 0) AS qty_painkiller, (COALESCE(s.qty_bandage, 0) + COALESCE(s.qty_ifaks, 0) + COALESCE(s.qty_painkiller, 0)) AS total_item, s.price, s.identity_id, im.citizen_id FROM sales s LEFT JOIN identity_master im ON im.id = s.identity_id WHERE DATE(s.created_at) BETWEEN {from} AND {until} ORDER BY s.created_at DESC LIMIT 200").select_as::<ConsumerSale>().await,
        (false, true, false, false) => laravel::db::query!("SELECT DATE_FORMAT(s.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, s.consumer_name, s.medic_name, s.medic_jabatan, COALESCE(s.qty_bandage, 0) AS qty_bandage, COALESCE(s.qty_ifaks, 0) AS qty_ifaks, COALESCE(s.qty_painkiller, 0) AS qty_painkiller, (COALESCE(s.qty_bandage, 0) + COALESCE(s.qty_ifaks, 0) + COALESCE(s.qty_painkiller, 0)) AS total_item, s.price, s.identity_id, im.citizen_id FROM sales s LEFT JOIN identity_master im ON im.id = s.identity_id WHERE (s.consumer_name LIKE {pattern} OR im.citizen_id LIKE {pattern} OR s.medic_name LIKE {pattern}) ORDER BY s.created_at DESC LIMIT 200").select_as::<ConsumerSale>().await,
        (false, true, false, true) => Ok(Vec::new()),
        (false, false, true, false) => laravel::db::query!("SELECT DATE_FORMAT(s.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, s.consumer_name, s.medic_name, s.medic_jabatan, COALESCE(s.qty_bandage, 0) AS qty_bandage, COALESCE(s.qty_ifaks, 0) AS qty_ifaks, COALESCE(s.qty_painkiller, 0) AS qty_painkiller, (COALESCE(s.qty_bandage, 0) + COALESCE(s.qty_ifaks, 0) + COALESCE(s.qty_painkiller, 0)) AS total_item, s.price, NULL AS identity_id, NULL AS citizen_id FROM sales s WHERE (s.consumer_name LIKE {pattern} OR s.medic_name LIKE {pattern}) AND DATE(s.created_at) BETWEEN {from} AND {until} ORDER BY s.created_at DESC LIMIT 200").select_as::<ConsumerSale>().await,
        (false, false, true, true) => laravel::db::query!("SELECT DATE_FORMAT(s.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, s.consumer_name, s.medic_name, s.medic_jabatan, COALESCE(s.qty_bandage, 0) AS qty_bandage, COALESCE(s.qty_ifaks, 0) AS qty_ifaks, COALESCE(s.qty_painkiller, 0) AS qty_painkiller, (COALESCE(s.qty_bandage, 0) + COALESCE(s.qty_ifaks, 0) + COALESCE(s.qty_painkiller, 0)) AS total_item, s.price, NULL AS identity_id, NULL AS citizen_id FROM sales s WHERE DATE(s.created_at) BETWEEN {from} AND {until} ORDER BY s.created_at DESC LIMIT 200").select_as::<ConsumerSale>().await,
        (false, false, false, false) => laravel::db::query!("SELECT DATE_FORMAT(s.created_at, '%Y-%m-%d %H:%i:%s') AS created_at, s.consumer_name, s.medic_name, s.medic_jabatan, COALESCE(s.qty_bandage, 0) AS qty_bandage, COALESCE(s.qty_ifaks, 0) AS qty_ifaks, COALESCE(s.qty_painkiller, 0) AS qty_painkiller, (COALESCE(s.qty_bandage, 0) + COALESCE(s.qty_ifaks, 0) + COALESCE(s.qty_painkiller, 0)) AS total_item, s.price, NULL AS identity_id, NULL AS citizen_id FROM sales s WHERE (s.consumer_name LIKE {pattern} OR s.medic_name LIKE {pattern}) ORDER BY s.created_at DESC LIMIT 200").select_as::<ConsumerSale>().await,
        (false, false, false, true) => Ok(Vec::new()),
    }
}

async fn has_column(table: &str, column: &str) -> laravel::Result<bool> {
    let count: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = {table} AND COLUMN_NAME = {column}")
        .scalar().await?.unwrap_or_default();
    Ok(count > 0)
}

async fn has_table(table: &str) -> laravel::Result<bool> {
    let count: i64 = laravel::db::query!("SELECT COUNT(*) AS total FROM information_schema.TABLES WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = {table}")
        .scalar().await?.unwrap_or_default();
    Ok(count > 0)
}

fn effective_unit(user: &User, session: &Session) -> &'static str {
    if user.can_view_all_units.unwrap_or(false) {
        session
            .get::<String>("ems_active_unit")
            .map(|unit| auth_handlers::normalize_unit(&unit))
            .unwrap_or_else(|| auth_handlers::normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood")))
    } else {
        auth_handlers::normalize_unit(user.unit_code.as_deref().unwrap_or("roxwood"))
    }
}

fn valid_date(value: &str) -> bool {
    time::Date::parse(value, &time::format_description::well_known::Iso8601::DEFAULT).is_ok()
}

#[cfg(test)]
mod tests {
    use super::valid_date;

    #[test]
    fn only_calendar_valid_iso_dates_are_accepted() {
        assert!(valid_date("2026-12-05"));
        assert!(!valid_date("2026-02-30"));
        assert!(!valid_date("05-12-2026"));
    }
}

use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde::Serialize;

use crate::models::UserRh;

#[laravel::query]
pub struct MedicalRankingFilters {
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
    #[validate(one_of("current_week", "last_week", "custom"))]
    range: Option<String>,
    #[validate(date)]
    start: Option<String>,
    #[validate(date)]
    end: Option<String>,
}

#[derive(Serialize)]
struct MedicalRankingRow {
    rank: i64,
    medic_name: String,
    position: String,
    transaction_count: i64,
    bandage_count: i64,
    ifaks_count: i64,
    painkiller_count: i64,
    item_count: i64,
    total_price: i64,
    bonus: i64,
}

#[derive(Serialize)]
struct MedicalRankingTotals {
    transaction_count: i64,
    bandage_count: i64,
    ifaks_count: i64,
    painkiller_count: i64,
    item_count: i64,
    total_price: i64,
    bonus: i64,
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<MedicalRankingFilters>,
    session: Session,
) -> laravel::Result<Page> {
    let id = user.id as i32;
    let position: Option<String> = db::query!("SELECT position FROM user_rh WHERE id={id}")
        .select_one()
        .await?
        .or_abort(403)?
        .try_get("position")?;
    if super::promotion_requests::normalize_position(position.as_deref().unwrap_or_default()) == "trainee" {
        laravel::abort!(403);
    }
    let (unit, can_choose_unit) =
        crate::http::unit_scope::selected_in_session(&user, filters.unit.as_deref(), &session, true).await?;
    let range = filters.range.unwrap_or_else(|| "current_week".to_owned());
    let requested_start = filters.start.unwrap_or_default();
    let requested_end = filters.end.unwrap_or_default();

    if range == "custom" && (requested_start.is_empty() || requested_end.is_empty()) {
        invalid!(range => "Pilih tanggal awal dan tanggal akhir untuk rentang custom.");
    }
    if range == "custom" && requested_start > requested_end {
        invalid!(end => "Tanggal akhir harus sama atau setelah tanggal awal.");
    }

    let period = db::query!(
        r#"SELECT TO_CHAR(
                   CASE WHEN {range} = 'last_week' THEN date_trunc('week', CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - 7
                        WHEN {range} = 'custom' THEN {requested_start}::date
                        ELSE date_trunc('week', CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date END,
                   'YYYY-MM-DD') AS period_start,
                  TO_CHAR(
                   CASE WHEN {range} = 'last_week' THEN date_trunc('week', CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - 1
                        WHEN {range} = 'custom' THEN {requested_end}::date
                        ELSE date_trunc('week', CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date + 6 END,
                   'YYYY-MM-DD') AS period_end"#
    )
    .select_one()
    .await?
    .or_abort(500)?;
    let period_start: String = period.try_get("period_start")?;
    let period_end: String = period.try_get("period_end")?;

    let rows = db::query!(
        r#"SELECT COALESCE(MAX(sales.medic_name), '—') AS medic_name,
                  COALESCE(MAX(sales.medic_jabatan), '—') AS position,
                  COUNT(*)::bigint AS transaction_count,
                  COALESCE(SUM(sales.qty_bandage), 0)::bigint AS bandage_count,
                  COALESCE(SUM(sales.qty_ifaks), 0)::bigint AS ifaks_count,
                  COALESCE(SUM(sales.qty_painkiller), 0)::bigint AS painkiller_count,
                  COALESCE(SUM(COALESCE(sales.qty_bandage,0) + COALESCE(sales.qty_ifaks,0) + COALESCE(sales.qty_painkiller,0)), 0)::bigint AS item_count,
                  COALESCE(SUM(sales.price), 0)::bigint AS total_price,
                  FLOOR(COALESCE(SUM(sales.price), 0) * 0.4)::bigint AS bonus
           FROM dashboard_pharmacy_sales sales
           WHERE LOWER(sales.unit_code) = LOWER({unit})
             AND sales.created_at >= {period_start}::date
             AND sales.created_at < ({period_end}::date + INTERVAL '1 day')
           GROUP BY sales.medic_key
           ORDER BY total_price DESC, medic_name ASC"#
    )
    .select()
    .await?;

    let mut totals = MedicalRankingTotals {
        transaction_count: 0,
        bandage_count: 0,
        ifaks_count: 0,
        painkiller_count: 0,
        item_count: 0,
        total_price: 0,
        bonus: 0,
    };
    let rows = rows
        .into_iter()
        .enumerate()
        .map(|(index, row)| {
            let item = MedicalRankingRow {
                rank: index as i64 + 1,
                medic_name: row.try_get("medic_name")?,
                position: row.try_get("position")?,
                transaction_count: row.try_get("transaction_count")?,
                bandage_count: row.try_get("bandage_count")?,
                ifaks_count: row.try_get("ifaks_count")?,
                painkiller_count: row.try_get("painkiller_count")?,
                item_count: row.try_get("item_count")?,
                total_price: row.try_get("total_price")?,
                bonus: row.try_get("bonus")?,
            };
            totals.transaction_count += item.transaction_count;
            totals.bandage_count += item.bandage_count;
            totals.ifaks_count += item.ifaks_count;
            totals.painkiller_count += item.painkiller_count;
            totals.item_count += item.item_count;
            totals.total_price += item.total_price;
            totals.bonus += item.bonus;
            Ok(item)
        })
        .collect::<laravel::Result<Vec<_>>>()?;

    Ok(inertia::render(
        "MedicalRanking",
        props! {
            rows => rows,
            totals => totals,
            range => range,
            start => requested_start,
            end => requested_end,
            period_start => period_start,
            period_end => period_end,
            unit => unit,
            can_choose_unit => can_choose_unit,
        },
    ))
}

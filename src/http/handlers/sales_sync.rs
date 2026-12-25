use laravel::db;
use laravel::prelude::{IntoResponse, Json, Request, Response, StatusCode};
use serde::Serialize;
use serde_json::json;

#[derive(Serialize)]
struct Sale {
    id: i64,
    medic_user_id: Option<i32>,
    medic_name: String,
    package_name: String,
    price: i32,
    qty_bandage: i32,
    qty_ifaks: i32,
    qty_painkiller: i32,
    created_at: String,
    tx_hash: String,
}

pub async fn index(request: Request) -> laravel::Result<Response> {
    let Some(authorization) = request.header("authorization").map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok((StatusCode::UNAUTHORIZED, Json(json!({"error": "No Authorization"}))).into_response());
    };
    let Some(client) = request.header("x-client-id").map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok((StatusCode::UNAUTHORIZED, Json(json!({"error": "No Client ID"}))).into_response());
    };
    let token = authorization.strip_prefix("Bearer ").unwrap_or(authorization).trim();
    let authorized = db::query!(
        "SELECT id FROM api_tokens WHERE btrim(token)={token} AND btrim(client_id)={client} AND is_active=1 LIMIT 1"
    )
    .select_one()
    .await?
    .is_some();
    if !authorized {
        return Ok((StatusCode::FORBIDDEN, Json(json!({"error": "Unauthorized"}))).into_response());
    }

    let rows = db::query!(
        "SELECT id,medic_user_id,medic_name,package_name,price,qty_bandage,qty_ifaks,qty_painkiller,
         to_char(created_at,'YYYY-MM-DD HH24:MI:SS') AS created_at,tx_hash
         FROM (
           SELECT source_id::bigint AS id,source_medic_id AS medic_user_id,medic_name,package_name,price,
             coalesce(qty_bandage,0) AS qty_bandage,coalesce(qty_ifaks,0) AS qty_ifaks,
             coalesce(qty_painkiller,0) AS qty_painkiller,created_at,tx_hash
           FROM ems2_pharmacy_audit_sales WHERE synced_to_sheet=0
           UNION ALL
           SELECT i.api_id,s.medic_user_id,s.medic_name::text,s.package_name::text,s.price,
             s.qty_bandage,s.qty_ifaks,s.qty_painkiller,s.created_at,s.tx_hash::text
           FROM sales s JOIN pharmacy_sync_ids i ON i.sale_id=s.id
           WHERE s.audit_origin='rust' AND s.synced_to_sheet=0
             AND NOT EXISTS (SELECT 1 FROM ems2_pharmacy_audit_sales a WHERE a.tx_hash=s.tx_hash::text)
         ) pending ORDER BY id ASC LIMIT 100"
    )
    .select()
    .await?;
    let sales = rows
        .into_iter()
        .map(|row| -> laravel::Result<Sale> {
            Ok(Sale {
                id: row.try_get("id")?,
                medic_user_id: row.try_get("medic_user_id")?,
                medic_name: row.try_get("medic_name")?,
                package_name: row.try_get("package_name")?,
                price: row.try_get("price")?,
                qty_bandage: row.try_get("qty_bandage")?,
                qty_ifaks: row.try_get("qty_ifaks")?,
                qty_painkiller: row.try_get("qty_painkiller")?,
                created_at: row.try_get("created_at")?,
                tx_hash: row.try_get("tx_hash")?,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;
    Ok(Json(sales).with_header("cache-control", "no-store"))
}

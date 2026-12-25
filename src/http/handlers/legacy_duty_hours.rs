use laravel::auth::Authenticated;
use laravel::prelude::{IntoResponse, Json, Query, Response, StatusCode};
use serde_json::json;

use super::{heli_certificates, pharmacy_audits, pharmacy_summary, salaries};
use crate::models::UserRh;

fn response(Json(mut payload): Json<serde_json::Value>) -> Response {
    let status = if payload["success"] == false {
        payload = json!({"success": false, "message": "Jam duty sementara tidak tersedia."});
        StatusCode::BAD_GATEWAY
    } else {
        if payload["duty_hours"].as_object().is_some_and(|hours| hours.is_empty()) {
            payload["duty_hours"] = json!([]);
        }
        if let Some(object) = payload.as_object_mut() {
            object.remove("seconds");
        }
        StatusCode::OK
    };
    (status, Json(payload))
        .into_response()
        .with_header("cache-control", "no-store, private")
}

pub async fn salary(
    user: Authenticated<UserRh>,
    Query(mut filters): Query<salaries::SalaryFilters>,
    session: laravel::session::Session,
) -> laravel::Result<Response> {
    if filters.range.as_deref() == Some("custom") && (filters.from.is_none() || filters.to.is_none()) {
        filters.range = Some("week4".into());
    }
    Ok(response(salaries::duty(user, Query(filters), session).await?))
}

pub async fn pharmacy(
    user: Authenticated<UserRh>,
    Query(mut filters): Query<pharmacy_audits::AuditFilters>,
    session: laravel::session::Session,
) -> laravel::Result<Response> {
    let range = filters.range.as_deref().unwrap_or_else(|| {
        if filters.from.is_some() && filters.to.is_some() {
            "custom"
        } else {
            "week4"
        }
    });
    let range = if range == "custom" && (filters.from.is_none() || filters.to.is_none()) {
        "week4"
    } else {
        range
    };
    let (from, to) = super::date_ranges::calendar_period(range, filters.from.as_deref(), filters.to.as_deref()).await?;
    filters.from = Some(from);
    filters.to = Some(to);
    Ok(response(pharmacy_audits::duty(user, session, Query(filters)).await?))
}

pub async fn heli(
    user: Authenticated<UserRh>,
    filters: Query<heli_certificates::CertificateFilters>,
) -> laravel::Result<Response> {
    Ok(response(heli_certificates::duty(user, filters).await?))
}

pub async fn pharmacy_monthly(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Response> {
    let payload = pharmacy_summary::monthly_duty_data(&user).await?;
    let (status, payload) = if payload["success"] == false {
        (
            StatusCode::BAD_GATEWAY,
            json!({"success": false, "message": "Data jam duty sementara tidak tersedia."}),
        )
    } else {
        (StatusCode::OK, payload)
    };
    Ok((status, Json(payload))
        .into_response()
        .with_header("cache-control", "no-store, private"))
}

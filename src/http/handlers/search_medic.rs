use laravel::auth::Auth;
use laravel::prelude::*;
use serde::Serialize;

use crate::models::User;

#[laravel::query]
pub struct MedicSearchQuery {
    q: Option<String>,
}

#[derive(laravel::db::FromRow, Serialize)]
struct MedicRow {
    id: i64,
    full_name: Option<String>,
    position: Option<String>,
}

#[derive(Serialize)]
struct MedicSearchResponse {
    success: bool,
    medics: Vec<MedicRow>,
}

pub async fn search(auth: Auth<User>, Query(query): Query<MedicSearchQuery>) -> Response {
    if !matches!(auth.user().await, Ok(Some(_))) {
        return Json(serde_json::json!({
            "success": false,
            "message": "Unauthorized",
        }))
        .into_response()
        .with_status(401);
    }

    let search = query.q.unwrap_or_default().trim().to_owned();
    if search.len() < 2 {
        return Json(MedicSearchResponse {
            success: false,
            medics: Vec::new(),
        })
        .into_response();
    }

    let pattern = format!("%{search}%");
    let rows = match laravel::db::query!(
        "SELECT id, full_name, position FROM user_rh WHERE full_name LIKE {pattern} AND is_active = 1 ORDER BY full_name ASC LIMIT 10"
    )
    .select_as::<MedicRow>()
    .await
    {
        Ok(rows) => rows,
        Err(error) => {
            tracing::error!(error = %error, "Pharmacy medic search failed");
            return Json(serde_json::json!({
                "success": false,
                "message": "Pencarian dokter gagal.",
            }))
            .into_response()
            .with_status(503);
        }
    };

    Json(MedicSearchResponse {
        success: true,
        medics: rows,
    })
    .into_response()
}

#[cfg(test)]
mod tests {
    #[test]
    fn short_queries_match_php_byte_length_check() {
        assert!("a".len() < 2);
        assert!("é".len() >= 2);
    }
}

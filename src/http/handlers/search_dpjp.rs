use laravel::auth::Auth;
use laravel::prelude::*;
use serde::Serialize;

use crate::models::User;

#[laravel::query]
pub struct DpjpSearchQuery {
    q: Option<String>,
}

#[derive(laravel::db::FromRow)]
struct DpjpRow {
    full_name: String,
    position: String,
}

#[derive(Serialize)]
pub struct DpjpResult {
    full_name: String,
    position: String,
    position_label: String,
}

pub async fn search(auth: Auth<User>, Query(query): Query<DpjpSearchQuery>) -> laravel::Result<Response> {
    if auth.user().await?.is_none() {
        return Ok(Json(serde_json::json!({
            "success": false,
            "message": "Unauthorized",
        }))
        .into_response()
        .with_status(401));
    }

    let search = query.q.unwrap_or_default().trim().to_owned();
    if search.chars().count() < 2 {
        return Ok(Json(Vec::<DpjpResult>::new()).into_response());
    }

    let pattern = format!("%{search}%");
    let rows = laravel::db::query!(
        "SELECT full_name, position FROM user_rh WHERE is_active = 1 AND position IN ('co_asst', 'general_practitioner', 'specialist', '(Co.Ast)', 'Dokter Umum', 'Dokter Spesialis') AND LOWER(full_name) LIKE LOWER({pattern}) ORDER BY full_name ASC LIMIT 10"
    )
    .select_as::<DpjpRow>()
    .await?;

    Ok(Json(
        rows.into_iter()
            .map(|row| DpjpResult {
                full_name: row.full_name,
                position_label: position_label(&row.position).to_owned(),
                position: row.position,
            })
            .collect::<Vec<_>>(),
    )
    .into_response())
}

fn position_label(position: &str) -> &str {
    match position.trim().to_ascii_lowercase().as_str() {
        "co_asst" | "(co.ast)" => "Co. Asst",
        "general_practitioner" | "dokter umum" => "Dokter Umum",
        "specialist" | "dokter spesialis" => "Dokter Spesialis",
        _ => position,
    }
}

#[cfg(test)]
mod tests {
    use super::position_label;

    #[test]
    fn dpjp_position_labels_match_legacy_helper() {
        assert_eq!(position_label("co_asst"), "Co. Asst");
        assert_eq!(position_label("(Co.Ast)"), "Co. Asst");
        assert_eq!(position_label("general_practitioner"), "Dokter Umum");
        assert_eq!(position_label("specialist"), "Dokter Spesialis");
        assert_eq!(position_label("Dokter Umum"), "Dokter Umum");
    }
}

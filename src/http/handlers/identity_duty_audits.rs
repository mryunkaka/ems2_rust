use laravel::auth::Authenticated;
use laravel::db;
use laravel::prelude::Redirect;
use serde_json::json;

use crate::models::UserRh;

use super::user_management::{medical_identity_people, scope};

pub async fn store(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Redirect> {
    let (unit, _) = scope(&user).await?;
    if !unit.eq_ignore_ascii_case(crate::http::unit_scope::hospital()) {
        laravel::abort!(403);
    }
    let rows = match crate::integrations::duty_hours::fetch_identity_rows().await {
        Ok(rows) => rows,
        Err(_) => {
            return Ok(Redirect::to("/dashboard/user-management#identity-audit").with(
                "status",
                "Pemeriksaan jam kerja gagal. Hasil sebelumnya tetap tersedia.",
            ));
        }
    };
    let mut people = Vec::new();
    for row in rows {
        let person = json!({"creator": {
            "name": row.name,
            "staff_id": row.staff_id,
            "citizen_id": row.citizen_id
        }});
        people.extend(medical_identity_people(&person));
    }
    let people = serde_json::Value::Array(people).to_string();
    let actor = user.id as i32;
    db::query!(
        "INSERT INTO identity_duty_audits (unit_code,people,checked_at,checked_by)
         VALUES ({unit},{people}::jsonb,CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',{actor})
         ON CONFLICT (unit_code) DO UPDATE SET people=EXCLUDED.people,
           checked_at=EXCLUDED.checked_at,checked_by=EXCLUDED.checked_by"
    )
    .statement()
    .await?;
    Ok(Redirect::to("/dashboard/user-management#identity-audit")
        .with("status", "Pemeriksaan identitas jam kerja selesai."))
}

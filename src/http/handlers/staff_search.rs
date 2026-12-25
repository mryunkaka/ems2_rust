use laravel::auth::Authenticated;
use laravel::db;
use laravel::prelude::{Json, Query};
use laravel::rate_limit::{self, Limit};
use serde_json::{Value, json};

use crate::models::UserRh;

#[laravel::query]
pub struct Search {
    #[validate(max_length(100))]
    q: Option<String>,
    #[validate(max_length(30))]
    scope: Option<String>,
    #[validate(max_length(30))]
    unit_code: Option<String>,
}

pub(super) fn position_label(position: Option<&str>) -> String {
    match position.map(super::promotion_requests::normalize_position).as_deref() {
        Some("trainee") => "Trainee".into(),
        Some("paramedic") => "Paramedic".into(),
        Some("co_asst") => "Co. Asst".into(),
        Some("general_practitioner") => "Dokter Umum".into(),
        Some("specialist") => "Dokter Spesialis".into(),
        Some("") | None => "-".into(),
        _ => position.unwrap_or("-").into(),
    }
}

pub(super) fn role_label(role: &str) -> String {
    match crate::http::middleware::normalize_role(role).as_str() {
        "staff" => "Staff".into(),
        "interviewer & trainer" => "Interviewer & Trainer".into(),
        "probation manager" => "Probation Manager".into(),
        "assisten manager" => "Assisten Manager".into(),
        "lead manager" => "Lead Manager".into(),
        "head manager" => "Head Manager".into(),
        "vice director" => "Vice Director".into(),
        "director" => "Director".into(),
        _ if role.is_empty() => "-".into(),
        _ => role.into(),
    }
}

async fn search(user: &UserRh, query: Search, mode: &str) -> laravel::Result<Json<Value>> {
    let q = query.q.unwrap_or_default().trim().to_owned();
    if q.chars().count() < 2 {
        return Ok(Json(json!([])));
    }
    let home = user.unit_code.as_deref().unwrap_or("roxwood");
    let unit = query.unit_code.as_deref().unwrap_or(home);
    let global = mode != "available";
    if !global && !unit.eq_ignore_ascii_case(home) {
        let all =
            db::query!("SELECT coalesce(can_view_all_units,0) AS all_units FROM user_rh WHERE id={user.id}::bigint")
                .select_one()
                .await?
                .map(|row| row.try_get::<i16>("all_units"))
                .transpose()?
                .unwrap_or(0);
        if all != 1 {
            laravel::abort!(403);
        }
    }
    let scope = match mode {
        "dpjp" => "doctor",
        "available" => "available",
        _ => match query
            .scope
            .as_deref()
            .unwrap_or("all")
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "doctor" => "doctor",
            "assistant" => "assistant",
            _ => "all",
        },
    };
    let scope = scope.to_ascii_lowercase();
    let rows = db::query!(r#"SELECT u.id,u.full_name,u.batch,u.position,u.jenis_kelamin,u.division,u.role
        FROM user_rh u
        WHERE u.is_active=1 AND ({global} OR lower(coalesce(u.unit_code,'roxwood'))=lower({unit}))
        AND (
          strpos(lower(u.full_name),lower({q}))>0 OR
          ({scope}='available' AND (strpos(lower(coalesce(u.position,'')),lower({q}))>0 OR strpos(lower(coalesce(u.division,'')),lower({q}))>0))
        )
        AND ({scope} NOT IN ('doctor','assistant','available') OR
          ({scope}='doctor' AND lower(u.position) IN ('co_asst','general_practitioner','specialist','(co.ast)','dokter umum','dokter spesialis')) OR
          ({scope}='assistant' AND lower(u.position) IN ('paramedic','co_asst','general_practitioner','specialist')) OR
          ({scope}='available' AND lower(u.role)<>'staff' AND EXISTS
             (SELECT 1 FROM training_user_availability a WHERE a.user_id=u.id AND a.status='online')))
        ORDER BY lower(u.full_name),u.id LIMIT 10"#).select().await?;
    let mut results = Vec::new();
    for row in rows {
        let position: Option<String> = row.try_get("position")?;
        let division: Option<String> = row.try_get("division")?;
        let division_label = crate::http::middleware::normalize_division(division.as_deref().unwrap_or(""));
        let division_label = match division_label.as_str() {
            "medis" => "Medis",
            "executive" => "Executive",
            "secretary" => "Secretary",
            "human capital" => "Human Capital",
            "human resource" => "Human Resource",
            "general affair" => "General Affair",
            "medical affair" => "Medical Affair",
            "disciplinary committee" => "Disciplinary Committee",
            "forensic" => "Forensic",
            _ => division.as_deref().unwrap_or(""),
        };
        let name: String = row.try_get("full_name")?;
        let label = position_label(position.as_deref());
        results.push(match mode {
            "dpjp" => json!({"full_name":name,"position":position,"position_label":label}),
            "available" => json!({"id":row.try_get::<i32>("id")?,"full_name":name,
                "role":role_label(&row.try_get::<String>("role")?),"position":label,"division":division_label,"batch":row.try_get::<Option<i32>>("batch")?}),
            _ => json!({"id":row.try_get::<i32>("id")?,"full_name":name,
                "batch":row.try_get::<Option<i32>>("batch")?,"position":label,
                "jenis_kelamin":row.try_get::<Option<String>>("jenis_kelamin")?,"division":division_label}),
        });
    }
    Ok(Json(json!(results)))
}

pub async fn users(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<Search>,
) -> laravel::Result<Json<Value>> {
    limit_search(user.id, "users").await?;
    search(&user, query, "users").await
}

pub async fn legacy_medics(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<Search>,
) -> laravel::Result<Json<Value>> {
    super::consumers::require_access(&user).await?;
    let key = format!("legacy-search-medic:{}", user.id);
    let limit = Limit::per_minute(20);
    rate_limit::check(&key, limit).await??;
    rate_limit::hit(&key, limit).await?;
    let q = query.q.unwrap_or_default().trim().to_owned();
    if q.chars().count() < 2 {
        return Ok(Json(json!({"success": false, "medics": []})));
    }
    let unit = user.unit_code.as_deref().filter(|s| !s.is_empty()).unwrap_or("roxwood");
    let rows = db::query!(
        r#"SELECT id, full_name, position FROM user_rh WHERE is_active = 1
           AND LOWER(COALESCE(NULLIF(unit_code, ''), 'roxwood')) = LOWER({unit})
           AND STRPOS(LOWER(full_name), LOWER({q})) > 0
           ORDER BY LOWER(full_name), id LIMIT 10"#
    )
    .select()
    .await?;
    let mut medics = Vec::new();
    for row in rows {
        medics.push(json!({
            "id": row.try_get::<i32>("id")?,
            "full_name": row.try_get::<String>("full_name")?,
            "position": row.try_get::<Option<String>>("position")?
        }));
    }
    Ok(Json(json!({"success": true, "medics": medics})))
}

pub async fn doctors(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<Search>,
) -> laravel::Result<Json<Value>> {
    search(&user, query, "dpjp").await
}

pub async fn available(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<Search>,
) -> laravel::Result<Json<Value>> {
    limit_search(user.id, "available").await?;
    search(&user, query, "available").await
}

async fn limit_search(user_id: u64, kind: &str) -> laravel::Result<()> {
    let key = format!("staff-search:{kind}:{user_id}");
    let limit = Limit::per_minute(20);
    rate_limit::check(&key, limit).await??;
    rate_limit::hit(&key, limit).await?;
    Ok(())
}

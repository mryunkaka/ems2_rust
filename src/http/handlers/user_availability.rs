use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Json, Query, Valid};
use serde::Serialize;
use serde_json::{Value, json};

use crate::models::UserRh;

#[laravel::query]
pub struct AvailabilityFilters {
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
}

#[derive(Serialize)]
struct OnlineUser {
    id: i32,
    name: String,
    role: String,
    position: String,
    division: String,
    batch: Option<i32>,
    seconds: i64,
}

#[derive(Serialize)]
struct ActiveGroup {
    id: i32,
    batch: i32,
    code: String,
    name: String,
    role: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct AvailabilityChange {
    status: Option<String>,
}

pub async fn legacy_toggle(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<AvailabilityChange>,
) -> laravel::Result<Json<Value>> {
    let status = form.status.as_deref().unwrap_or("").trim();
    if !matches!(status, "online" | "offline") {
        return Ok(Json(json!({"success":false,"message":"Status tidak valid"})));
    }
    let (unit, _) = super::training_groups::selected_unit(&user, None).await?;
    super::training_groups::set_presence(user.id as i32, status, &unit).await?;
    let assignments = db::query!(
        r#"SELECT g.id AS group_id,g.batch,g.group_code,g.group_name,
            g.group_philosophy,m.member_role
        FROM training_group_members m JOIN training_groups g ON g.id=m.group_id
        WHERE m.user_id={user.id}::bigint AND m.is_active=1 AND g.status='active'
        ORDER BY g.batch,g.id"#
    )
    .select()
    .await?
    .into_iter()
    .map(|row| -> laravel::Result<Value> {
        Ok(
            json!({"group_id":row.try_get::<i32>("group_id")?,"batch":row.try_get::<i32>("batch")?,
                "group_code":row.try_get::<String>("group_code")?,"group_name":row.try_get::<String>("group_name")?,
                "group_philosophy":row.try_get::<Option<String>>("group_philosophy")?,
                "member_role":row.try_get::<String>("member_role")?}),
        )
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    Ok(Json(json!({"success":true,"status":status,"assignments":assignments})))
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<AvailabilityFilters>,
    session: laravel::session::Session,
) -> laravel::Result<Page> {
    let own_unit = user
        .unit_code
        .clone()
        .unwrap_or_else(|| "roxwood".into())
        .to_lowercase();
    let (unit, can_switch) =
        crate::http::unit_scope::selected_in_session(&user, filters.unit.as_deref(), &session, true).await?;
    if !can_switch
        && filters
            .unit
            .as_deref()
            .is_some_and(|requested| !requested.eq_ignore_ascii_case(&own_unit))
    {
        laravel::abort!(403);
    }
    super::training_groups::autofill_all(&unit).await?;
    let id = user.id as i32;
    let online = db::query!(
        r#"SELECT u.id,u.full_name,u.role,u.position,u.division,u.batch,
      greatest(coalesce(extract(epoch FROM ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')-
        (SELECT s.session_start FROM training_user_availability_sessions s WHERE s.user_id=u.id
          AND s.session_end IS NULL ORDER BY s.session_start DESC LIMIT 1)))::bigint,0),0) AS seconds
      FROM training_user_availability a JOIN user_rh u ON u.id=a.user_id
      WHERE a.status='online' AND u.is_active=1 AND lower(coalesce(u.unit_code,'roxwood'))=lower({unit})
      ORDER BY u.role DESC,u.full_name"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<OnlineUser> {
        Ok(OnlineUser {
            id: r.try_get("id")?,
            name: r.try_get("full_name")?,
            role: super::staff_search::role_label(&r.try_get::<String>("role")?),
            position: super::staff_search::position_label(r.try_get::<Option<String>>("position")?.as_deref()),
            division: super::organization_structure::division(
                &r.try_get::<Option<String>>("division")?.unwrap_or_default(),
            ),
            batch: r.try_get("batch")?,
            seconds: r.try_get("seconds")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let groups = db::query!(
        r#"SELECT g.id,g.batch,g.group_code,g.group_name,m.member_role FROM training_group_members m
      JOIN training_groups g ON g.id=m.group_id WHERE m.user_id={id} AND m.is_active=1 AND g.status='active'
      ORDER BY g.batch,g.id"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<ActiveGroup> {
        Ok(ActiveGroup {
            id: r.try_get("id")?,
            batch: r.try_get("batch")?,
            code: r.try_get("group_code")?,
            name: r.try_get("group_name")?,
            role: r.try_get("member_role")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let is_online =
        db::query!("SELECT user_id FROM training_user_availability WHERE user_id={id} AND status='online' LIMIT 1")
            .select_one()
            .await?
            .is_some();
    Ok(inertia::render(
        "UserAvailability",
        props! {
        online, groups, is_online, unit, can_switch, user_name => user.full_name
        },
    ))
}

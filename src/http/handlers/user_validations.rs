use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Params, Query, Redirect, Valid};
use laravel::session::Session;
use laravel::validation::invalid;
use serde::Serialize;

use crate::http::middleware::dashboard_access::Access;
use crate::models::UserRh;

#[derive(Serialize)]
struct Account {
    id: i32,
    name: String,
    role: String,
    position: Option<String>,
    verified: bool,
    active: bool,
    registered: Option<String>,
    can_change: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Decision {
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
    #[validate(required, one_of("approve", "reject"))]
    action: String,
}

#[laravel::query]
pub struct ValidationFilters {
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
    #[validate(min_value(1))]
    confirm_id: Option<i32>,
    #[validate(one_of("approve", "reject"))]
    action: Option<String>,
}

#[laravel::query]
pub struct LegacyValidation {
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
    #[validate(min_value(1))]
    id: i32,
    #[validate(required, one_of("approve", "reject"))]
    act: String,
}

pub async fn legacy(
    Authenticated(user): Authenticated<UserRh>,
    Query(input): Query<LegacyValidation>,
) -> laravel::Result<Redirect> {
    if !Access::load(&user).await?.permits("user-validations") || input.id as u64 == user.id {
        laravel::abort!(403);
    }
    let (unit, _) = crate::http::unit_scope::selected_account_unit(&user, input.unit.as_deref()).await?;
    let suffix = if input.unit.is_some() {
        format!("&unit={unit}")
    } else {
        String::new()
    };
    Ok(Redirect::to(&format!(
        "/dashboard/user-validations?confirm_id={}&action={}{}",
        input.id, input.act, suffix
    )))
}

pub async fn index(
    Authenticated(user): Authenticated<UserRh>,
    Query(filters): Query<ValidationFilters>,
    session: Session,
) -> laravel::Result<Page> {
    if !Access::load(&user).await?.permits("user-validations") {
        laravel::abort!(403);
    }
    let (unit, can_choose_unit) =
        crate::http::unit_scope::selected_in_session(&user, filters.unit.as_deref(), &session, true).await?;
    db::query!(
        r#"UPDATE user_rh SET is_active=1
           WHERE is_verified=1 AND is_active=0 AND resigned_at IS NULL
             AND coalesce(trim(resign_reason),'')='' AND resigned_by IS NULL
             AND lower(coalesce(unit_code,'roxwood'))=lower({unit})"#
    )
    .statement()
    .await?;
    let accounts = db::query!(
        r#"SELECT id,full_name,role,position,is_verified,is_active,created_at::text AS registered
      FROM user_rh WHERE lower(coalesce(unit_code,'roxwood'))=lower({unit})
      ORDER BY is_verified ASC,created_at DESC NULLS LAST,id DESC"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Account> {
        let id: i32 = r.try_get("id")?;
        let role: String = r.try_get("role")?;
        let verified: i16 = r.try_get("is_verified")?;
        let active: i16 = r.try_get("is_active")?;
        let privileged = crate::http::middleware::dashboard_access::manager_plus(&role);
        Ok(Account {
            id,
            name: r.try_get("full_name")?,
            role,
            position: r.try_get("position")?,
            verified: verified == 1,
            active: active == 1,
            registered: r.try_get("registered")?,
            can_change: id as u64 != user.id
                && (!privileged || crate::http::middleware::normalize_role(&user.role) == "director"),
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let confirmation = filters.confirm_id.zip(filters.action).filter(|(id, action)| {
        accounts.iter().any(|account| {
            account.id == *id
                && account.can_change
                && ((action == "reject" && account.verified) || (action == "approve" && !account.verified))
        })
    });
    Ok(inertia::render(
        "UserValidations",
        props! { accounts, confirmation, unit, can_choose_unit },
    ))
}

pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
    Valid(form): Valid<Decision>,
) -> laravel::Result<Redirect> {
    if !Access::load(&user).await?.permits("user-validations") || id as u64 == user.id {
        laravel::abort!(403);
    }
    let (unit, _) = crate::http::unit_scope::selected_account_unit(&user, form.unit.as_deref()).await?;
    let changed = db::transaction(async |tx| {
        let row = db::query!(
            tx,
            r#"SELECT full_name,role,is_verified FROM user_rh WHERE id={id}
          AND lower(coalesce(unit_code,'roxwood'))=lower({unit}) FOR UPDATE"#
        )
        .select_one()
        .await?;
        let Some(row) = row else {
            return Ok(false);
        };
        let role: String = row.try_get("role")?;
        let privileged = crate::http::middleware::dashboard_access::manager_plus(&role);
        if privileged && crate::http::middleware::normalize_role(&user.role) != "director" {
            return Ok(false);
        }
        let verified: i16 = row.try_get("is_verified")?;
        let approve = form.action == "approve";
        if (approve && verified == 1) || (!approve && verified == 0) {
            return Ok(false);
        }
        let value: i16 = if approve { 1 } else { 0 };
        let name: String = row.try_get("full_name")?;
        let action = if approve { "approve" } else { "reject" };
        let summary = if approve {
            "Verifikasi akun disetujui"
        } else {
            "Verifikasi akun dicabut"
        };
        db::query!(
            tx,
            "UPDATE user_rh SET is_verified={value},is_active={value},
              resign_reason=CASE WHEN {value}=1 THEN NULL ELSE resign_reason END,
              resigned_by=CASE WHEN {value}=1 THEN NULL ELSE resigned_by END,
              resigned_at=CASE WHEN {value}=1 THEN NULL ELSE resigned_at END WHERE id={id}"
        )
        .statement()
        .await?;
        db::query!(
            tx,
            r#"INSERT INTO account_update_logs
          (target_user_id,target_name,editor_user_id,editor_name,editor_role,action_type,summary)
          VALUES ({id},{name},{user.id}::bigint,{user.full_name},{user.role},{action},{summary})"#
        )
        .statement()
        .await?;
        Ok(true)
    })
    .await?;
    if !changed {
        invalid!(action => "Akun tidak tersedia atau statusnya sudah berubah.");
    }
    Ok(Redirect::to(&format!("/dashboard/user-validations?unit={unit}"))
        .with("status", "Status verifikasi akun diperbarui."))
}

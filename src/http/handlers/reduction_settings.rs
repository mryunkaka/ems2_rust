use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{OrAbort, Redirect, Valid};
use laravel::validation::invalid;
use serde::Serialize;

use crate::http::middleware::{normalize_division, normalize_role};
use crate::models::UserRh;

#[derive(Serialize)]
struct Setting {
    kind: String,
    points: i32,
    updated_by: Option<String>,
    updated: Option<String>,
}

#[derive(Serialize)]
struct SettingChange {
    id: i64,
    kind: String,
    old_points: i32,
    new_points: i32,
    changed_by: String,
    changed_at: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct SettingsInput {
    #[validate(min_value(0), max_value(100))]
    social_service: i32,
    #[validate(min_value(0), max_value(100))]
    assistant_minor: i32,
    #[validate(min_value(0), max_value(100))]
    assistant_major: i32,
    #[validate(min_value(0), max_value(100))]
    dpjp_minor: i32,
    #[validate(min_value(0), max_value(100))]
    dpjp_major: i32,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacySettingsInput {
    points: SettingsInput,
}

pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    authorize(&user).await?;
    let settings = db::query!(
        r#"SELECT s.reduction_type,s.reduction_points AS points,
        COALESCE(u.full_name, CASE WHEN s.updated_by IS NULL THEN 'Nilai awal sistem' ELSE 'Akun dihapus' END) AS updated_by,
        TO_CHAR(s.updated_at,'YYYY-MM-DD HH24:MI') AS updated
        FROM disciplinary_medical_reduction_settings s LEFT JOIN user_rh u ON u.id=s.updated_by ORDER BY s.reduction_type"#
    )
    .select().await?
    .into_iter().map(|r| -> laravel::Result<Setting> {
        Ok(Setting {
            kind: r.try_get("reduction_type")?, points: r.try_get("points")?,
            updated_by: r.try_get("updated_by")?, updated: r.try_get("updated")?,
        })
    }).collect::<laravel::Result<Vec<_>>>()?;
    let history = db::query!(
        r#"SELECT a.id,a.reduction_type,a.old_points,a.new_points,
        COALESCE(u.full_name,'Akun dihapus') AS changed_by,
        TO_CHAR(a.changed_at,'YYYY-MM-DD HH24:MI') AS changed_at
        FROM disciplinary_medical_reduction_settings_audit a LEFT JOIN user_rh u ON u.id=a.changed_by
        ORDER BY a.changed_at DESC,a.id DESC LIMIT 100"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<SettingChange> {
        Ok(SettingChange {
            id: r.try_get("id")?,
            kind: r.try_get("reduction_type")?,
            old_points: r.try_get("old_points")?,
            new_points: r.try_get("new_points")?,
            changed_by: r.try_get("changed_by")?,
            changed_at: r.try_get("changed_at")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    Ok(inertia::render("ReductionSettings", props! { settings, history }))
}

pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<SettingsInput>,
) -> laravel::Result<Redirect> {
    save(&user, form).await
}

pub async fn legacy_update(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacySettingsInput>,
) -> laravel::Result<Redirect> {
    save(&user, form.points).await
}

async fn save(user: &UserRh, form: SettingsInput) -> laravel::Result<Redirect> {
    authorize(user).await?;
    let values = [
        ("social_service", form.social_service),
        ("assistant_minor", form.assistant_minor),
        ("assistant_major", form.assistant_major),
        ("dpjp_minor", form.dpjp_minor),
        ("dpjp_major", form.dpjp_major),
    ];
    if values.iter().any(|(_, value)| !(0..=100).contains(value)) {
        invalid!(points => "Nilai poin harus antara 0 dan 100.");
    }
    let actor = user.id as i32;
    db::transaction(async |tx| {
        for (kind, points) in values {
            let row = db::query!(tx, "SELECT reduction_points FROM disciplinary_medical_reduction_settings WHERE reduction_type={kind} FOR UPDATE")
                .select_one().await?.or_abort(422)?;
            let old: i32 = row.try_get("reduction_points")?;
            if old == points { continue; }
            db::query!(tx, r#"INSERT INTO disciplinary_medical_reduction_settings_audit
                (reduction_type,old_points,new_points,changed_by,changed_at)
                VALUES ({kind},{old},{points},{actor},CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')"#)
                .statement().await?;
            db::query!(tx, r#"UPDATE disciplinary_medical_reduction_settings
                SET reduction_points={points},updated_by={actor},updated_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
                WHERE reduction_type={kind}"#).statement().await?;
        }
        Ok(())
    }).await?;
    Ok(Redirect::to("/dashboard/reduction-settings").with("status", "Nilai pengurangan berhasil disimpan."))
}

async fn authorize(user: &UserRh) -> laravel::Result<()> {
    if user.is_programmer_roxwood() {
        return Ok(());
    }
    let id = user.id as i32;
    let row = db::query!("SELECT division FROM user_rh WHERE id={id}")
        .select_one()
        .await?
        .or_abort(403)?;
    let division: Option<String> = row.try_get("division")?;
    let role = normalize_role(&user.role);
    if normalize_division(&division.unwrap_or_default()) != "disciplinary committee"
        || !matches!(
            role.as_str(),
            "probation manager" | "assisten manager" | "lead manager" | "head manager" | "vice director" | "director"
        )
    {
        laravel::abort!(403);
    }
    Ok(())
}

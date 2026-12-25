use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Params, Redirect, Valid};
use laravel::validation::invalid;
use serde::Serialize;

use crate::http::middleware::{normalize_division, normalize_role};
use crate::models::UserRh;

#[laravel::input]
#[derive(Default, Serialize)]
#[serde(default)]
pub struct Permissions {
    pub can_view_forensic_medics: bool,
    pub can_view_private_patients: bool,
    pub can_view_visum_results: bool,
    pub can_view_archive: bool,
    pub patients_view_all: bool,
    pub patients_view_own: bool,
    pub patients_create: bool,
    pub patients_edit: bool,
    pub patients_delete: bool,
    pub visum_view_all: bool,
    pub visum_view_own: bool,
    pub visum_create: bool,
    pub visum_edit: bool,
    pub visum_delete: bool,
    pub archive_view_all: bool,
    pub archive_view_own: bool,
    pub archive_create: bool,
    pub archive_edit: bool,
    pub archive_delete: bool,
    pub can_view_all: bool,
    pub can_view_own: bool,
    pub can_create: bool,
    pub can_edit: bool,
    pub can_delete: bool,
}

#[derive(Serialize)]
struct Grant {
    user_id: i32,
    name: String,
    division: Option<String>,
    permissions: Permissions,
}
#[derive(Serialize)]
struct Person {
    id: i32,
    name: String,
    division: Option<String>,
}

async fn admin(user: &UserRh) -> laravel::Result<()> {
    let row = db::query!("SELECT division FROM user_rh WHERE id={user.id}::bigint")
        .select_one()
        .await?;
    let division = row.and_then(|r| r.try_get::<Option<String>>("division").ok().flatten());
    let division = normalize_division(division.as_deref().unwrap_or_default());
    let role = normalize_role(&user.role);
    if !user.is_programmer_roxwood()
        && division != "executive"
        && !matches!(role.as_str(), "director" | "vice director")
        && !(division == "forensic" && role == "head manager")
    {
        laravel::abort!(403);
    }
    Ok(())
}

pub(crate) async fn can_view_history(user: &UserRh) -> laravel::Result<bool> {
    let row = db::query!("SELECT division FROM user_rh WHERE id={user.id}::bigint")
        .select_one()
        .await?;
    let division = row.and_then(|r| r.try_get::<Option<String>>("division").ok().flatten());
    let division = normalize_division(division.as_deref().unwrap_or_default());
    let role = normalize_role(&user.role);
    Ok(matches!(division.as_str(), "forensic" | "executive" | "secretary")
        || matches!(role.as_str(), "director" | "vice director")
        || user.is_programmer_roxwood())
}

pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    admin(&user).await?;
    let grants=db::query!("SELECT g.medic_user_id,u.full_name,u.division,to_jsonb(g)::text AS permissions FROM forensic_private_access_grants g JOIN user_rh u ON u.id=g.medic_user_id ORDER BY u.full_name")
        .select().await?.into_iter().map(|r| -> laravel::Result<Grant> {
            let json:String=r.try_get("permissions")?;
            let permissions=decode(&json)?;
            Ok(Grant{user_id:r.try_get("medic_user_id")?,name:r.try_get("full_name")?,division:r.try_get("division")?,permissions})
        }).collect::<laravel::Result<Vec<_>>>()?;
    let people =
        db::query!("SELECT id,full_name,division FROM user_rh WHERE is_active=1 AND is_verified=1 ORDER BY full_name")
            .select()
            .await?
            .into_iter()
            .map(|r| -> laravel::Result<Person> {
                Ok(Person {
                    id: r.try_get("id")?,
                    name: r.try_get("full_name")?,
                    division: r.try_get("division")?,
                })
            })
            .collect::<laravel::Result<Vec<_>>>()?;
    Ok(inertia::render("ForensicAccess", props! {grants,people}))
}

#[laravel::input]
#[validate(authenticated)]
pub struct GrantInput {
    #[validate(required, min_value(1))]
    user_id: i32,
    permissions: Permissions,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyAction {
    action: String,
    medic_user_id: i32,
    #[serde(default)]
    can_view_forensic_medics: bool,
    #[serde(default)]
    can_view_private_patients: bool,
    #[serde(default)]
    can_view_visum_results: bool,
    #[serde(default)]
    can_view_archive: bool,
    #[serde(default)]
    patients_view_all: bool,
    #[serde(default)]
    patients_view_own: bool,
    #[serde(default)]
    patients_create: bool,
    #[serde(default)]
    patients_edit: bool,
    #[serde(default)]
    patients_delete: bool,
    #[serde(default)]
    visum_view_all: bool,
    #[serde(default)]
    visum_view_own: bool,
    #[serde(default)]
    visum_create: bool,
    #[serde(default)]
    visum_edit: bool,
    #[serde(default)]
    visum_delete: bool,
    #[serde(default)]
    archive_view_all: bool,
    #[serde(default)]
    archive_view_own: bool,
    #[serde(default)]
    archive_create: bool,
    #[serde(default)]
    archive_edit: bool,
    #[serde(default)]
    archive_delete: bool,
    #[serde(default)]
    can_view_all: bool,
    #[serde(default)]
    can_view_own: bool,
    #[serde(default)]
    can_create: bool,
    #[serde(default)]
    can_edit: bool,
    #[serde(default)]
    can_delete: bool,
}

pub async fn legacy_action(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyAction>,
) -> laravel::Result<Redirect> {
    admin(&user).await?;
    if form.medic_user_id <= 0 {
        invalid!(medic_user_id => "Pilih nama medis terlebih dahulu.");
    }
    let permissions = Permissions {
        can_view_forensic_medics: form.can_view_forensic_medics,
        can_view_private_patients: form.can_view_private_patients,
        can_view_visum_results: form.can_view_visum_results,
        can_view_archive: form.can_view_archive,
        patients_view_all: form.patients_view_all,
        patients_view_own: form.patients_view_own,
        patients_create: form.patients_create,
        patients_edit: form.patients_edit,
        patients_delete: form.patients_delete,
        visum_view_all: form.visum_view_all,
        visum_view_own: form.visum_view_own,
        visum_create: form.visum_create,
        visum_edit: form.visum_edit,
        visum_delete: form.visum_delete,
        archive_view_all: form.archive_view_all,
        archive_view_own: form.archive_view_own,
        archive_create: form.archive_create,
        archive_edit: form.archive_edit,
        archive_delete: form.archive_delete,
        can_view_all: form.can_view_all,
        can_view_own: form.can_view_own,
        can_create: form.can_create,
        can_edit: form.can_edit,
        can_delete: form.can_delete,
    };
    match form.action.as_str() {
        "save" => {
            if !permissions.any_enabled() {
                invalid!(permissions => "Pilih minimal satu izin untuk medis ini.");
            }
            save_grant(&user, form.medic_user_id, permissions).await
        }
        "revoke" => destroy(Authenticated(user), Params(form.medic_user_id)).await,
        _ => {
            invalid!(action => "Aksi izin Forensic tidak dikenali.");
        }
    }
}

impl Permissions {
    fn any_enabled(&self) -> bool {
        serde_json::to_value(self)
            .ok()
            .and_then(|v| v.as_object().map(|m| m.values().any(|v| v == true)))
            .unwrap_or(false)
    }
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<GrantInput>,
) -> laravel::Result<Redirect> {
    save_grant(&user, form.user_id, form.permissions).await
}

async fn save_grant(user: &UserRh, id: i32, mut p: Permissions) -> laravel::Result<Redirect> {
    admin(&user).await?;
    p.can_view_private_patients =
        p.patients_view_all || p.patients_view_own || p.patients_create || p.patients_edit || p.patients_delete;
    p.can_view_visum_results = p.visum_view_all || p.visum_view_own || p.visum_create || p.visum_edit || p.visum_delete;
    p.can_view_archive =
        p.archive_view_all || p.archive_view_own || p.archive_create || p.archive_edit || p.archive_delete;
    if !p.any_enabled() {
        invalid!(permissions => "Pilih minimal satu izin untuk medis ini.");
    }
    let name = db::query!("SELECT full_name FROM user_rh WHERE id={id} AND is_active=1 AND is_verified=1")
        .select_one()
        .await?;
    let Some(name) = name else {
        invalid!(user_id => "Akun aktif tidak ditemukan.");
    };
    let name: String = name.try_get("full_name")?;
    let view_all = p.can_view_all;
    let view_own = p.can_view_own;
    let create = p.can_create;
    let edit = p.can_edit;
    let delete = p.can_delete;
    let snapshot = serde_json::to_string(&p).map_err(|e| laravel::Error::msg(e.to_string()))?;
    db::transaction(async |tx| {
        db::query!(tx,"INSERT INTO forensic_private_access_grants (medic_user_id,medic_name_snapshot,can_view_forensic_medics,can_view_private_patients,can_view_visum_results,can_view_archive,patients_view_all,patients_view_own,patients_create,patients_edit,patients_delete,visum_view_all,visum_view_own,visum_create,visum_edit,visum_delete,archive_view_all,archive_view_own,archive_create,archive_edit,archive_delete,can_view_all,can_view_own,can_create,can_edit,can_delete,granted_by,granted_by_name_snapshot) VALUES ({id},{name},({p.can_view_forensic_medics}::boolean)::int::smallint,({p.can_view_private_patients}::boolean)::int::smallint,({p.can_view_visum_results}::boolean)::int::smallint,({p.can_view_archive}::boolean)::int::smallint,({p.patients_view_all}::boolean)::int::smallint,({p.patients_view_own}::boolean)::int::smallint,({p.patients_create}::boolean)::int::smallint,({p.patients_edit}::boolean)::int::smallint,({p.patients_delete}::boolean)::int::smallint,({p.visum_view_all}::boolean)::int::smallint,({p.visum_view_own}::boolean)::int::smallint,({p.visum_create}::boolean)::int::smallint,({p.visum_edit}::boolean)::int::smallint,({p.visum_delete}::boolean)::int::smallint,({p.archive_view_all}::boolean)::int::smallint,({p.archive_view_own}::boolean)::int::smallint,({p.archive_create}::boolean)::int::smallint,({p.archive_edit}::boolean)::int::smallint,({p.archive_delete}::boolean)::int::smallint,({view_all}::boolean)::int::smallint,({view_own}::boolean)::int::smallint,({create}::boolean)::int::smallint,({edit}::boolean)::int::smallint,({delete}::boolean)::int::smallint,{user.id}::bigint,{user.full_name}) ON CONFLICT (medic_user_id) DO UPDATE SET medic_name_snapshot=EXCLUDED.medic_name_snapshot,can_view_forensic_medics=EXCLUDED.can_view_forensic_medics,can_view_private_patients=EXCLUDED.can_view_private_patients,can_view_visum_results=EXCLUDED.can_view_visum_results,can_view_archive=EXCLUDED.can_view_archive,patients_view_all=EXCLUDED.patients_view_all,patients_view_own=EXCLUDED.patients_view_own,patients_create=EXCLUDED.patients_create,patients_edit=EXCLUDED.patients_edit,patients_delete=EXCLUDED.patients_delete,visum_view_all=EXCLUDED.visum_view_all,visum_view_own=EXCLUDED.visum_view_own,visum_create=EXCLUDED.visum_create,visum_edit=EXCLUDED.visum_edit,visum_delete=EXCLUDED.visum_delete,archive_view_all=EXCLUDED.archive_view_all,archive_view_own=EXCLUDED.archive_view_own,archive_create=EXCLUDED.archive_create,archive_edit=EXCLUDED.archive_edit,archive_delete=EXCLUDED.archive_delete,can_view_all=EXCLUDED.can_view_all,can_view_own=EXCLUDED.can_view_own,can_create=EXCLUDED.can_create,can_edit=EXCLUDED.can_edit,can_delete=EXCLUDED.can_delete,granted_by=EXCLUDED.granted_by,granted_by_name_snapshot=EXCLUDED.granted_by_name_snapshot,updated_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'").statement().await?;
        db::query!(tx,"INSERT INTO forensic_access_audits (actor_id,target_user_id,action,permissions) VALUES ({user.id}::bigint,{id},'grant',{snapshot}::jsonb)").statement().await?;
        Ok(())
    }).await?;
    Ok(Redirect::to("/dashboard/forensic-access").with("status", "Izin disimpan."))
}

pub async fn destroy(Authenticated(user): Authenticated<UserRh>, Params(id): Params<i32>) -> laravel::Result<Redirect> {
    admin(&user).await?;
    db::transaction(async |tx| {
        db::query!(tx,"DELETE FROM forensic_private_access_grants WHERE medic_user_id={id}").statement().await?;
        db::query!(tx,"INSERT INTO forensic_access_audits (actor_id,target_user_id,action,permissions) VALUES ({user.id}::bigint,{id},'revoke','{{}}'::jsonb)").statement().await?;
        Ok(())
    }).await?;
    Ok(Redirect::to("/dashboard/forensic-access").with("status", "Izin dicabut."))
}

pub async fn permissions(user: &UserRh) -> laravel::Result<Permissions> {
    if can_view_history(user).await? {
        return Ok(Permissions {
            can_view_forensic_medics: true,
            can_view_private_patients: true,
            can_view_visum_results: true,
            can_view_archive: true,
            patients_view_all: true,
            patients_view_own: true,
            patients_create: true,
            patients_edit: true,
            patients_delete: true,
            visum_view_all: true,
            visum_view_own: true,
            visum_create: true,
            visum_edit: true,
            visum_delete: true,
            archive_view_all: true,
            archive_view_own: true,
            archive_create: true,
            archive_edit: true,
            archive_delete: true,
            can_view_all: true,
            can_view_own: true,
            can_create: true,
            can_edit: true,
            can_delete: true,
        });
    }

    let row = db::query!(
        "SELECT to_jsonb(g)::text AS permissions FROM forensic_private_access_grants g WHERE medic_user_id={user.id}::bigint"
    )
    .select_one()
    .await?;
    let Some(row) = row else {
        return Ok(Permissions::default());
    };
    let json: String = row.try_get("permissions")?;
    let mut p = decode(&json)?;
    p.can_view_own |= p.can_view_all || p.can_create || p.can_edit || p.can_delete;
    p.patients_view_own |= p.patients_view_all || p.patients_create || p.patients_edit || p.patients_delete;
    p.visum_view_own |= p.visum_view_all || p.visum_create || p.visum_edit || p.visum_delete;
    p.archive_view_own |= p.archive_view_all || p.archive_create || p.archive_edit || p.archive_delete;
    p.can_view_private_patients = p.patients_view_own;
    p.can_view_visum_results = p.visum_view_own;
    p.can_view_archive = p.archive_view_own;
    Ok(p)
}

fn decode(json: &str) -> laravel::Result<Permissions> {
    let raw: serde_json::Value = serde_json::from_str(json).map_err(|e| laravel::Error::msg(e.to_string()))?;
    let mut p = Permissions::default();
    p.can_view_forensic_medics = raw.get("can_view_forensic_medics").and_then(|v| v.as_i64()) == Some(1);
    p.can_view_private_patients = raw.get("can_view_private_patients").and_then(|v| v.as_i64()) == Some(1);
    p.can_view_visum_results = raw.get("can_view_visum_results").and_then(|v| v.as_i64()) == Some(1);
    p.can_view_archive = raw.get("can_view_archive").and_then(|v| v.as_i64()) == Some(1);
    p.patients_view_all = raw.get("patients_view_all").and_then(|v| v.as_i64()) == Some(1);
    p.patients_view_own = raw.get("patients_view_own").and_then(|v| v.as_i64()) == Some(1);
    p.patients_create = raw.get("patients_create").and_then(|v| v.as_i64()) == Some(1);
    p.patients_edit = raw.get("patients_edit").and_then(|v| v.as_i64()) == Some(1);
    p.patients_delete = raw.get("patients_delete").and_then(|v| v.as_i64()) == Some(1);
    p.visum_view_all = raw.get("visum_view_all").and_then(|v| v.as_i64()) == Some(1);
    p.visum_view_own = raw.get("visum_view_own").and_then(|v| v.as_i64()) == Some(1);
    p.visum_create = raw.get("visum_create").and_then(|v| v.as_i64()) == Some(1);
    p.visum_edit = raw.get("visum_edit").and_then(|v| v.as_i64()) == Some(1);
    p.visum_delete = raw.get("visum_delete").and_then(|v| v.as_i64()) == Some(1);
    p.archive_view_all = raw.get("archive_view_all").and_then(|v| v.as_i64()) == Some(1);
    p.archive_view_own = raw.get("archive_view_own").and_then(|v| v.as_i64()) == Some(1);
    p.archive_create = raw.get("archive_create").and_then(|v| v.as_i64()) == Some(1);
    p.archive_edit = raw.get("archive_edit").and_then(|v| v.as_i64()) == Some(1);
    p.archive_delete = raw.get("archive_delete").and_then(|v| v.as_i64()) == Some(1);
    p.can_view_all = raw.get("can_view_all").and_then(|v| v.as_i64()) == Some(1);
    p.can_view_own = raw.get("can_view_own").and_then(|v| v.as_i64()) == Some(1);
    p.can_create = raw.get("can_create").and_then(|v| v.as_i64()) == Some(1);
    p.can_edit = raw.get("can_edit").and_then(|v| v.as_i64()) == Some(1);
    p.can_delete = raw.get("can_delete").and_then(|v| v.as_i64()) == Some(1);
    Ok(p)
}

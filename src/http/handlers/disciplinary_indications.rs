use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Params, Redirect, Valid};
use laravel::validation::invalid;
use serde::Serialize;

use crate::http::handlers::disciplinary_cases::can_manage_committee;
use crate::models::UserRh;

#[derive(Serialize)]
struct Indication {
    id: i64,
    code: String,
    name: String,
    description: Option<String>,
    points: i32,
    tolerance: String,
    active: bool,
    created_by: Option<String>,
    updated_by: Option<String>,
    updated: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct IndicationInput {
    #[validate(required, max_length(150))]
    pub(super) name: String,
    #[validate(min_value(0), max_value(10000))]
    pub(super) points: i32,
    #[validate(required, one_of("tolerable", "non_tolerable"))]
    pub(super) tolerance: String,
    #[validate(max_length(10000))]
    pub(super) description: Option<String>,
    pub(super) active: bool,
}

pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    if !can_manage_committee(&user).await? {
        laravel::abort!(403);
    }
    let indications = db::query!(
        r#"SELECT d.id, d.code, d.name, d.description, d.default_points,
        d.tolerance_type, d.is_active <> 0 AS active, creator.full_name AS created_by,
        updater.full_name AS updated_by, TO_CHAR(d.updated_at,'YYYY-MM-DD HH24:MI') AS updated
        FROM disciplinary_indications d LEFT JOIN user_rh creator ON creator.id = d.created_by
        LEFT JOIN user_rh updater ON updater.id = d.updated_by ORDER BY d.name"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Indication> {
        Ok(Indication {
            id: r.try_get("id")?,
            code: r.try_get("code")?,
            name: r.try_get("name")?,
            description: r.try_get("description")?,
            points: r.try_get("default_points")?,
            tolerance: r.try_get("tolerance_type")?,
            active: r.try_get("active")?,
            created_by: r.try_get("created_by")?,
            updated_by: r.try_get("updated_by")?,
            updated: r.try_get("updated")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    Ok(inertia::render("DisciplinaryIndications", props! { indications }))
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<IndicationInput>,
) -> laravel::Result<Redirect> {
    save(&user, None, form).await
}

pub(super) async fn save(user: &UserRh, id: Option<i64>, form: IndicationInput) -> laravel::Result<Redirect> {
    if let Some(id) = id {
        return edit(user, id, form).await;
    }
    if !can_manage_committee(user).await? {
        laravel::abort!(403);
    }
    let name = form.name.trim();
    let code = name
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("_")
        .chars()
        .take(100)
        .collect::<String>();
    if code.is_empty() {
        invalid!(name => "Nama harus memuat huruf atau angka.");
    }
    let actor = user.id as i32;
    let row = db::query!(
        r#"INSERT INTO disciplinary_indications
        (code, name, description, default_points, tolerance_type, is_active, created_by, updated_by)
        VALUES ({code}, {name}, {form.description}, {form.points}, {form.tolerance},
          CASE WHEN {form.active} THEN 1 ELSE 0 END, {actor}, {actor})
        ON CONFLICT (code) DO NOTHING RETURNING id"#
    )
    .select_one()
    .await?;
    if row.is_none() {
        invalid!(name => "Kode kategori sudah digunakan.");
    }
    Ok(Redirect::to("/dashboard/disciplinary-indications").with("status", "Poin pelanggaran berhasil ditambahkan."))
}

pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i64>,
    Valid(form): Valid<IndicationInput>,
) -> laravel::Result<Redirect> {
    edit(&user, id, form).await
}

async fn edit(user: &UserRh, id: i64, form: IndicationInput) -> laravel::Result<Redirect> {
    if !can_manage_committee(user).await? {
        laravel::abort!(403);
    }
    let actor = user.id as i32;
    let row = db::query!(
        r#"UPDATE disciplinary_indications SET name = {form.name}, description = {form.description},
        default_points = {form.points}, tolerance_type = {form.tolerance},
        is_active = CASE WHEN {form.active} THEN 1 ELSE 0 END, updated_by = {actor}
        WHERE id = {id} RETURNING id"#
    )
    .select_one()
    .await?;
    if row.is_none() {
        laravel::abort!(404);
    }
    Ok(Redirect::to("/dashboard/disciplinary-indications").with("status", "Poin pelanggaran berhasil diperbarui."))
}

pub async fn destroy(Authenticated(user): Authenticated<UserRh>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    remove(&user, id).await
}

pub(super) async fn remove(user: &UserRh, id: i64) -> laravel::Result<Redirect> {
    if !can_manage_committee(user).await? {
        laravel::abort!(403);
    }
    let row = db::transaction(async |tx| {
        let indication = db::query!(tx, "SELECT id FROM disciplinary_indications WHERE id={id} FOR UPDATE")
            .select_one()
            .await?;
        if indication.is_none() {
            return Ok(None);
        }
        let used = db::query!(
            tx,
            "SELECT id FROM disciplinary_case_items WHERE indication_id={id} LIMIT 1"
        )
        .select_one()
        .await?;
        if used.is_some() {
            return Ok(Some(false));
        }
        db::query!(tx, "DELETE FROM disciplinary_indications WHERE id={id}")
            .statement()
            .await?;
        Ok(Some(true))
    })
    .await?;
    if row.is_none() {
        laravel::abort!(404);
    }
    if row == Some(false) {
        invalid!(id => "Indikasi tidak bisa dihapus karena sudah dipakai pada kasus pelanggaran.");
    }
    Ok(Redirect::to("/dashboard/disciplinary-indications").with("status", "Poin pelanggaran berhasil dihapus."))
}

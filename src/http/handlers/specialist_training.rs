use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Redirect, Valid};
use laravel::validation::invalid;
use serde::Serialize;

use crate::models::UserRh;

#[laravel::input]
#[validate(authenticated)]
pub struct TrainingInput {
    #[validate(required, min_value(1))]
    pub(super) user_id: i32,
    #[validate(required, max_length(255))]
    pub(super) training_name: String,
    #[validate(max_length(255))]
    pub(super) provider_name: Option<String>,
    #[validate(required, max_length(100))]
    pub(super) category: String,
    #[validate(max_length(100))]
    pub(super) certificate_number: Option<String>,
    #[validate(required, date)]
    pub(super) start_date: String,
    #[validate(date)]
    pub(super) end_date: Option<String>,
    #[validate(required, one_of("planned", "ongoing", "completed", "expired"))]
    pub(super) status: String,
    #[validate(max_length(4000))]
    pub(super) notes: Option<String>,
}

#[derive(Serialize)]
struct Training {
    code: String,
    user_name: String,
    position: Option<String>,
    training_name: String,
    provider_name: Option<String>,
    category: String,
    certificate_number: Option<String>,
    start_date: String,
    end_date: Option<String>,
    status: String,
    notes: Option<String>,
}

#[derive(Serialize)]
struct Medic {
    id: i32,
    name: String,
    position: Option<String>,
}

pub(super) async fn can_access_training(user: &UserRh) -> laravel::Result<bool> {
    if user.is_programmer_roxwood() {
        return Ok(true);
    }
    let id = user.id as i32;
    let division = db::query!("SELECT division FROM user_rh WHERE id={id}")
        .select_one()
        .await?
        .and_then(|r| r.try_get::<Option<String>>("division").ok().flatten())
        .unwrap_or_default();
    let division = crate::http::middleware::normalize_division(&division);
    Ok(crate::http::middleware::can_access(&division, "medical affair"))
}

pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    if !can_access_training(&user).await? {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".to_owned());
    let rows = db::query!(
        r#"WITH trainings AS (
          SELECT training_code, user_name AS full_name, position, training_name, provider_name,
                 category, certificate_number, start_date, end_date, status, notes
          FROM specialist_training_source_snapshots WHERE LOWER(unit_code)=LOWER({unit})
          UNION ALL
          SELECT t.training_code, u.full_name, u.position, t.training_name, t.provider_name,
                 t.category, t.certificate_number, t.start_date, t.end_date, t.status, t.notes
          FROM specialist_training_records t JOIN user_rh u ON u.id=t.user_id
          WHERE LOWER(COALESCE(u.unit_code,'roxwood'))=LOWER({unit}) AND t.origin='rust'
            AND NOT EXISTS (SELECT 1 FROM specialist_training_source_snapshots s
                            WHERE s.training_code=t.training_code)
        )
        SELECT training_code,full_name,position,training_name,provider_name,category,certificate_number,
               start_date::text AS start_date,end_date::text AS end_date,status,notes
        FROM trainings ORDER BY start_date DESC,training_code DESC"#
    )
    .select()
    .await?;
    let trainings = rows
        .into_iter()
        .map(|r| -> laravel::Result<Training> {
            Ok(Training {
                code: r.try_get("training_code")?,
                user_name: r.try_get("full_name")?,
                position: r.try_get("position")?,
                training_name: r.try_get("training_name")?,
                provider_name: r.try_get("provider_name")?,
                category: r.try_get("category")?,
                certificate_number: r.try_get("certificate_number")?,
                start_date: r.try_get("start_date")?,
                end_date: r.try_get("end_date")?,
                status: r.try_get("status")?,
                notes: r.try_get("notes")?,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;
    let can_manage = true;
    let mut medics = Vec::new();
    if can_manage {
        let rows = db::query!(
            r#"SELECT id, full_name, position FROM user_rh
            WHERE is_active = 1 AND LOWER(COALESCE(unit_code, 'roxwood')) = LOWER({unit})
            ORDER BY full_name"#
        )
        .select()
        .await?;
        medics = rows
            .into_iter()
            .map(|r| -> laravel::Result<Medic> {
                Ok(Medic {
                    id: r.try_get("id")?,
                    name: r.try_get("full_name")?,
                    position: r.try_get("position")?,
                })
            })
            .collect::<laravel::Result<Vec<_>>>()?;
    }
    Ok(inertia::render(
        "SpecialistTraining",
        props! { trainings, medics, can_manage },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<TrainingInput>,
) -> laravel::Result<Redirect> {
    if !can_access_training(&user).await? {
        laravel::abort!(403);
    }
    if form.end_date.as_ref().is_some_and(|end| end < &form.start_date) {
        invalid!(end_date => "Tanggal selesai harus sama atau setelah tanggal mulai.");
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".to_owned());
    let target = db::query!(
        r#"SELECT id FROM user_rh WHERE id = {form.user_id} AND is_active = 1
        AND LOWER(COALESCE(unit_code, 'roxwood')) = LOWER({unit})"#
    )
    .select_one()
    .await?;
    if target.is_none() {
        invalid!(user_id => "Tenaga medis tidak ditemukan pada unit ini.");
    }
    let actor = user.id as i32;
    db::query!(
        r#"INSERT INTO specialist_training_records
        (training_code, user_id, training_name, provider_name, category, certificate_number,
         start_date, end_date, status, notes, created_by, created_at, updated_at)
        VALUES ('STR-' || TO_CHAR(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta', 'YYYYMMDD-HH24MISS') ||
          '-' || UPPER(SUBSTRING(REPLACE(gen_random_uuid()::text, '-', ''), 1, 8)),
          {form.user_id}, {form.training_name}, {form.provider_name}, {form.category}, {form.certificate_number},
          {form.start_date}::date, {form.end_date}::date, {form.status}, {form.notes}, {actor},
          CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta', CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')"#
    )
    .statement()
    .await?;
    Ok(Redirect::to("/dashboard/specialist-training").with("status", "Pelatihan berhasil disimpan."))
}

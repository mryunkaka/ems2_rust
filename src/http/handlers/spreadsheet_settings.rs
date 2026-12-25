use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Redirect, Valid};
use laravel::validation::invalid;

use crate::models::UserRh;

fn allowed(user: &UserRh) -> bool {
    let name = user.full_name.trim().to_lowercase();
    let name = name
        .strip_prefix("dr. ")
        .or_else(|| name.strip_prefix("dr "))
        .unwrap_or(&name);
    name.split_whitespace().collect::<Vec<_>>().join(" ") == "programmer roxwood"
}

#[laravel::input]
#[validate(authenticated)]
pub struct SettingsInput {
    #[validate(required, max_length(200))]
    spreadsheet_id: String,
    #[validate(required, max_length(30))]
    sheet_gid: String,
}
pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    if !allowed(&user) {
        laravel::abort!(403);
    }
    let row = db::query!("SELECT spreadsheet_id,sheet_gid FROM spreadsheet_settings WHERE id=1")
        .select_one()
        .await?;
    let (spreadsheet_id, sheet_gid) = if let Some(row) = row {
        (
            row.try_get::<String>("spreadsheet_id")?,
            row.try_get::<String>("sheet_gid")?,
        )
    } else {
        (String::new(), String::new())
    };
    Ok(inertia::render(
        "SpreadsheetSettings",
        props! { spreadsheet_id,sheet_gid },
    ))
}
pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<SettingsInput>,
) -> laravel::Result<Redirect> {
    if !allowed(&user) {
        laravel::abort!(403);
    }
    let sheet = form.spreadsheet_id.trim();
    let gid = form.sheet_gid.trim();
    if !sheet.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        || !gid.chars().all(|c| c.is_ascii_digit())
        || sheet.is_empty()
        || gid.is_empty()
    {
        invalid!(spreadsheet_id => "Spreadsheet ID atau GID tidak valid.");
    }
    let actor = user.id as i32;
    db::query!(
        r#"INSERT INTO spreadsheet_settings (id,spreadsheet_id,sheet_gid,updated_by,updated_at)
      VALUES (1,{sheet},{gid},{actor},CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')
      ON CONFLICT (id) DO UPDATE SET spreadsheet_id=EXCLUDED.spreadsheet_id,sheet_gid=EXCLUDED.sheet_gid,
      updated_by=EXCLUDED.updated_by,updated_at=EXCLUDED.updated_at"#
    )
    .statement()
    .await?;
    Ok(Redirect::to("/dashboard/spreadsheet-settings").with("status", "Konfigurasi spreadsheet berhasil disimpan."))
}

pub async fn synchronize(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Redirect> {
    if !allowed(&user) {
        laravel::abort!(403);
    }
    let message = crate::console::sync_spreadsheet::import_spreadsheet(true).await?;
    Ok(Redirect::to("/dashboard/spreadsheet-settings").with("status", message))
}

pub async fn legacy_sync(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Redirect> {
    if !allowed(&user) {
        laravel::abort!(403);
    }
    Ok(Redirect::to("/dashboard/spreadsheet-settings"))
}

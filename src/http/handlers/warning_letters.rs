use laravel::auth::Authenticated;
use laravel::db;
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{OrAbort, Params, Redirect, Valid};
use laravel::storage::{self, FileResponse};
use laravel::validation::invalid;
use serde::Serialize;

use crate::http::handlers::{disciplinary_cases::can_manage_committee, events::validate_date};
use crate::models::UserRh;

#[derive(Serialize)]
struct CaseChoice {
    id: i64,
    label: String,
}
#[derive(Serialize)]
struct Attachment {
    id: i64,
    name: String,
    available: bool,
}
#[derive(Serialize)]
struct Letter {
    id: i64,
    code: String,
    case_id: i64,
    name: String,
    kind: String,
    issued: String,
    effective: Option<String>,
    title: String,
    notes: Option<String>,
    attachments: Vec<Attachment>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LetterInput {
    #[validate(min_value(1))]
    pub(super) case_id: i64,
    #[validate(
        required,
        one_of(
            "verbal_warning",
            "written_warning_1",
            "written_warning_2",
            "final_warning",
            "termination_review"
        )
    )]
    pub(super) kind: String,
    #[validate(required)]
    pub(super) issued: String,
    pub(super) effective: Option<String>,
    #[validate(required, max_length(200))]
    pub(super) title: String,
    #[validate(max_length(10000))]
    pub(super) notes: Option<String>,
    #[validate(max_items(10), mimes("pdf", "jpg", "jpeg", "png", "webp"), max_kilobytes(8192))]
    pub(super) attachments: Option<Vec<UploadedFile>>,
}

pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    if !can_manage_committee(&user).await? {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let cases = db::query!(
        r#"SELECT c.id,c.case_code,c.case_name,u.full_name FROM disciplinary_cases c
        JOIN user_rh u ON u.id = c.subject_user_id WHERE LOWER(COALESCE(u.unit_code,'roxwood')) = LOWER({unit})
        ORDER BY c.case_date DESC"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<CaseChoice> {
        let id = r.try_get("id")?;
        let code: String = r.try_get("case_code")?;
        let name: String = r.try_get("full_name")?;
        let case: String = r.try_get("case_name")?;
        Ok(CaseChoice {
            id,
            label: format!("{code} · {name} · {case}"),
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let mut letters = db::query!(
        r#"SELECT l.*,u.full_name,l.issued_date::text AS issued,
        l.effective_date::text AS effective FROM disciplinary_warning_letters l
        JOIN user_rh u ON u.id = l.subject_user_id WHERE LOWER(COALESCE(u.unit_code,'roxwood')) = LOWER({unit})
        ORDER BY l.issued_date DESC,l.id DESC"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<Letter> {
        Ok(Letter {
            id: r.try_get("id")?,
            code: r.try_get("letter_code")?,
            case_id: r.try_get("case_id")?,
            name: r.try_get("full_name")?,
            kind: r.try_get("letter_type")?,
            issued: r.try_get("issued")?,
            effective: r.try_get("effective")?,
            title: r.try_get("title")?,
            notes: r.try_get("body_notes")?,
            attachments: Vec::new(),
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let files = db::query!(
        r#"SELECT a.id,a.warning_letter_id,a.file_name,a.file_path FROM disciplinary_warning_letter_attachments a
        JOIN disciplinary_warning_letters l ON l.id = a.warning_letter_id JOIN user_rh u ON u.id = l.subject_user_id
        WHERE LOWER(COALESCE(u.unit_code,'roxwood')) = LOWER({unit}) ORDER BY a.id"#
    )
    .select()
    .await?;
    for file in files {
        let letter_id: i64 = file.try_get("warning_letter_id")?;
        let path: String = file.try_get("file_path")?;
        if let Some(letter) = letters.iter_mut().find(|l| l.id == letter_id) {
            letter.attachments.push(Attachment {
                id: file.try_get("id")?,
                name: file.try_get("file_name")?,
                available: (path.starts_with("disciplinary-letters/")
                    || path.starts_with("storage/disciplinary/warning_letters/"))
                    && !path.contains(".."),
            });
        }
    }
    Ok(inertia::render("WarningLetters", props! { cases, letters }))
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LetterInput>,
) -> laravel::Result<Redirect> {
    save(&user, None, form).await
}

pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i64>,
    Valid(form): Valid<LetterInput>,
) -> laravel::Result<Redirect> {
    save(&user, Some(id), form).await
}

pub(super) async fn save(user: &UserRh, id: Option<i64>, form: LetterInput) -> laravel::Result<Redirect> {
    if !can_manage_committee(user).await? {
        laravel::abort!(403);
    }
    validate_date(&form.issued)?;
    if let Some(date) = &form.effective {
        validate_date(date)?;
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let actor = user.id as i32;
    let letter = db::transaction(async |tx| {
        let case = db::query!(
            tx,
            r#"SELECT c.subject_user_id FROM disciplinary_cases c JOIN user_rh u ON u.id = c.subject_user_id
            WHERE c.id = {form.case_id} AND LOWER(COALESCE(u.unit_code,'roxwood')) = LOWER({unit}) FOR UPDATE OF c"#
        )
        .select_one()
        .await?;
        let Some(case) = case else {
            return Ok(None);
        };
        let subject: i32 = case.try_get("subject_user_id")?;
        let old_case = if let Some(id) = id {
            let existing = db::query!(
                tx,
                r#"SELECT l.case_id FROM disciplinary_warning_letters l
                JOIN user_rh u ON u.id = l.subject_user_id WHERE l.id = {id}
                AND LOWER(COALESCE(u.unit_code,'roxwood')) = LOWER({unit}) FOR UPDATE OF l"#
            )
            .select_one()
            .await?;
            let Some(existing) = existing else {
                return Ok(None);
            };
            Some(existing.try_get::<i64>("case_id")?)
        } else {
            None
        };
        let row = if let Some(id) = id {
            db::query!(
                tx,
                r#"UPDATE disciplinary_warning_letters l SET case_id = {form.case_id}, subject_user_id = {subject},
                letter_type = {form.kind}, issued_date = {form.issued}::date, effective_date = {form.effective}::date,
                title = {form.title}, body_notes = {form.notes}
                WHERE l.id = {id} AND EXISTS (SELECT 1 FROM user_rh u WHERE u.id = l.subject_user_id
                  AND LOWER(COALESCE(u.unit_code,'roxwood')) = LOWER({unit})) RETURNING id"#
            )
            .select_one()
            .await?
        } else {
            db::query!(
                tx,
                r#"INSERT INTO disciplinary_warning_letters
                (letter_code,case_id,subject_user_id,letter_type,issued_date,effective_date,title,body_notes,created_by)
                VALUES ('SP-' || md5(random()::text || clock_timestamp()::text),{form.case_id},{subject},{form.kind},
                  {form.issued}::date,{form.effective}::date,{form.title},{form.notes},{actor}) RETURNING id"#
            )
            .select_one()
            .await?
        };
        let Some(row) = row else {
            return Ok(None);
        };
        let letter_id: i64 = row.try_get("id")?;
        db::query!(
            tx,
            "UPDATE disciplinary_cases SET letter_status = 'issued' WHERE id = {form.case_id}"
        )
        .statement()
        .await?;
        if let Some(old_case) = old_case.filter(|old| *old != form.case_id) {
            db::query!(
                tx,
                r#"UPDATE disciplinary_cases SET letter_status = CASE WHEN EXISTS
                (SELECT 1 FROM disciplinary_warning_letters WHERE case_id = {old_case}) THEN 'issued'
                WHEN recommended_action IN ('coaching','verbal_warning') THEN 'not_needed' ELSE 'pending' END
                WHERE id = {old_case}"#
            )
            .statement()
            .await?;
        }
        Ok(Some(letter_id))
    })
    .await?;
    let Some(letter) = letter else {
        invalid!(case_id => "Kasus atau surat tidak tersedia untuk unit Anda.");
    };
    for file in form.attachments.unwrap_or_default() {
        let name = file.client_name().chars().take(255).collect::<String>();
        let path = file.store("disciplinary-letters").disk("local").await?;
        db::query!("INSERT INTO disciplinary_warning_letter_attachments (warning_letter_id,file_name,file_path,extraction_status) VALUES ({letter},{name},{path},'pending')")
            .statement().await?;
    }
    Ok(Redirect::to("/dashboard/warning-letters").with("status", "Surat peringatan berhasil disimpan."))
}

pub async fn destroy(Authenticated(user): Authenticated<UserRh>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    remove(&user, id).await
}

pub(super) async fn remove(user: &UserRh, id: i64) -> laravel::Result<Redirect> {
    if !can_manage_committee(user).await? {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let paths = db::transaction(async |tx| {
        let row = db::query!(
            tx,
            r#"SELECT l.case_id FROM disciplinary_warning_letters l JOIN user_rh u ON u.id = l.subject_user_id
            WHERE l.id = {id} AND LOWER(COALESCE(u.unit_code,'roxwood')) = LOWER({unit}) FOR UPDATE OF l"#
        )
        .select_one()
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let case_id: i64 = row.try_get("case_id")?;
        let files = db::query!(
            tx,
            "DELETE FROM disciplinary_warning_letter_attachments WHERE warning_letter_id = {id} RETURNING file_path"
        )
        .select()
        .await?;
        let mut paths = Vec::<String>::new();
        for file in files {
            paths.push(file.try_get("file_path")?);
        }
        db::query!(tx, "DELETE FROM disciplinary_warning_letters WHERE id = {id}")
            .statement()
            .await?;
        db::query!(
            tx,
            r#"UPDATE disciplinary_cases SET letter_status = CASE WHEN EXISTS
            (SELECT 1 FROM disciplinary_warning_letters WHERE case_id = {case_id}) THEN 'issued' WHEN recommended_action IN ('coaching','verbal_warning') THEN 'not_needed' ELSE 'pending' END
            WHERE id = {case_id}"#
        )
        .statement()
        .await?;
        Ok(Some(paths))
    })
    .await?;
    let Some(paths) = paths else {
        laravel::abort!(404);
    };
    for path in paths
        .into_iter()
        .filter(|p| p.starts_with("disciplinary-letters/") && !p.contains(".."))
    {
        storage::disk("local")?.delete(&path).await?;
    }
    Ok(Redirect::to("/dashboard/warning-letters").with("status", "Surat berhasil dihapus."))
}

pub async fn attachment(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i64>,
) -> laravel::Result<FileResponse> {
    if !can_manage_committee(&user).await? {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let row = db::query!(
        r#"SELECT a.file_path FROM disciplinary_warning_letter_attachments a
        JOIN disciplinary_warning_letters l ON l.id = a.warning_letter_id JOIN user_rh u ON u.id = l.subject_user_id
        WHERE a.id = {id} AND LOWER(COALESCE(u.unit_code,'roxwood')) = LOWER({unit})"#
    )
    .select_one()
    .await?
    .or_abort(404)?;
    let path: String = row.try_get("file_path")?;
    let path = Some(path)
        .filter(|p| {
            (p.starts_with("disciplinary-letters/") || p.starts_with("storage/disciplinary/warning_letters/"))
                && !p.contains("..")
        })
        .or_abort(404)?;
    storage::response(&path)
}

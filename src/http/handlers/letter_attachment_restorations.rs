use laravel::OrAbort;
use laravel::auth::Authenticated;
use laravel::db;
use laravel::http::UploadedFile;
use laravel::prelude::{Params, Redirect, Valid};
use laravel::storage;
use laravel::validation::invalid;

use super::{letter_registry, secretary_records};
use crate::models::UserRh;

#[laravel::input]
#[validate(authenticated)]
pub struct Restore {
    #[validate(required, max_kilobytes(8192))]
    file: UploadedFile,
    #[validate(required, max_length(500))]
    reason: String,
}

async fn authorized_path(kind: &str, id: i64, user: &UserRh) -> laravel::Result<String> {
    if matches!(kind, "incoming" | "outgoing" | "minutes") {
        let (division, all) = letter_registry::access(user).await?;
        let row = match kind {
            "incoming" => {
                db::query!(
                    "SELECT incoming_letter_id AS parent,file_path FROM incoming_letter_attachments WHERE id={id}"
                )
                .select_one()
                .await?
            }
            "outgoing" => {
                db::query!(
                    "SELECT outgoing_letter_id AS parent,file_path FROM outgoing_letter_attachments WHERE id={id}"
                )
                .select_one()
                .await?
            }
            _ => {
                db::query!(
                    "SELECT meeting_minutes_id AS parent,file_path FROM meeting_minutes_attachments WHERE id={id}"
                )
                .select_one()
                .await?
            }
        }
        .or_abort(404)?;
        let parent: i64 = row.try_get("parent")?;
        if !letter_registry::editable(kind, parent, user, &division, all).await? {
            laravel::abort!(404);
        }
        return Ok(row.try_get("file_path")?);
    }
    let (division, all) = secretary_records::access(user).await?;
    let row = match kind {
        "files" => db::query!("SELECT a.file_path FROM secretary_file_record_attachments a JOIN secretary_file_records r ON r.id=a.record_id WHERE a.id={id} AND ({all} OR lower(r.owner_division)=lower({division}))").select_one().await?,
        "visits" => db::query!("SELECT a.file_path FROM secretary_visit_agenda_attachments a JOIN secretary_visit_agendas r ON r.id=a.agenda_id WHERE a.id={id} AND ({all} OR lower(r.owner_division)=lower({division}))").select_one().await?,
        "coordination" => db::query!("SELECT a.file_path FROM secretary_internal_coordination_attachments a JOIN secretary_internal_coordinations r ON r.id=a.coordination_id WHERE a.id={id} AND ({all} OR lower(r.owner_division)=lower({division}))").select_one().await?,
        "confidential" => db::query!("SELECT a.file_path FROM secretary_confidential_letter_attachments a JOIN secretary_confidential_letters r ON r.id=a.letter_id WHERE a.id={id} AND ({all} OR lower(r.owner_division)=lower({division}))").select_one().await?,
        _ => { laravel::abort!(404); }
    }.or_abort(404)?;
    Ok(row.try_get("file_path")?)
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Params((kind, id)): Params<(String, i64)>,
    Valid(form): Valid<Restore>,
) -> laravel::Result<Redirect> {
    if !matches!(user.role.as_str(), "Director" | "Vice Director") {
        laravel::abort!(403);
    }
    let old = authorized_path(&kind, id, &user).await?;
    if !old.starts_with("storage/") || old.contains("..") || old.contains('\\') {
        invalid!(file => "Lampiran ini sudah tersedia atau referensinya tidak valid.");
    }
    let reason = form.reason.trim();
    if reason.is_empty() {
        invalid!(reason => "Keterangan pemulihan wajib diisi.");
    }
    let name = form.file.client_name();
    let ext = name.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
    let bytes = form
        .file
        .bytes()
        .await
        .map_err(|_| laravel::Error::msg("Upload gagal"))?;
    let valid = match ext.as_str() {
        "pdf" => bytes.starts_with(b"%PDF-"),
        "jpg" | "jpeg" => bytes.starts_with(&[0xff, 0xd8, 0xff]),
        "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "webp" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
        "docx" | "xlsx" => bytes.starts_with(b"PK\x03\x04"),
        "txt" => !bytes.contains(&0) && std::str::from_utf8(&bytes).is_ok(),
        _ => false,
    };
    if !valid || bytes.len() > 8 * 1024 * 1024 {
        invalid!(file => "Format atau ukuran lampiran tidak valid.");
    }
    let token = db::query!("SELECT replace(gen_random_uuid()::text,'-','') AS token")
        .select_one()
        .await?
        .unwrap()
        .try_get::<String>("token")?;
    let directory = if matches!(kind.as_str(), "incoming" | "outgoing" | "minutes") {
        "letter-registry"
    } else {
        "secretary-attachments"
    };
    let path = format!("{directory}/{token}.{ext}");
    let disk = storage::disk("local")?;
    disk.put(&path, bytes.as_slice()).await?;
    let result = db::transaction(async |tx| {
        let updated = match kind.as_str() {
            "incoming" => db::query!(tx, "UPDATE incoming_letter_attachments SET file_path={path} WHERE id={id} AND file_path={old} RETURNING id").select_one().await?,
            "outgoing" => db::query!(tx, "UPDATE outgoing_letter_attachments SET file_path={path} WHERE id={id} AND file_path={old} RETURNING id").select_one().await?,
            "minutes" => db::query!(tx, "UPDATE meeting_minutes_attachments SET file_path={path} WHERE id={id} AND file_path={old} RETURNING id").select_one().await?,
            "files" => db::query!(tx, "UPDATE secretary_file_record_attachments SET file_path={path} WHERE id={id} AND file_path={old} RETURNING id").select_one().await?,
            "visits" => db::query!(tx, "UPDATE secretary_visit_agenda_attachments SET file_path={path} WHERE id={id} AND file_path={old} RETURNING id").select_one().await?,
            "coordination" => db::query!(tx, "UPDATE secretary_internal_coordination_attachments SET file_path={path} WHERE id={id} AND file_path={old} RETURNING id").select_one().await?,
            "confidential" => db::query!(tx, "UPDATE secretary_confidential_letter_attachments SET file_path={path} WHERE id={id} AND file_path={old} RETURNING id").select_one().await?,
            _ => { laravel::abort!(404); }
        };
        if updated.is_none() {
            invalid!(file => "Referensi lampiran telah berubah. Muat ulang halaman.");
        }
        let actor = user.id;
        db::query!(tx, "INSERT INTO letter_attachment_restorations (kind,attachment_id,original_path,restored_path,reason,restored_by) VALUES ({kind},{id},{old},{path},{reason},{actor})")
            .statement().await?;
        Ok(())
    }).await;
    if let Err(error) = result {
        let _ = disk.delete(&path).await;
        return Err(error);
    }
    let destination = if matches!(kind.as_str(), "incoming" | "outgoing" | "minutes") {
        "/dashboard/letter-registry".to_owned()
    } else {
        format!("/dashboard/secretary/{kind}")
    };
    Ok(Redirect::to(&destination).with("status", "Lampiran berhasil dipulihkan."))
}

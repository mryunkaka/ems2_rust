use laravel::auth::Auth;
use laravel::prelude::*;
use serde::Serialize;
use serde_json::Value;

use crate::models::User;

const PROFILE_DOCUMENT_FIELDS: &[(&str, &str)] = &[
    ("file_ktp", "KTP"),
    ("file_sim", "SIM"),
    ("file_kta", "KTA"),
    ("file_skb", "SKB"),
    ("file_kontrak_kerja", "Kontrak kerja"),
    ("sertifikat_heli", "Sertifikat Heli"),
    ("sertifikat_operasi", "Sertifikat Operasi"),
    ("sertifikat_pelatihan", "Sertifikat Pelatihan"),
    ("file_visum", "File Visum"),
    ("sertifikat_operasi_plastik", "Sertifikat Operasi Plastik"),
    ("sertifikat_operasi_kecil", "Sertifikat Operasi Kecil"),
    ("sertifikat_operasi_besar", "Sertifikat Operasi Besar"),
    ("sertifikat_class_co_asst", "Sertifikat Class Co. Asst"),
    ("sertifikat_class_paramedic", "Sertifikat Class Paramedic"),
];

#[laravel::query]
pub struct ProfileDocumentQuery {
    field: Option<String>,
    document_index: Option<usize>,
    download: Option<String>,
}

pub async fn page(auth: Auth<User>, session: Session) -> laravel::Result<Response> {
    if auth.user().await?.is_none() {
        return Ok(Redirect::to("/login").into_response());
    }
    Ok(crate::http::handlers::frontend::shell(session.get("error"), session.get("success"), None).into_response())
}

#[derive(laravel::db::FromRow)]
struct UserDocuments {
    file_ktp: Option<String>,
    file_sim: Option<String>,
    file_kta: Option<String>,
    file_skb: Option<String>,
    file_kontrak_kerja: Option<String>,
    sertifikat_heli: Option<String>,
    sertifikat_operasi: Option<String>,
    sertifikat_pelatihan: Option<String>,
    file_visum: Option<String>,
    sertifikat_operasi_plastik: Option<String>,
    sertifikat_operasi_kecil: Option<String>,
    sertifikat_operasi_besar: Option<String>,
    sertifikat_class_co_asst: Option<String>,
    sertifikat_class_paramedic: Option<String>,
    dokumen_lainnya: Option<String>,
}

#[derive(Serialize)]
struct ProfileDocument {
    field: String,
    label: String,
    file_name: String,
    preview_url: String,
    download_url: String,
}

pub async fn index(auth: Auth<User>) -> laravel::Result<Response> {
    let Some(user) = auth.user().await? else {
        return Ok(Redirect::to("/login").into_response());
    };
    let Some(documents) = find_user_documents(user.id).await? else {
        return Ok(Json(serde_json::json!({"documents": []}))
            .into_response()
            .with_header("cache-control", "no-store"));
    };

    let mut files = Vec::new();
    for (field, label) in PROFILE_DOCUMENT_FIELDS {
        if let Some(path) = document_path(&documents, field).filter(|path| valid_document_path(path)) {
            files.push(profile_document(field, label, path, None));
        }
    }
    for (index, (label, path)) in additional_documents(documents.dokumen_lainnya.as_deref())
        .into_iter()
        .enumerate()
    {
        if valid_document_path(&path) {
            files.push(profile_document("dokumen_lainnya", &label, &path, Some(index)));
        }
    }

    Ok(Json(serde_json::json!({"documents": files}))
        .into_response()
        .with_header("cache-control", "no-store, no-cache, must-revalidate"))
}

pub async fn show(auth: Auth<User>, Query(query): Query<ProfileDocumentQuery>) -> laravel::Result<Response> {
    let Some(user) = auth.user().await? else {
        return Ok(Redirect::to("/login").into_response());
    };
    let Some(field) = query.field.as_deref() else {
        return Ok(laravel::abort(404)
            .into_response()
            .with_header("cache-control", "no-store"));
    };
    let Some(documents) = find_user_documents(user.id).await? else {
        return Ok(laravel::abort(404)
            .into_response()
            .with_header("cache-control", "no-store"));
    };
    let path = if field == "dokumen_lainnya" {
        query.document_index.and_then(|index| {
            additional_documents(documents.dokumen_lainnya.as_deref())
                .get(index)
                .map(|item| item.1.clone())
        })
    } else {
        document_path(&documents, field).map(ToOwned::to_owned)
    };
    let Some(path) = path.filter(|path| valid_document_path(path)) else {
        return Ok(laravel::abort(404)
            .into_response()
            .with_header("cache-control", "no-store"));
    };
    let Some(relative_path) = path.strip_prefix("storage/") else {
        return Ok(laravel::abort(404)
            .into_response()
            .with_header("cache-control", "no-store"));
    };
    let content_type = match document_extension(&path).as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        _ => {
            return Ok(laravel::abort(404)
                .into_response()
                .with_header("cache-control", "no-store"));
        }
    };
    let disk = laravel::storage::disk("local")?;
    let file = if query.download.as_deref() == Some("1") {
        disk.download(relative_path)?
    } else {
        disk.response(relative_path)?
    };
    Ok(file
        .content_type(content_type)
        .into_response()
        .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
        .with_header("pragma", "no-cache"))
}

async fn find_user_documents(user_id: i64) -> laravel::Result<Option<UserDocuments>> {
    laravel::db::query!(
        "SELECT file_ktp, file_sim, file_kta, file_skb, file_kontrak_kerja, sertifikat_heli, sertifikat_operasi, sertifikat_pelatihan, file_visum, sertifikat_operasi_plastik, sertifikat_operasi_kecil, sertifikat_operasi_besar, sertifikat_class_co_asst, sertifikat_class_paramedic, dokumen_lainnya FROM user_rh WHERE id = {user_id} LIMIT 1"
    )
    .select_one_as::<UserDocuments>()
    .await
}

fn document_path<'a>(documents: &'a UserDocuments, field: &str) -> Option<&'a str> {
    match field {
        "file_ktp" => documents.file_ktp.as_deref(),
        "file_sim" => documents.file_sim.as_deref(),
        "file_kta" => documents.file_kta.as_deref(),
        "file_skb" => documents.file_skb.as_deref(),
        "file_kontrak_kerja" => documents.file_kontrak_kerja.as_deref(),
        "sertifikat_heli" => documents.sertifikat_heli.as_deref(),
        "sertifikat_operasi" => documents.sertifikat_operasi.as_deref(),
        "sertifikat_pelatihan" => documents.sertifikat_pelatihan.as_deref(),
        "file_visum" => documents.file_visum.as_deref(),
        "sertifikat_operasi_plastik" => documents.sertifikat_operasi_plastik.as_deref(),
        "sertifikat_operasi_kecil" => documents.sertifikat_operasi_kecil.as_deref(),
        "sertifikat_operasi_besar" => documents.sertifikat_operasi_besar.as_deref(),
        "sertifikat_class_co_asst" => documents.sertifikat_class_co_asst.as_deref(),
        "sertifikat_class_paramedic" => documents.sertifikat_class_paramedic.as_deref(),
        _ => None,
    }
}

fn profile_document(field: &str, label: &str, path: &str, document_index: Option<usize>) -> ProfileDocument {
    let query = match document_index {
        Some(index) => format!("field={field}&document_index={index}"),
        None => format!("field={field}"),
    };
    let url = format!("/actions/profile-documents?{query}");
    ProfileDocument {
        field: field.to_owned(),
        label: label.to_owned(),
        file_name: path.rsplit('/').next().unwrap_or("Dokumen").to_owned(),
        preview_url: url.clone(),
        download_url: format!("{url}&download=1"),
    }
}

pub(crate) fn valid_document_path(path: &str) -> bool {
    let Some(relative) = path.strip_prefix("storage/user_docs/") else {
        return false;
    };
    let parts: Vec<_> = relative.split('/').collect();
    parts.len() >= 2
        && relative
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.' | '/'))
        && parts
            .iter()
            .all(|part| !part.is_empty() && *part != "." && *part != "..")
        && matches!(document_extension(path).as_str(), "png" | "jpg" | "jpeg")
}

pub(crate) fn document_extension(path: &str) -> String {
    path.rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default()
}

fn additional_documents(raw: Option<&str>) -> Vec<(String, String)> {
    let Some(raw) = raw.map(str::trim).filter(|raw| !raw.is_empty()) else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<Value>(raw) else {
        return vec![("File lainnya".to_owned(), raw.to_owned())];
    };
    let items = value
        .get("items")
        .and_then(Value::as_array)
        .or_else(|| value.as_array());
    let Some(items) = items else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let path = item.get("path")?.as_str()?.trim();
            if path.is_empty() {
                return None;
            }
            let label = item
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .unwrap_or("File lainnya");
            Some((label.to_owned(), path.to_owned()))
        })
        .collect()
}

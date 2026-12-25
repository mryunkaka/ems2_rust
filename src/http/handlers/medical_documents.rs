use laravel::OrAbort;
use laravel::auth::Authenticated;
use laravel::db;
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{Params, Redirect, Valid};
use laravel::storage;
use laravel::validation::invalid;
use serde::Serialize;

use crate::http::middleware::normalize_role;
use crate::models::UserRh;

fn can_manage(user: &UserRh) -> bool {
    let role = normalize_role(&user.role);
    !role.is_empty() && role != "staff"
}

#[laravel::input]
#[validate(authenticated)]
pub struct MedicalDocumentUpload {
    #[serde(alias = "medic_user_id")]
    #[validate(required, min_value(1))]
    medic: i32,
    #[validate(mimes("jpg", "jpeg", "png"), max_kilobytes(4096))]
    file_ktp: Option<UploadedFile>,
    #[validate(mimes("jpg", "jpeg", "png"), max_kilobytes(4096))]
    file_skb: Option<UploadedFile>,
    #[validate(mimes("jpg", "jpeg", "png"), max_kilobytes(4096))]
    file_sim: Option<UploadedFile>,
    #[validate(mimes("jpg", "jpeg", "png"), max_kilobytes(4096))]
    file_kta: Option<UploadedFile>,
    #[validate(mimes("jpg", "jpeg", "png"), max_kilobytes(4096))]
    sertifikat_heli: Option<UploadedFile>,
    #[validate(mimes("jpg", "jpeg", "png"), max_kilobytes(4096))]
    sertifikat_operasi: Option<UploadedFile>,
    #[serde(default, alias = "academy_doc_name")]
    #[validate(max_items(10))]
    other_doc_names: Vec<String>,
    #[serde(default, alias = "academy_doc_file")]
    #[validate(max_items(10), mimes("jpg", "jpeg", "png"), max_kilobytes(4096))]
    other_doc_files: Vec<UploadedFile>,
}

#[derive(Serialize)]
struct Medic {
    id: i32,
    name: String,
    position: Option<String>,
    batch: Option<i32>,
    citizen_id: Option<String>,
    role: Option<String>,
    division: Option<String>,
    documents: Vec<Preview>,
}

#[derive(Serialize)]
struct Preview {
    key: String,
    label: String,
}

pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    if !can_manage(&user) {
        laravel::abort!(403);
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let medics = db::query!(r#"SELECT id,full_name,position,batch,citizen_id,role,division,
        nullif(btrim(file_ktp),'') IS NOT NULL AS ktp, nullif(btrim(file_skb),'') IS NOT NULL AS skb,
        nullif(btrim(file_sim),'') IS NOT NULL AS sim, nullif(btrim(file_kta),'') IS NOT NULL AS kta,
        nullif(btrim(sertifikat_heli),'') IS NOT NULL AS heli, nullif(btrim(sertifikat_operasi),'') IS NOT NULL AS operasi,
        dokumen_lainnya
        FROM user_rh WHERE is_active = 1 AND lower(coalesce(unit_code,'roxwood')) = lower({unit})
        ORDER BY lower(full_name),id"#).select().await?.into_iter()
        .map(|r| -> laravel::Result<Medic> {
            let mut documents = Vec::new();
            for (column,label) in [("ktp","KTP"),("skb","SKB"),("sim","SIM"),("kta","KTA"),("heli","Heli"),("operasi","Operasi")] {
                if r.try_get::<bool>(column)? { let key = match column {
                    "heli" => "sertifikat_heli".to_owned(),
                    "operasi" => "sertifikat_operasi".to_owned(),
                    _ => format!("file_{column}"),
                };
                documents.push(Preview { key, label: label.to_owned() }); }
            }
            let other: Option<String> = r.try_get("dokumen_lainnya")?;
            documents.extend(super::user_management::other_documents(other.as_deref()).into_iter().map(|doc| Preview { key: format!("other:{}", doc.id), label: doc.label }));
            Ok(Medic { role:r.try_get("role")?, division:r.try_get("division")?, id:r.try_get("id")?, name:r.try_get("full_name")?, position:r.try_get("position")?,
                batch:r.try_get("batch")?, citizen_id:r.try_get("citizen_id")?, documents })
        }).collect::<laravel::Result<Vec<_>>>()?;
    let rows = db::query!("SELECT dokumen_lainnya FROM user_rh WHERE lower(coalesce(unit_code,'roxwood'))=lower({unit}) AND nullif(btrim(dokumen_lainnya),'') IS NOT NULL")
        .select().await?;
    let mut suggestions = std::collections::BTreeMap::new();
    for row in rows {
        let raw: Option<String> = row.try_get("dokumen_lainnya")?;
        for doc in super::user_management::other_documents(raw.as_deref()) {
            if doc.label != "File Lainnya" {
                suggestions.entry(doc.label.to_lowercase()).or_insert(doc.label);
            }
        }
    }
    let suggestions: Vec<String> = suggestions.into_values().collect();
    Ok(inertia::render("MedicalDocuments", props! { medics, suggestions }))
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<MedicalDocumentUpload>,
) -> laravel::Result<Redirect> {
    if !can_manage(&user) {
        laravel::abort!(403);
    }
    if form.other_doc_names.len() != form.other_doc_files.len()
        || form
            .other_doc_names
            .iter()
            .any(|n| n.trim().is_empty() || n.len() > 100)
    {
        invalid!(other_doc_names => "Setiap file lainnya memerlukan nama dokumen yang valid.");
    }
    if form.file_ktp.is_none()
        && form.file_skb.is_none()
        && form.file_sim.is_none()
        && form.file_kta.is_none()
        && form.sertifikat_heli.is_none()
        && form.sertifikat_operasi.is_none()
        && form.other_doc_files.is_empty()
    {
        invalid!(file_ktp => "Pilih minimal satu dokumen.");
    }
    let unit = user.unit_code.clone().unwrap_or_else(|| "roxwood".into());
    let medic = form.medic;
    let row = db::query!(
        "SELECT id FROM user_rh WHERE id={medic} AND is_active=1 AND lower(coalesce(unit_code,'roxwood'))=lower({unit})"
    )
    .select_one()
    .await?;
    if row.is_none() {
        laravel::abort!(404);
    }
    let has_other_files = !form.other_doc_files.is_empty();
    let mut uploads = Vec::new();
    let mut stored = Vec::new();
    let mut paths: Vec<Option<String>> = Vec::new();
    for file in [
        form.file_ktp,
        form.file_skb,
        form.file_sim,
        form.file_kta,
        form.sertifikat_heli,
        form.sertifikat_operasi,
    ] {
        let path = match file {
            Some(file) => match file.store("managed-medical-documents").disk("local").await {
                Ok(path) => {
                    stored.push(path.clone());
                    Some(path)
                }
                Err(error) => {
                    cleanup(&stored).await;
                    return Err(error);
                }
            },
            None => None,
        };
        paths.push(path);
    }
    for (name, file) in form.other_doc_names.into_iter().zip(form.other_doc_files) {
        let path = match file.store("managed-medical-documents").disk("local").await {
            Ok(path) => path,
            Err(error) => {
                cleanup(&stored).await;
                return Err(error);
            }
        };
        stored.push(path.clone());
        uploads.push((name.split_whitespace().collect::<Vec<_>>().join(" "), path));
    }
    let ktp = &paths[0];
    let skb = &paths[1];
    let sim = &paths[2];
    let kta = &paths[3];
    let heli = &paths[4];
    let operasi = &paths[5];
    let result = db::transaction(async |tx| {
        let row = db::query!(
            tx,
            r#"SELECT dokumen_lainnya FROM user_rh WHERE id={medic} AND is_active=1
          AND lower(coalesce(unit_code,'roxwood'))=lower({unit}) FOR UPDATE"#
        )
        .select_one()
        .await?;
        let Some(row) = row else {
            return Ok(false);
        };
        let existing: Option<String> = row.try_get("dokumen_lainnya")?;
        let other = if has_other_files {
            let mut docs: Vec<serde_json::Value> = super::user_management::other_documents(existing.as_deref())
                .into_iter()
                .map(|doc| serde_json::json!({"id":doc.id,"name":doc.label,"path":doc.path}))
                .collect();
            for (name, path) in &uploads {
                let matched = docs.iter_mut().find(|doc| {
                    doc["name"].as_str().is_some_and(|n| {
                        n.split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ")
                            .eq_ignore_ascii_case(name)
                    })
                });
                if let Some(doc) = matched {
                    doc["name"] = serde_json::json!(name);
                    doc["path"] = serde_json::json!(path);
                } else {
                    let id = super::user_management::other_documents(Some(path)).remove(0).id;
                    docs.push(serde_json::json!({"id":id,"name":name,"path":path}));
                }
            }
            Some(serde_json::Value::Array(docs).to_string())
        } else {
            existing
        };
        db::query!(
            tx,
            r#"UPDATE user_rh SET file_ktp=coalesce({ktp}::text,file_ktp),
            file_skb=coalesce({skb}::text,file_skb),file_sim=coalesce({sim}::text,file_sim),
            file_kta=coalesce({kta}::text,file_kta),sertifikat_heli=coalesce({heli}::text,sertifikat_heli),
            sertifikat_operasi=coalesce({operasi}::text,sertifikat_operasi),dokumen_lainnya={other},
            documents_verified_at=NULL,documents_verified_by=NULL,documents_verified_hash=NULL
            WHERE id={medic}"#
        )
        .statement()
        .await?;
        Ok(true)
    })
    .await;
    match result {
        Ok(true) => (),
        Ok(false) => {
            cleanup(&stored).await;
            laravel::abort!(404);
        }
        Err(error) => {
            cleanup(&stored).await;
            return Err(error);
        }
    }
    Ok(Redirect::to(format!("/dashboard/medical-documents?medic_id={medic}"))
        .with("status", "Dokumen medis berhasil disimpan."))
}

async fn cleanup(paths: &[String]) {
    if let Ok(disk) = storage::disk("local") {
        for path in paths {
            let _ = disk.delete(path).await;
        }
    }
}

pub async fn preview(
    Authenticated(user): Authenticated<UserRh>,
    Params((id, key)): Params<(i32, String)>,
) -> laravel::Result<storage::FileResponse> {
    if !can_manage(&user) {
        laravel::abort!(403);
    }
    let unit = user.unit_code.as_deref().unwrap_or("roxwood");
    let field = match key.as_str() {
        "file_ktp" | "file_skb" | "file_sim" | "file_kta" | "sertifikat_heli" | "sertifikat_operasi" => key.as_str(),
        other if other.starts_with("other:") => "dokumen_lainnya",
        _ => laravel::abort!(404),
    };
    let row = db::query!("SELECT to_jsonb(u)->>{field} AS value FROM user_rh u WHERE id={id} AND is_active=1 AND lower(coalesce(unit_code,'roxwood'))=lower({unit})")
        .select_one().await?.or_abort(404)?;
    let value: Option<String> = row.try_get("value")?;
    let path = match key.strip_prefix("other:") {
        Some(doc_id) => super::user_management::other_documents(value.as_deref())
            .into_iter()
            .find(|doc| doc.id == doc_id)
            .map(|doc| doc.path),
        None => value,
    }
    .or_abort(404)?;
    let recoveries = super::account_settings::document_recoveries(id as u64).await?;
    let path = super::account_settings::available_document_path(id as u64, &path, &recoveries)
        .await?
        .or_abort(404)?;
    storage::response(&path)
}

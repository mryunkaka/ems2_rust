use laravel::auth::Authenticated;
use laravel::db;
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page};
use laravel::prelude::{Json, OrAbort, Params, Query, Redirect, Session, Valid};
use laravel::storage::{self, FileResponse};
use laravel::validation::invalid;
use laravel::view::Html;
use serde::Serialize;

use super::identity_ocr::compress_identity_image;
use crate::models::UserRh;

#[laravel::input]
#[validate(authenticated)]
pub struct SaveIdentity {
    #[validate(required, max_length(32))]
    citizen_id: String,
    #[validate(required, max_length(100))]
    first_name: String,
    #[validate(max_length(100))]
    last_name: Option<String>,
    dob: Option<String>,
    sex: Option<String>,
    #[validate(max_length(50))]
    nationality: Option<String>,
    #[validate(max_length(1000))]
    change_reason: Option<String>,
    #[validate(required, image, max_kilobytes(8192))]
    image: UploadedFile,
}

#[derive(Serialize)]
pub struct Identity {
    id: i64,
    citizen_id: String,
    first_name: String,
    last_name: String,
    dob: Option<String>,
    sex: Option<String>,
    nationality: Option<String>,
    versions: Vec<Version>,
}

#[derive(Serialize)]
struct Version {
    id: i64,
    created_at: String,
    reason: Option<String>,
}

#[laravel::query]
pub struct IdentityDetailQuery {
    #[validate(min_value(1))]
    id: Option<i64>,
    #[validate(one_of("roxwood", "alta"))]
    unit: Option<String>,
    #[validate(min_value(1))]
    version: Option<i64>,
}

#[derive(Serialize)]
struct IdentityCard {
    id: i64,
    citizen_id: String,
    first_name: String,
    last_name: String,
    dob: Option<String>,
    sex: Option<String>,
    nationality: Option<String>,
    has_image: bool,
    legacy_image_unavailable: bool,
    reason: Option<String>,
    created_at: String,
}

#[derive(Serialize)]
pub struct IdentityDetail {
    active: IdentityCard,
    history: Vec<IdentityCard>,
}

async fn detail_access(user: &UserRh, id: i64, requested: Option<&str>) -> laravel::Result<String> {
    super::consumers::require_access(user).await?;
    let own = user.unit_code.as_deref().filter(|s| !s.is_empty()).unwrap_or("roxwood");
    let unit = requested.unwrap_or(own);
    let user_id = user.id as i32;
    let all: bool = db::query!("SELECT coalesce(can_view_all_units,0)=1 AS all_units FROM user_rh WHERE id={user_id}")
        .select_one()
        .await?
        .or_abort(403)?
        .try_get("all_units")?;
    if !all && !unit.eq_ignore_ascii_case(own) {
        laravel::abort!(403);
    }
    let linked = db::query!("SELECT 1 AS found FROM sales WHERE identity_id={id} AND lower(coalesce(unit_code,'roxwood'))=lower({unit}) LIMIT 1")
        .select_one().await?.is_some();
    if !linked {
        laravel::abort!(404);
    }
    Ok(unit.to_owned())
}

pub async fn detail(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<IdentityDetailQuery>,
) -> laravel::Result<Json<IdentityDetail>> {
    let id = query.id.or_abort(422)?;
    detail_access(&user, id, query.unit.as_deref()).await?;
    let active = db::query!(
        r#"SELECT id,citizen_id,first_name,last_name,dob::text AS dob,sex,nationality,
        (coalesce(image_path,'') LIKE 'identity-scans/%' OR starts_with(coalesce(image_path,''), 'storage/identity/')) AS has_image,
        false AS legacy_image_unavailable,created_at::text AS created_at,
        NULL::text AS change_reason FROM identity_master WHERE id={id}"#
    )
    .select_one()
    .await?
    .or_abort(404)?;
    let history = db::query!(
        r#"SELECT id,citizen_id,first_name,last_name,dob::text AS dob,sex,nationality,
        (coalesce(image_path,'') LIKE 'identity-scans/%' OR starts_with(coalesce(image_path,''), 'storage/identity/')) AS has_image,
        false AS legacy_image_unavailable,created_at::text AS created_at,change_reason
        FROM identity_versions WHERE identity_id={id} ORDER BY created_at DESC,id DESC"#
    )
    .select()
    .await?;
    fn card(row: &laravel::db::AnyRow) -> laravel::Result<IdentityCard> {
        Ok(IdentityCard {
            id: row.try_get("id")?,
            citizen_id: row.try_get("citizen_id")?,
            first_name: row.try_get("first_name")?,
            last_name: row.try_get("last_name")?,
            dob: row.try_get("dob")?,
            sex: row.try_get("sex")?,
            nationality: row.try_get("nationality")?,
            has_image: row.try_get("has_image")?,
            legacy_image_unavailable: row.try_get("legacy_image_unavailable")?,
            reason: row.try_get("change_reason")?,
            created_at: row.try_get("created_at")?,
        })
    }
    Ok(Json(IdentityDetail {
        active: card(&active)?,
        history: history.iter().map(card).collect::<laravel::Result<_>>()?,
    }))
}

pub async fn legacy_detail(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<IdentityDetailQuery>,
) -> laravel::Result<laravel::prelude::Response> {
    use laravel::prelude::IntoResponse;

    let id = query.id.or_abort(422)?;
    let unit = detail_access(&user, id, query.unit.as_deref()).await?;
    let Json(detail) = detail(
        Authenticated(user),
        Query(IdentityDetailQuery {
            id: Some(id),
            unit: Some(unit.clone()),
            version: None,
        }),
    )
    .await?;
    let mut html = String::from("<div class=\"identity-wrapper space-y-6\">");
    html.push_str("<section><h3 class=\"text-lg font-semibold\">Data Aktif</h3>");
    html.push_str(&identity_fragment_card(&detail.active, id, &unit, false));
    html.push_str("</section>");
    if !detail.history.is_empty() {
        html.push_str(&format!("<section><h3 class=\"text-lg font-semibold\">Riwayat Perubahan ({})</h3><div class=\"grid gap-4 md:grid-cols-2\">", detail.history.len()));
        for card in &detail.history {
            html.push_str(&identity_fragment_card(card, id, &unit, true));
        }
        html.push_str("</div></section>");
    }
    html.push_str("</div>");
    Ok(Html::raw(html).into_response().with_header("cache-control", "no-store"))
}

fn identity_fragment_card(card: &IdentityCard, identity_id: i64, unit: &str, history: bool) -> String {
    let escape = |value: &str| html_escape::encode_text(value).into_owned();
    let mut html = String::from("<article class=\"identity-card rounded-xl border p-4 space-y-3\">");
    html.push_str(if history {
        "<strong>Riwayat</strong>"
    } else {
        "<strong>Aktif</strong>"
    });
    if card.has_image {
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        query.append_pair("unit", unit);
        if history {
            query.append_pair("version", &card.id.to_string());
        }
        let src = format!("/dashboard/identity-details/{identity_id}/image?{}", query.finish());
        html.push_str(&format!("<a href=\"{}\" target=\"_blank\" rel=\"noopener\"><img class=\"max-h-52 rounded-lg\" src=\"{}\" alt=\"Foto identitas\"></a>",
            html_escape::encode_double_quoted_attribute(&src), html_escape::encode_double_quoted_attribute(&src)));
    } else if card.legacy_image_unavailable {
        html.push_str("<p>Foto lama belum tersedia di penyimpanan lokal.</p>");
    } else {
        html.push_str("<p>Tidak ada foto</p>");
    }
    let name = format!("{} {}", card.first_name, card.last_name);
    let mut fields = vec![("Nama", name.as_str()), ("NIK", card.citizen_id.as_str())];
    if history {
        fields.push(("Alasan", card.reason.as_deref().unwrap_or("-")));
        fields.push(("Waktu", card.created_at.as_str()));
    } else {
        fields.push(("Lahir", card.dob.as_deref().unwrap_or("-")));
        fields.push(("Kelamin", card.sex.as_deref().unwrap_or("-")));
        fields.push(("Negara", card.nationality.as_deref().unwrap_or("-")));
    }
    for (label, value) in fields {
        html.push_str(&format!(
            "<div><span class=\"text-muted-foreground\">{label}</span> <span>{}</span></div>",
            escape(value)
        ));
    }
    html.push_str("</article>");
    html
}

pub async fn detail_image(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i64>,
    Query(query): Query<IdentityDetailQuery>,
) -> laravel::Result<FileResponse> {
    detail_access(&user, id, query.unit.as_deref()).await?;
    let path = if let Some(version) = query.version {
        db::query!("SELECT image_path FROM identity_versions WHERE id={version} AND identity_id={id}")
            .select_one()
            .await?
    } else {
        db::query!("SELECT image_path FROM identity_master WHERE id={id}")
            .select_one()
            .await?
    }
    .or_abort(404)?
    .try_get::<Option<String>>("image_path")?
    .or_abort(404)?;
    if !safe_scan_path(&path) {
        laravel::abort!(404);
    }
    storage::response(&path)
}

fn safe_scan_path(path: &str) -> bool {
    (path.starts_with("identity-scans/") || path.starts_with("storage/identity/"))
        && !path
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
        && !path.contains('\\')
}

fn scanner_image_url(id: i64, path: Option<&str>) -> Option<String> {
    path.filter(|path| safe_scan_path(path))
        .map(|_| format!("/dashboard/identity-scanner-images/{id}"))
}

pub async fn scanner_image(
    Authenticated(_): Authenticated<UserRh>,
    Params(id): Params<i64>,
) -> laravel::Result<FileResponse> {
    let path = db::query!("SELECT image_path FROM identity_master WHERE id={id}")
        .select_one()
        .await?
        .or_abort(404)?
        .try_get::<Option<String>>("image_path")?
        .or_abort(404)?;
    if !safe_scan_path(&path) {
        laravel::abort!(404);
    }
    storage::response(&path)
}

fn valid_citizen(value: &str) -> bool {
    (6..=32).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_alphanumeric())
}

pub async fn index(Authenticated(_): Authenticated<UserRh>) -> laravel::Result<Page> {
    Ok(inertia::render("IdentityScanner", inertia::props! {}))
}

pub async fn show(
    Authenticated(_): Authenticated<UserRh>,
    Params(citizen): Params<String>,
) -> laravel::Result<Json<Option<Identity>>> {
    let citizen = citizen.trim().to_ascii_uppercase();
    if !valid_citizen(&citizen) {
        laravel::abort!(422);
    }
    let row = db::query!(
        r#"SELECT id,citizen_id,first_name,last_name,dob::text AS dob,sex,nationality
        FROM identity_master WHERE citizen_id={citizen}"#
    )
    .select_one()
    .await?;
    let Some(row) = row else {
        return Ok(Json(None));
    };
    let id: i64 = row.try_get("id")?;
    let versions = db::query!("SELECT id,created_at::text AS created_at,change_reason FROM identity_versions WHERE identity_id={id} ORDER BY id DESC")
        .select().await?.into_iter().map(|v| -> laravel::Result<Version> {
            Ok(Version { id:v.try_get("id")?, created_at:v.try_get("created_at")?, reason:v.try_get("change_reason")? })
        }).collect::<laravel::Result<Vec<_>>>()?;
    Ok(Json(Some(Identity {
        id,
        citizen_id: row.try_get("citizen_id")?,
        first_name: row.try_get("first_name")?,
        last_name: row.try_get("last_name")?,
        dob: row.try_get("dob")?,
        sex: row.try_get("sex")?,
        nationality: row.try_get("nationality")?,
        versions,
    })))
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<SaveIdentity>,
) -> laravel::Result<Redirect> {
    let saved = save_identity(&user, form).await?;
    Ok(Redirect::to("/dashboard/identity-scanner").with(
        "status",
        if saved {
            "Identitas berhasil disimpan."
        } else {
            "Identitas sudah sama dengan data tersimpan."
        },
    ))
}

async fn save_identity(user: &UserRh, form: SaveIdentity) -> laravel::Result<bool> {
    let citizen = form.citizen_id.trim().to_ascii_uppercase();
    if !valid_citizen(&citizen) {
        invalid!(citizen_id => "Citizen ID tidak valid.");
    }
    let dob = form.dob.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let sex = form.sex.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let nationality = form.nationality.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if dob.is_some_and(|value| chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").is_err()) {
        invalid!(dob => "Tanggal lahir tidak valid.");
    }
    if sex.is_some_and(|value| !matches!(value, "M" | "F")) {
        invalid!(sex => "Jenis kelamin tidak valid.");
    }
    let bytes = match form.image.bytes().await {
        Ok(bytes) => bytes,
        Err(_) => {
            invalid!(image => "Gambar tidak dapat dibaca.");
        }
    };
    let jpeg = match compress_identity_image(&bytes) {
        Ok(bytes) => bytes,
        Err(_) => {
            invalid!(image => "Gambar tidak valid.");
        }
    };
    let mut random = [0u8; 16];
    if getrandom::fill(&mut random).is_err() {
        laravel::abort!(500);
    }
    let token = random.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let path = format!("identity-scans/{token}.jpg");
    let disk = storage::disk("local")?;
    disk.put(&path, jpeg.as_slice()).await?;
    let first = form.first_name.trim().to_owned();
    let last = form.last_name.unwrap_or_default().trim().to_owned();
    let actor = user.id as i64;
    let result = db::transaction(async |tx| {
        db::query!(tx, "SELECT pg_advisory_xact_lock(hashtextextended({citizen}, 1))").statement().await?;
        let existing = db::query!(tx, r#"SELECT id, (first_name={first} AND last_name={last}
            AND dob IS NOT DISTINCT FROM {dob}::date AND sex IS NOT DISTINCT FROM {sex}::text
            AND nationality IS NOT DISTINCT FROM {nationality}::text) AS same
            FROM identity_master WHERE citizen_id={citizen} FOR UPDATE"#).select_one().await?;
        let id = if let Some(row) = existing {
            if row.try_get::<bool>("same")? { return Ok(false); }
            let id: i64 = row.try_get("id")?;
            db::query!(tx, "UPDATE identity_master SET first_name={first},last_name={last},dob={dob}::date,sex={sex},nationality={nationality},image_path={path} WHERE id={id}").statement().await?;
            id
        } else {
            db::query!(tx, r#"INSERT INTO identity_master (citizen_id,first_name,last_name,dob,sex,nationality,image_path)
                VALUES ({citizen},{first},{last},{dob}::date,{sex},{nationality},{path}) RETURNING id"#)
                .select_one().await?.or_abort(500)?.try_get::<i64>("id")?
        };
        let reason = form.change_reason.as_deref().filter(|s| !s.trim().is_empty()).unwrap_or("Pemindaian OCR");
        let version = db::query!(tx, r#"INSERT INTO identity_versions
            (identity_id,citizen_id,first_name,last_name,dob,sex,nationality,image_path,change_reason,changed_by)
            VALUES ({id},{citizen},{first},{last},{dob}::date,{sex},{nationality},{path},{reason},{actor}) RETURNING id"#)
            .select_one().await?.or_abort(500)?.try_get::<i64>("id")?;
        db::query!(tx, "UPDATE identity_master SET active_version_id={version} WHERE id={id}").statement().await?;
        Ok(true)
    }).await;
    match result {
        Ok(true) => Ok(true),
        Ok(false) => {
            let _ = disk.delete(&path).await;
            Ok(false)
        }
        Err(error) => {
            let _ = disk.delete(&path).await;
            Err(error)
        }
    }
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyIdentityAction {
    #[validate(
        required,
        one_of(
            "ocr_preflight",
            "ocr_ajax",
            "save_base64",
            "save_identity",
            "check_identity",
            "delete_temp"
        )
    )]
    action: String,
    citizen_id: Option<String>,
    first_name: Option<String>,
    last_name: Option<String>,
    dob: Option<String>,
    sex: Option<String>,
    nationality: Option<String>,
    change_reason: Option<String>,
    custom_reason: Option<String>,
    temp_file: Option<String>,
    #[validate(image, max_kilobytes(8192))]
    image: Option<UploadedFile>,
}

pub async fn legacy_action(
    Authenticated(user): Authenticated<UserRh>,
    session: Session,
    Valid(form): Valid<LegacyIdentityAction>,
) -> laravel::Result<laravel::prelude::Response> {
    use laravel::prelude::IntoResponse;
    use serde_json::json;
    if form.action == "ocr_preflight" {
        return super::identity_ocr::preflight(&session).await;
    }
    let response = async { match form.action.as_str() {
        "ocr_ajax" => {
            let Some(image) = form.image else {
                invalid!(image => "Foto identitas wajib dipilih.");
            };
            let result = super::identity_ocr::scan(super::identity_ocr::ScanIdentity { identity_image: image }).await?;
            let mut data = serde_json::to_value(result.0).map_err(|e| laravel::Error::msg(e.to_string()))?;
            if let Some(fields) = data.as_object_mut() {
                fields.remove("raw_text");
                fields.remove("message");
                fields.remove("name");
                for key in ["citizen_id", "first_name", "last_name", "dob", "sex", "nationality"] {
                    if fields.get(key).is_none_or(|v| v.is_null()) {
                        fields.insert(key.into(), json!(""));
                    }
                }
            }
            Ok(Json(data))
        }
        "check_identity" => {
            let citizen = form.citizen_id.unwrap_or_default().trim().to_ascii_uppercase();
            if !valid_citizen(&citizen) {
                invalid!(citizen_id => "Citizen ID tidak valid.");
            }
            let first = form.first_name.unwrap_or_default().trim().to_owned();
            let last = form.last_name.unwrap_or_default().trim().to_owned();
            let row = db::query!(
                r#"SELECT id,citizen_id,first_name,last_name,dob::text AS dob,sex,nationality,
                image_path,active_version_id FROM identity_master WHERE citizen_id={citizen}"#
            )
            .select_one()
            .await?;
            let Some(row) = row else {
                return Ok(Json(json!({"exists":false,"message":"Data baru, silakan simpan"})));
            };
            let id: i64 = row.try_get("id")?;
            let old_first: String = row.try_get("first_name")?;
            let old_last: String = row.try_get("last_name")?;
            let old = json!({"first_name":old_first,"last_name":old_last,"dob":row.try_get::<Option<String>>("dob")?,
                "sex":row.try_get::<Option<String>>("sex")?,"nationality":row.try_get::<Option<String>>("nationality")?});
            if first != old_first || last != old_last {
                return Ok(Json(
                    json!({"exists":true,"name_changed":true,"message":"Citizen ID sama tetapi nama berbeda",
                    "old_data":old,"new_data":{"first_name":first,"last_name":last}}),
                ));
            }
            let mut data = old;
            data["id"] = json!(id);
            data["citizen_id"] = json!(citizen);
            let path = row.try_get::<Option<String>>("image_path")?;
            data["image_path"] = json!(scanner_image_url(id, path.as_deref()));
            data["active_version_id"] = json!(row.try_get::<Option<i64>>("active_version_id")?);
            Ok(Json(json!({"exists":true,"name_changed":false,"auto_close":true,
                "message":"Data sudah ada dan sama persis","identity_id":id,"data":data})))
        }
        "save_identity" => {
            let Some(image) = form.image else {
                invalid!(image => "Foto identitas wajib dipilih.");
            };
            let change_reason = if form.change_reason.as_deref() == Some("custom") {
                let Some(text) = form.custom_reason.as_deref().map(str::trim).filter(|s| !s.is_empty() && s.chars().count() <= 1000) else {
                    invalid!(custom_reason => "Isi alasan perubahan, maksimal 1000 karakter.");
                };
                Some(text.to_owned())
            } else {
                form.change_reason
            };
            let first = form.first_name.unwrap_or_default().trim().to_owned();
            if first.is_empty()
                || first.chars().count() > 100
                || form.last_name.as_ref().is_some_and(|s| s.chars().count() > 100)
                || form.nationality.as_ref().is_some_and(|s| s.chars().count() > 50)
                || change_reason.as_ref().is_some_and(|s| s.chars().count() > 1000)
            {
                invalid!(first_name => "Data identitas tidak valid.");
            }
            let citizen = form.citizen_id.unwrap_or_default().trim().to_ascii_uppercase();
            let saved = save_identity(
                &user,
                SaveIdentity {
                    citizen_id: citizen.clone(),
                    first_name: first,
                    last_name: form.last_name,
                    dob: form.dob,
                    sex: form.sex,
                    nationality: form.nationality,
                    change_reason,
                    image,
                },
            )
            .await?;
            let row =
                db::query!("SELECT id,image_path,active_version_id FROM identity_master WHERE citizen_id={citizen}")
                    .select_one()
                    .await?
                    .or_abort(500)?;
            let id: i64 = row.try_get("id")?;
            let path = row.try_get::<Option<String>>("image_path")?;
            Ok(Json(
                json!({"success":true,"message":if saved {"Data berhasil disimpan"} else {"Data sama dengan sebelumnya"},
                "image_path":scanner_image_url(id, path.as_deref()),"data_same":!saved,"new_version":saved,
                "identity_id":id,"version_id":row.try_get::<Option<i64>>("active_version_id")?}),
            ))
        }
        "save_base64" => {
            let Some(image) = form.image else {
                invalid!(image => "Foto identitas wajib dipilih.");
            };
            let bytes = image.bytes().await.map_err(|e| laravel::Error::msg(e.to_string()))?;
            let jpeg = compress_identity_image(&bytes).map_err(|_| laravel::Error::msg("Gambar tidak valid."))?;
            let mut random = [0u8; 16];
            if getrandom::fill(&mut random).is_err() {
                laravel::abort!(500);
            }
            let token = random.iter().map(|b| format!("{b:02x}")).collect::<String>();
            let path = format!("identity-temp/{}/{token}.jpg", user.id);
            storage::disk("local")?.put(&path, jpeg.as_slice()).await?;
            Ok(Json(
                json!({"success":true,"temp_file":path,"compressed_size":format!("{:.2} KB",jpeg.len() as f64 / 1024.0)}),
            ))
        }
        "delete_temp" => {
            let path = form.temp_file.unwrap_or_default();
            let prefix = format!("identity-temp/{}/", user.id);
            let token = path.strip_prefix(&prefix).and_then(|v| v.strip_suffix(".jpg"));
            if !token.is_some_and(|v| v.len() == 32 && v.bytes().all(|b| b.is_ascii_hexdigit())) {
                laravel::abort!(403);
            }
            storage::disk("local")?.delete(&path).await?;
            Ok(Json(json!({"success":true,"message":"Temp file dihapus"})))
        }
        _ => {
            laravel::abort!(422);
        }
    }}.await;
    response.map(IntoResponse::into_response)
}

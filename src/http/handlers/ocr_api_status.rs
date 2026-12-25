use laravel::auth::Authenticated;
use laravel::db;
use laravel::http::client::{self, Attachment};
use laravel::inertia::{self, Page, props};
use laravel::prelude::{OrAbort, Params, Redirect, ToSpan, Valid};
use laravel::validation::invalid;
use serde::Serialize;

use crate::http::handlers::identity_ocr;
use crate::models::UserRh;

#[derive(Serialize)]
struct KeyStatus {
    id: i64,
    label: String,
    enabled: bool,
    tested: Option<String>,
    status: Option<String>,
    error: Option<String>,
    engine1: Option<i64>,
    engine2: Option<i64>,
    engine3: Option<i64>,
    usage_checked: Option<String>,
    last_used: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct AddKey {
    #[validate(required, max_length(100))]
    label: String,
    #[validate(required, min_length(8), max_length(512))]
    api_key: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ToggleKey {
    #[validate(required, one_of("0", "1"))]
    enabled: String,
}

pub(super) fn secret() -> Option<String> {
    std::env::var("EMS_OCR_KEYS_ENCRYPTION_KEY")
        .ok()
        .filter(|s| s.len() >= 32)
}

pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    let can_manage = user.is_programmer_roxwood();
    if !can_manage {
        return Ok(inertia::render(
            "OcrApiStatus",
            props! { keys => Vec::<KeyStatus>::new(), ready => false, can_manage },
        ));
    }
    let keys = db::query!(
        r#"SELECT id,label,enabled,last_tested_at::text AS tested,last_test_status,
      last_error_category,count_engine1,count_engine2,count_engine3,usage_checked_at::text AS usage_checked,
      last_used_at::text AS last_used FROM ocr_api_keys ORDER BY id"#
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<KeyStatus> {
        let enabled: i16 = r.try_get("enabled")?;
        Ok(KeyStatus {
            id: r.try_get("id")?,
            label: r.try_get("label")?,
            enabled: enabled == 1,
            tested: r.try_get("tested")?,
            status: r.try_get("last_test_status")?,
            error: r.try_get("last_error_category")?,
            engine1: r.try_get("count_engine1")?,
            engine2: r.try_get("count_engine2")?,
            engine3: r.try_get("count_engine3")?,
            usage_checked: r.try_get("usage_checked")?,
            last_used: r.try_get("last_used")?,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let ready = secret().is_some();
    Ok(inertia::render("OcrApiStatus", props! { keys, ready, can_manage }))
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<AddKey>,
) -> laravel::Result<Redirect> {
    save_key(&user, None, form).await
}

async fn save_key(user: &UserRh, id: Option<i64>, form: AddKey) -> laravel::Result<Redirect> {
    if !user.is_programmer_roxwood() {
        laravel::abort!(403);
    }
    let Some(secret) = secret() else {
        laravel::abort!(503);
    };
    let key = form.api_key.trim();
    if key.len() < 8 || key.chars().any(char::is_whitespace) {
        invalid!(api_key => "API key tidak valid.");
    }
    let encrypted = match identity_ocr::encrypt_key(key, &secret) {
        Ok(value) => value,
        Err(()) => {
            laravel::abort!(500);
        }
    };
    if let Some(id) = id {
        let changed = db::query!("UPDATE ocr_api_keys SET label={form.label},encrypted_key={encrypted},
          last_tested_at=NULL,last_test_status=NULL,last_error_category=NULL,last_error_at=NULL,last_success_at=NULL,
          count_engine1=NULL,count_engine2=NULL,count_engine3=NULL,usage_checked_at=NULL,last_used_at=NULL WHERE id={id} RETURNING id")
            .select_one().await?;
        if changed.is_none() {
            laravel::abort!(404);
        }
    } else {
        db::query!("INSERT INTO ocr_api_keys (label,encrypted_key) VALUES ({form.label},{encrypted})")
            .statement()
            .await?;
    }
    Ok(Redirect::to("/dashboard/ocr-api-status").with("status", "API key tersimpan terenkripsi."))
}

pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i64>,
    Valid(form): Valid<ToggleKey>,
) -> laravel::Result<Redirect> {
    set_enabled(&user, id, form.enabled == "1").await
}

async fn set_enabled(user: &UserRh, id: i64, active: bool) -> laravel::Result<Redirect> {
    if !user.is_programmer_roxwood() {
        laravel::abort!(403);
    }
    let enabled: i16 = if active { 1 } else { 0 };
    let row = db::query!("UPDATE ocr_api_keys SET enabled={enabled} WHERE id={id} RETURNING id")
        .select_one()
        .await?;
    if row.is_none() {
        laravel::abort!(404);
    }
    Ok(Redirect::to("/dashboard/ocr-api-status").with("status", "Status API key diperbarui."))
}

pub(crate) async fn require_ocr_secret() -> laravel::Result<String> {
    let enabled = db::query!(
        "SELECT coalesce((SELECT is_enabled FROM system_api_controls WHERE control_key='all_external_apis'),1)=1
         AND coalesce((SELECT is_enabled FROM system_api_controls WHERE control_key='ocr'),1)=1 AS enabled"
    )
    .select_one()
    .await?
    .or_abort(500)?
    .try_get::<bool>("enabled")?;
    if !enabled {
        laravel::abort!(503);
    }
    let Some(secret) = secret() else {
        laravel::abort!(503);
    };
    Ok(secret)
}

pub(crate) async fn probe_key(id: i64, secret: &str) -> laravel::Result<Option<&'static str>> {
    let row = db::query!("SELECT encrypted_key FROM ocr_api_keys WHERE id={id} AND enabled=1")
        .select_one()
        .await?
        .or_abort(404)?;
    let encrypted: String = row.try_get("encrypted_key")?;
    let Ok(key) = identity_ocr::decrypt_key(&encrypted, secret) else {
        identity_ocr::record_attempt(id, false, Some("decrypt_error")).await?;
        return Ok(Some("decrypt_error"));
    };
    let response = client::post("https://api.ocr.space/parse/image")
        .header("apikey", &key)
        .header("accept", "application/json")
        .timeout(20_i32.seconds())
        .attach(
            "file",
            Attachment::from_data(
                include_bytes!("../../../resources/test-fixtures/ocr-service-test.png").to_vec(),
                "test.png",
            )
            .mime("image/png"),
        )
        .form([("language", "eng"), ("OCREngine", "2")])
        .await;
    let (success, category) = match response {
        Ok(response) if response.status().as_u16() == 200 => {
            let body = response.json::<serde_json::Value>().ok();
            let ok = body.as_ref().is_some_and(|v| {
                v.get("IsErroredOnProcessing").and_then(|x| x.as_bool()) == Some(false)
                    && v.get("OCRExitCode").and_then(|x| x.as_i64()) == Some(1)
                    && v.get("ParsedResults")
                        .and_then(|x| x.as_array())
                        .is_some_and(|results| {
                            results.iter().any(|r| {
                                r.get("ParsedText")
                                    .and_then(|x| x.as_str())
                                    .is_some_and(|t| !t.trim().is_empty())
                            })
                        })
            });
            (ok, if ok { None } else { Some("provider_error") })
        }
        Ok(response) => (
            false,
            Some(if matches!(response.status().as_u16(), 401 | 403) {
                "authentication"
            } else {
                "http_error"
            }),
        ),
        Err(_) => (false, Some("transport_error")),
    };
    identity_ocr::record_attempt(id, success, category).await?;
    Ok(category)
}

pub async fn test(Authenticated(user): Authenticated<UserRh>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    test_key(&user, id).await
}

async fn test_key(user: &UserRh, id: i64) -> laravel::Result<Redirect> {
    if !user.is_programmer_roxwood() {
        laravel::abort!(403);
    }
    let secret = require_ocr_secret().await?;
    let success = probe_key(id, &secret).await?.is_none();
    Ok(Redirect::to("/dashboard/ocr-api-status").with(
        "status",
        if success {
            "Tes OCR berhasil."
        } else {
            "Tes OCR gagal. Periksa status key."
        },
    ))
}

pub async fn test_enabled(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Redirect> {
    test_enabled_keys(&user).await
}

async fn test_enabled_keys(user: &UserRh) -> laravel::Result<Redirect> {
    if !user.is_programmer_roxwood() {
        laravel::abort!(403);
    }
    let secret = require_ocr_secret().await?;
    let rows = db::query!("SELECT id FROM ocr_api_keys WHERE enabled=1 ORDER BY id")
        .select()
        .await?;
    for row in rows {
        let id: i64 = row.try_get("id")?;
        if probe_key(id, &secret).await?.is_none() {
            return Ok(Redirect::to("/dashboard/ocr-api-status").with("status", "Tes key aktif berhasil."));
        }
    }
    Ok(Redirect::to("/dashboard/ocr-api-status").with("status", "Tidak ada key aktif yang lolos tes OCR."))
}

pub async fn usage(Authenticated(user): Authenticated<UserRh>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    key_usage(&user, id).await
}

async fn key_usage(user: &UserRh, id: i64) -> laravel::Result<Redirect> {
    if !user.is_programmer_roxwood() {
        laravel::abort!(403);
    }
    let enabled = db::query!(
        "SELECT coalesce((SELECT is_enabled FROM system_api_controls WHERE control_key='all_external_apis'),1)=1
      AND coalesce((SELECT is_enabled FROM system_api_controls WHERE control_key='ocr'),1)=1 AS enabled"
    )
    .select_one()
    .await?
    .or_abort(500)?
    .try_get::<bool>("enabled")?;
    if !enabled {
        laravel::abort!(503);
    }
    let Some(secret) = secret() else {
        laravel::abort!(503);
    };
    let row = db::query!("SELECT encrypted_key FROM ocr_api_keys WHERE id={id}")
        .select_one()
        .await?
        .or_abort(404)?;
    let encrypted: String = row.try_get("encrypted_key")?;
    let Ok(key) = identity_ocr::decrypt_key(&encrypted, &secret) else {
        laravel::abort!(503);
    };
    let response = client::post("https://myapi.ocr.space/conversions")
        .header("apikey", &key)
        .header("accept", "application/json")
        .timeout(20_i32.seconds())
        .await;
    let counts = match response {
        Ok(response) if response.status().as_u16() == 200 => {
            response.json::<serde_json::Value>().ok().and_then(|body| {
                let count = |name: &str| {
                    body.get(name)
                        .and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse::<i64>().ok()))
                        .filter(|n| (0..=u32::MAX as i64).contains(n))
                };
                Some((
                    count("count_engine1")?,
                    count("count_engine2")?,
                    count("count_engine3")?,
                ))
            })
        }
        _ => None,
    };
    let Some((one, two, three)) = counts else {
        return Ok(Redirect::to("/dashboard/ocr-api-status").with(
            "status",
            "Pemakaian provider tidak dapat diverifikasi. Snapshot sebelumnya dipertahankan.",
        ));
    };
    let updated = db::query!(
        "UPDATE ocr_api_keys SET count_engine1={one},count_engine2={two},count_engine3={three},
        usage_checked_at=CURRENT_TIMESTAMP WHERE id={id} AND encrypted_key={encrypted} RETURNING id"
    )
    .select_one()
    .await?;
    if updated.is_none() {
        laravel::abort!(409);
    }
    Ok(Redirect::to("/dashboard/ocr-api-status").with("status", "Pemakaian bulanan berhasil diperbarui."))
}

pub async fn replace(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i64>,
    Valid(form): Valid<AddKey>,
) -> laravel::Result<Redirect> {
    save_key(&user, Some(id), form).await
}

pub async fn destroy(Authenticated(user): Authenticated<UserRh>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    delete_key(&user, id).await
}

async fn delete_key(user: &UserRh, id: i64) -> laravel::Result<Redirect> {
    if !user.is_programmer_roxwood() {
        laravel::abort!(403);
    }
    let deleted = db::query!("DELETE FROM ocr_api_keys WHERE id={id} RETURNING id")
        .select_one()
        .await?;
    if deleted.is_none() {
        laravel::abort!(404);
    }
    Ok(Redirect::to("/dashboard/ocr-api-status").with("status", "API key dihapus."))
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacyOcrAction {
    #[validate(
        required,
        one_of("add", "replace", "enable", "disable", "remove", "test", "test_enabled", "usage")
    )]
    ocr_action: String,
    key_id: Option<i64>,
    api_key: Option<String>,
    label: Option<String>,
}

pub async fn legacy_action(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacyOcrAction>,
) -> laravel::Result<Redirect> {
    if !user.is_programmer_roxwood() {
        laravel::abort!(403);
    }
    let id = form.key_id.filter(|id| *id > 0);
    match form.ocr_action.as_str() {
        "add" | "replace" => {
            let replace = form.ocr_action == "replace";
            if replace && id.is_none() {
                invalid!(key_id => "API key tidak valid.");
            }
            let label = form.label.unwrap_or_default().trim().to_owned();
            let api_key = form.api_key.unwrap_or_default();
            if label.is_empty() || label.chars().count() > 100 || api_key.len() > 512 {
                invalid!(label => "Label atau API key tidak valid.");
            }
            save_key(&user, if replace { id } else { None }, AddKey { label, api_key }).await
        }
        "test_enabled" => test_enabled_keys(&user).await,
        action => {
            let Some(id) = id else {
                invalid!(key_id => "API key tidak valid.");
            };
            match action {
                "enable" => set_enabled(&user, id, true).await,
                "disable" => set_enabled(&user, id, false).await,
                "remove" => delete_key(&user, id).await,
                "test" => test_key(&user, id).await,
                "usage" => key_usage(&user, id).await,
                _ => {
                    invalid!(ocr_action => "Aksi OCR tidak valid.");
                }
            }
        }
    }
}

use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::{OrAbort, Query, Redirect, Valid};
use laravel::validation::invalid;
use serde::Serialize;

use crate::http::handlers::{identity_ocr, roxy_chat};
use crate::models::UserRh;

async fn admin(user: &UserRh) -> laravel::Result<()> {
    if !user.is_programmer_roxwood() {
        laravel::abort!(403);
    }
    Ok(())
}
fn secret() -> Option<String> {
    std::env::var("EMS_AI_KEYS_ENCRYPTION_KEY")
        .ok()
        .filter(|s| s.len() >= 32)
}
#[derive(Serialize)]
struct Settings {
    provider: String,
    enabled: bool,
    custom_provider: String,
    custom_base_url: Option<String>,
    custom_default_model: Option<String>,
    default_model: String,
    summary_model: String,
    interview_question_model: String,
    criteria_scoring_model: String,
    temperature: String,
    top_p: String,
    top_k: i32,
    max_output_tokens: i32,
    timeout_seconds: i32,
    daily_request_limit: i32,
    concurrent: i16,
    queue_size: i32,
    has_gemini_key: bool,
    has_custom_key: bool,
}

#[derive(Serialize)]
struct QueueEntry {
    requester: String,
    feature: String,
    time: Option<String>,
}

#[derive(Serialize)]
struct PromptTemplate {
    feature: String,
    title: String,
    version: String,
    active: bool,
}

#[derive(Serialize)]
struct Monitor {
    queued: i64,
    running: i64,
    failed: i64,
    active_jobs: Vec<QueueEntry>,
    waiting_jobs: Vec<QueueEntry>,
    today_usage: i64,
    updated: Option<String>,
    templates: Vec<PromptTemplate>,
    connection_test: Option<ConnectionTest>,
}

#[derive(Serialize)]
struct ConnectionTest {
    status: String,
    error: Option<String>,
}

async fn monitor(user_id: u64) -> laravel::Result<Monitor> {
    let counts = db::query!("SELECT count(*) FILTER (WHERE status='queued') AS queued,count(*) FILTER (WHERE status='running') AS running,count(*) FILTER (WHERE status='failed') AS failed FROM system_ai_request_queue")
        .select_one().await?.unwrap();
    let entries = |status: &'static str| async move {
        db::query!("SELECT coalesce(nullif(u.full_name,''),'Pengguna') AS requester,q.feature_label,coalesce(q.started_at,q.queued_at)::text AS time FROM system_ai_request_queue q LEFT JOIN user_rh u ON u.id=q.requester_id WHERE q.status={status} ORDER BY coalesce(q.started_at,q.queued_at),q.id LIMIT 20")
            .select().await?.into_iter().map(|r| -> laravel::Result<QueueEntry> {
                Ok(QueueEntry { requester:r.try_get("requester")?, feature:r.try_get("feature_label")?, time:r.try_get("time")? })
            }).collect::<laravel::Result<Vec<_>>>()
    };
    let templates = db::query!(
        "SELECT feature_key,title,version_label,is_active FROM system_ai_prompt_templates ORDER BY feature_key,id"
    )
    .select()
    .await?
    .into_iter()
    .map(|r| -> laravel::Result<PromptTemplate> {
        Ok(PromptTemplate {
            feature: r.try_get("feature_key")?,
            title: r.try_get("title")?,
            version: r.try_get("version_label")?,
            active: r.try_get::<i16>("is_active")? == 1,
        })
    })
    .collect::<laravel::Result<Vec<_>>>()?;
    let usage: i64 = db::query!("SELECT count(*) AS n FROM system_ai_request_logs WHERE created_at >= ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date)::timestamp AND created_at < (((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date + 1))::timestamp")
        .select_one().await?.unwrap().try_get("n")?;
    let updated = db::query!("SELECT updated_at::text AS updated FROM system_ai_settings ORDER BY id LIMIT 1")
        .select_one()
        .await?
        .and_then(|r| r.try_get::<Option<String>>("updated").ok().flatten());
    let connection_test = db::query!("SELECT status,error_message FROM system_ai_request_queue WHERE job_type='ai_connection_test' AND requester_id={user_id} ORDER BY id DESC LIMIT 1")
        .select_one().await?.map(|r| -> laravel::Result<ConnectionTest> {
            Ok(ConnectionTest { status: r.try_get("status")?, error: r.try_get("error_message")? })
        }).transpose()?;
    Ok(Monitor {
        queued: counts.try_get("queued")?,
        running: counts.try_get("running")?,
        failed: counts.try_get("failed")?,
        active_jobs: entries("running").await?,
        waiting_jobs: entries("queued").await?,
        today_usage: usage,
        updated,
        templates,
        connection_test,
    })
}
pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Page> {
    admin(&user).await?;
    db::query!("INSERT INTO system_ai_settings (id) SELECT 1 WHERE NOT EXISTS (SELECT 1 FROM system_ai_settings) ON CONFLICT (id) DO NOTHING").statement().await?;
    let row=db::query!("SELECT provider,is_enabled,custom_provider,custom_base_url,custom_default_model,default_model,summary_model,interview_question_model,criteria_scoring_model,temperature::text AS temperature,top_p::text AS top_p,top_k,max_output_tokens,timeout_seconds,daily_request_limit,ai_max_concurrent_requests,ai_max_queue_size,COALESCE(length(gemini_api_key),0)>0 AS has_gemini,COALESCE(length(custom_api_key),0)>0 AS has_custom FROM system_ai_settings ORDER BY id LIMIT 1").select_one().await?;
    let Some(r) = row else {
        laravel::abort!(404);
    };
    let settings = Settings {
        provider: r.try_get("provider")?,
        enabled: r.try_get::<i16>("is_enabled")? == 1,
        custom_provider: r.try_get("custom_provider")?,
        custom_base_url: r.try_get("custom_base_url")?,
        custom_default_model: r.try_get("custom_default_model")?,
        default_model: r.try_get("default_model")?,
        summary_model: r.try_get("summary_model")?,
        interview_question_model: r.try_get("interview_question_model")?,
        criteria_scoring_model: r.try_get("criteria_scoring_model")?,
        temperature: r.try_get("temperature")?,
        top_p: r.try_get("top_p")?,
        top_k: r.try_get("top_k")?,
        max_output_tokens: r.try_get("max_output_tokens")?,
        timeout_seconds: r.try_get("timeout_seconds")?,
        daily_request_limit: r.try_get("daily_request_limit")?,
        concurrent: r.try_get("ai_max_concurrent_requests")?,
        queue_size: r.try_get("ai_max_queue_size")?,
        has_gemini_key: r.try_get("has_gemini")?,
        has_custom_key: r.try_get("has_custom")?,
    };
    Ok(inertia::render(
        "AiSettings",
        props! {settings, monitor => monitor(user.id).await?, encryption_ready => secret().is_some()},
    ))
}
#[laravel::input]
#[validate(authenticated)]
pub struct SettingsInput {
    #[validate(required, one_of("gemini", "openai_compatible"))]
    provider: String,
    #[validate(required, one_of("0", "1"))]
    enabled: String,
    #[validate(required, max_length(100))]
    custom_provider: String,
    #[validate(max_length(255))]
    custom_base_url: Option<String>,
    #[validate(max_length(100))]
    custom_default_model: Option<String>,
    #[validate(required, max_length(100))]
    default_model: String,
    #[validate(required, max_length(100))]
    summary_model: String,
    #[validate(required, max_length(100))]
    interview_question_model: String,
    #[validate(required, max_length(100))]
    criteria_scoring_model: String,
    temperature: String,
    top_p: String,
    top_k: i32,
    max_output_tokens: i32,
    timeout_seconds: i32,
    daily_request_limit: i32,
    concurrent: i16,
    queue_size: i32,
    #[validate(max_length(512))]
    gemini_api_key: Option<String>,
    #[validate(max_length(512))]
    custom_api_key: Option<String>,
}
fn valid_model(s: &str) -> bool {
    roxy_chat::valid_provider_model(s)
}

#[laravel::query]
pub struct LegacyAction {
    action: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacySettings {
    provider: Option<String>,
    is_enabled: Option<String>,
    custom_provider: Option<String>,
    custom_base_url: Option<String>,
    custom_default_model: Option<String>,
    gemini_base_url: Option<String>,
    gemini_api_key: Option<String>,
    custom_api_key: Option<String>,
    default_model: Option<String>,
    summary_model: Option<String>,
    interview_question_model: Option<String>,
    criteria_scoring_model: Option<String>,
    temperature: Option<String>,
    top_p: Option<String>,
    top_k: Option<i32>,
    max_output_tokens: Option<i32>,
    timeout_seconds: Option<i32>,
    daily_request_limit: Option<i32>,
    ai_max_concurrent_requests: Option<i16>,
    ai_max_queue_size: Option<i32>,
}

pub async fn legacy_action(
    Authenticated(user): Authenticated<UserRh>,
    Query(action): Query<LegacyAction>,
    Valid(form): Valid<LegacySettings>,
) -> laravel::Result<Redirect> {
    admin(&user).await?;
    let row = db::query!("SELECT provider,custom_provider,custom_base_url,custom_default_model,default_model,summary_model,interview_question_model,criteria_scoring_model,temperature::text AS temperature,top_p::text AS top_p,top_k,max_output_tokens,timeout_seconds,daily_request_limit,ai_max_concurrent_requests,ai_max_queue_size,gemini_api_key,custom_api_key FROM system_ai_settings ORDER BY id LIMIT 1")
        .select_one().await?.or_abort(404)?;
    let provider: String = row.try_get("provider")?;
    if matches!(action.action.as_str(), "test_connection" | "test_connection_custom") {
        let expected = if action.action == "test_connection" {
            "gemini"
        } else {
            "openai_compatible"
        };
        let supplied_key = if expected == "gemini" {
            form.gemini_api_key.as_deref()
        } else {
            form.custom_api_key.as_deref()
        };
        let stored_key = roxy_chat::key_value(row.try_get(if expected == "gemini" {
            "gemini_api_key"
        } else {
            "custom_api_key"
        })?);
        let model: Option<String> = row.try_get(if expected == "gemini" {
            "default_model"
        } else {
            "custom_default_model"
        })?;
        let base: Option<String> = row.try_get("custom_base_url")?;
        let custom_name: String = row.try_get("custom_provider")?;
        let submitted_model = if expected == "gemini" {
            form.default_model.as_deref()
        } else {
            form.custom_default_model.as_deref()
        };
        if provider != expected
            || form.provider.as_deref().is_some_and(|v| v != expected)
            || supplied_key
                .filter(|v| !v.is_empty())
                .is_some_and(|v| stored_key.as_deref() != Some(v))
            || submitted_model.is_some_and(|v| model.as_deref() != Some(v))
            || (expected != "gemini"
                && (form
                    .custom_base_url
                    .as_deref()
                    .is_some_and(|v| base.as_deref() != Some(v.trim_end_matches('/')))
                    || form.custom_provider.as_deref().is_some_and(|v| v != custom_name)))
            || form
                .gemini_base_url
                .as_deref()
                .is_some_and(|v| v.trim_end_matches('/') != "https://generativelanguage.googleapis.com/v1beta")
        {
            invalid!(provider => "Simpan pengaturan provider terlebih dahulu sebelum menguji koneksi.");
        }
        return test_connection(Authenticated(user)).await;
    }
    if action.action != "save" {
        invalid!(action => "Aksi pengaturan AI tidak dikenali.");
    }
    if form
        .gemini_base_url
        .as_deref()
        .is_some_and(|v| v.trim_end_matches('/') != "https://generativelanguage.googleapis.com/v1beta")
    {
        invalid!(gemini_base_url => "Gunakan endpoint resmi Gemini.");
    }
    let provider = form.provider.unwrap_or(provider);
    if !matches!(provider.as_str(), "gemini" | "openai_compatible") {
        invalid!(provider => "Provider tidak valid.");
    }
    let custom_model = form.custom_default_model.or(row.try_get("custom_default_model")?);
    let model = |input: Option<String>, field: &str| -> laravel::Result<String> {
        if provider == "openai_compatible" {
            return Ok(custom_model.clone().unwrap_or_default());
        }
        match input {
            Some(v) => Ok(v),
            None => Ok(row.try_get(field)?),
        }
    };
    let custom_provider: String = row.try_get("custom_provider")?;
    let base: Option<String> = row.try_get("custom_base_url")?;
    let settings = SettingsInput {
        provider: provider.clone(),
        enabled: if form.is_enabled.is_some() { "1" } else { "0" }.into(),
        custom_provider: form.custom_provider.unwrap_or(custom_provider),
        custom_base_url: form
            .custom_base_url
            .or(base)
            .map(|v| v.trim_end_matches('/').to_owned()),
        custom_default_model: custom_model.clone(),
        default_model: model(form.default_model, "default_model")?,
        summary_model: model(form.summary_model, "summary_model")?,
        interview_question_model: model(form.interview_question_model, "interview_question_model")?,
        criteria_scoring_model: model(form.criteria_scoring_model, "criteria_scoring_model")?,
        temperature: form.temperature.unwrap_or(row.try_get("temperature")?),
        top_p: form.top_p.unwrap_or(row.try_get("top_p")?),
        top_k: form.top_k.unwrap_or(row.try_get("top_k")?),
        max_output_tokens: form.max_output_tokens.unwrap_or(row.try_get("max_output_tokens")?),
        timeout_seconds: form.timeout_seconds.unwrap_or(row.try_get("timeout_seconds")?),
        daily_request_limit: form.daily_request_limit.unwrap_or(row.try_get("daily_request_limit")?),
        concurrent: form
            .ai_max_concurrent_requests
            .unwrap_or(row.try_get("ai_max_concurrent_requests")?),
        queue_size: form.ai_max_queue_size.unwrap_or(row.try_get("ai_max_queue_size")?),
        gemini_api_key: form.gemini_api_key,
        custom_api_key: form.custom_api_key,
    };
    if settings.custom_provider.trim().is_empty()
        || settings.custom_provider.chars().count() > 100
        || settings.custom_base_url.as_ref().is_some_and(|v| v.len() > 255)
        || settings.gemini_api_key.as_ref().is_some_and(|v| v.len() > 512)
        || settings.custom_api_key.as_ref().is_some_and(|v| v.len() > 512)
    {
        invalid!(custom_provider => "Nama provider atau kunci tidak valid.");
    }
    if provider == "openai_compatible"
        && settings.custom_api_key.as_deref().filter(|v| !v.is_empty()).is_none()
        && roxy_chat::key_value(row.try_get("custom_api_key")?).is_none()
    {
        invalid!(custom_api_key => "API key provider custom wajib diisi.");
    }
    update(Authenticated(user), Valid(settings)).await
}

pub async fn personal_legacy(Authenticated(_user): Authenticated<UserRh>) -> Redirect {
    Redirect::to("/dashboard/roxy-chat").with(
        "status",
        "Pengaturan provider AI pribadi dinonaktifkan. Gunakan provider global.",
    )
}
pub async fn update(
    Authenticated(user): Authenticated<UserRh>,
    Valid(f): Valid<SettingsInput>,
) -> laravel::Result<Redirect> {
    admin(&user).await?;
    let base = f.custom_base_url.as_deref().unwrap_or_default();
    let custom_model = f.custom_default_model.as_deref().unwrap_or_default();
    if (!base.is_empty() && roxy_chat::allowed_url(base).is_none())
        || (f.provider == "openai_compatible" && (base.is_empty() || !valid_model(custom_model)))
    {
        invalid!(custom_base_url => "Alamat atau model provider tidak diizinkan.");
    }
    if ![
        &f.default_model,
        &f.summary_model,
        &f.interview_question_model,
        &f.criteria_scoring_model,
    ]
    .iter()
    .all(|m| valid_model(m) && (f.provider != "gemini" || !m.contains('/')))
    {
        invalid!(default_model => "Nama model tidak valid.");
    }
    let temp = f.temperature.parse::<f64>().unwrap_or(-1.0);
    let top = f.top_p.parse::<f64>().unwrap_or(-1.0);
    if !(0.0..=2.0).contains(&temp)
        || !(0.0..=1.0).contains(&top)
        || !(1..=100).contains(&f.top_k)
        || !(128..=8192).contains(&f.max_output_tokens)
        || !(5..=120).contains(&f.timeout_seconds)
        || !(0..=5000).contains(&f.daily_request_limit)
        || !(1..=3).contains(&f.concurrent)
        || !(10..=200).contains(&f.queue_size)
    {
        invalid!(message => "Parameter AI berada di luar batas yang diizinkan.");
    }
    let encrypt = |value: &str| -> Option<String> {
        let secret = secret()?;
        if value.chars().any(char::is_whitespace) {
            return None;
        }
        identity_ocr::encrypt_key(value, &secret)
            .ok()
            .map(|v| format!("enc:{v}"))
    };
    let gemini = if f.gemini_api_key.as_deref().unwrap_or_default().is_empty() {
        None
    } else {
        let Some(key) = encrypt(f.gemini_api_key.as_deref().unwrap_or_default()) else {
            invalid!(gemini_api_key => "Kunci atau konfigurasi enkripsi tidak valid.");
        };
        Some(key)
    };
    let custom = if f.custom_api_key.as_deref().unwrap_or_default().is_empty() {
        None
    } else {
        let Some(key) = encrypt(f.custom_api_key.as_deref().unwrap_or_default()) else {
            invalid!(custom_api_key => "Kunci atau konfigurasi enkripsi tidak valid.");
        };
        Some(key)
    };
    let enabled: i16 = if f.enabled == "1" { 1 } else { 0 };
    let changed=db::query!("UPDATE system_ai_settings SET provider={f.provider},is_enabled={enabled},custom_provider={f.custom_provider},custom_base_url=NULLIF({f.custom_base_url},''),custom_default_model=NULLIF({f.custom_default_model},''),default_model={f.default_model},summary_model={f.summary_model},interview_question_model={f.interview_question_model},criteria_scoring_model={f.criteria_scoring_model},temperature={f.temperature}::numeric,top_p={f.top_p}::numeric,top_k={f.top_k},max_output_tokens={f.max_output_tokens},timeout_seconds={f.timeout_seconds},daily_request_limit={f.daily_request_limit},ai_max_concurrent_requests={f.concurrent},ai_max_queue_size={f.queue_size},gemini_api_key=COALESCE({gemini},gemini_api_key),custom_api_key=COALESCE({custom},custom_api_key),updated_by={user.id}::bigint WHERE id=(SELECT id FROM system_ai_settings ORDER BY id LIMIT 1) RETURNING id").select_one().await?;
    if changed.is_none() {
        laravel::abort!(404);
    }
    Ok(Redirect::to("/dashboard/ai-settings").with("status", "Pengaturan AI disimpan."))
}

pub async fn test_connection(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Redirect> {
    use crate::jobs::ai_connection_test::TestAiConnection;
    use sha2::{Digest, Sha256};

    admin(&user).await?;
    let outcome = db::transaction(async |tx| {
        db::query!(tx, "SELECT pg_advisory_xact_lock(875321905)").statement().await?;
        let settings = db::query!(tx, "SELECT provider,is_enabled,ai_max_queue_size,daily_request_limit FROM system_ai_settings ORDER BY id LIMIT 1")
            .select_one().await?;
        let Some(settings) = settings else { return Ok(Err("Pengaturan AI belum tersedia.")); };
        if settings.try_get::<i16>("is_enabled")? != 1 { return Ok(Err("Layanan AI sedang dinonaktifkan.")); }
        let enabled: bool = db::query!(tx, "SELECT COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='all_external_apis'),1)=1 AND COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='ai_providers'),1)=1 AS enabled")
            .select_one().await?.unwrap().try_get("enabled")?;
        if !enabled { return Ok(Err("Koneksi API AI dinonaktifkan.")); }
        let pending = db::query!(tx, "SELECT id FROM system_ai_request_queue WHERE job_type='ai_connection_test' AND requester_id={user.id}::bigint AND status IN ('queued','running') LIMIT 1").select_one().await?;
        if pending.is_some() { return Ok(Err("Uji koneksi masih berlangsung.")); }
        let queued: i64 = db::query!(tx, "SELECT count(*) AS n FROM system_ai_request_queue WHERE status='queued'").select_one().await?.unwrap().try_get("n")?;
        if queued >= i64::from(settings.try_get::<i32>("ai_max_queue_size")?.clamp(10,200)) { return Ok(Err("Antrean AI penuh.")); }
        let limit: i32 = settings.try_get("daily_request_limit")?;
        let count: i64 = db::query!(tx, "SELECT count(*) AS n FROM system_ai_request_queue WHERE requester_id={user.id}::bigint AND queued_at >= ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date)::timestamp").select_one().await?.unwrap().try_get("n")?;
        if limit > 0 && count >= i64::from(limit) { return Ok(Err("Batas penggunaan AI hari ini tercapai.")); }
        let provider: String = settings.try_get("provider")?;
        let refs = serde_json::json!({"provider":provider}).to_string();
        let hash = Sha256::digest(format!("ai_connection_test:{}",user.id).as_bytes()).iter().map(|b| format!("{b:02x}")).collect::<String>();
        let id: i64 = db::query!(tx, "INSERT INTO system_ai_request_queue (job_type,requester_id,feature_label,references_json,dedupe_key,active_dedupe_key) VALUES ('ai_connection_test',{user.id}::bigint,'Uji Koneksi AI',jsonb_set({refs}::jsonb,ARRAY['last_dispatch_at'],to_jsonb(CURRENT_TIMESTAMP::text))::text,{hash},{hash}) RETURNING id")
            .select_one().await?.unwrap().try_get("id")?;
        Ok(Ok(id))
    }).await?;
    let id = match outcome {
        Ok(id) => id,
        Err(message) => {
            return Ok(Redirect::to("/dashboard/ai-settings").with("status", message));
        }
    };
    if (TestAiConnection { request_id: id })
        .dispatch()
        .on_queue("interviews")
        .await
        .is_err()
    {
        db::query!("UPDATE system_ai_request_queue SET status='failed',active_dedupe_key=NULL,completed_at=CURRENT_TIMESTAMP,error_message='Antrean tidak tersedia.' WHERE id={id}").statement().await?;
        return Ok(Redirect::to("/dashboard/ai-settings").with("status", "Antrean tidak tersedia. Silakan coba lagi."));
    }
    Ok(Redirect::to("/dashboard/ai-settings").with("status", "Uji koneksi dikirim ke antrean."))
}

use laravel::auth::Authenticated;
use laravel::db;
use laravel::prelude::{Json, Params, Query};
use laravel::rate_limit::{self, Limit};
use laravel::storage;
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::jobs::work_anniversaries::GenerateWorkAnniversary;
use crate::models::UserRh;

#[derive(Serialize)]
pub struct Celebration {
    id: i32,
    kind: String,
    name: String,
    position: Option<String>,
    division: Option<String>,
    years: i32,
    date: String,
    zodiac: Option<String>,
    greeting: Option<String>,
    status: Option<String>,
    image_url: Option<String>,
}

#[derive(Serialize)]
pub struct Celebrations {
    date_key: String,
    year: i32,
    items: Vec<Celebration>,
}

pub async fn visible(user: &UserRh) -> laravel::Result<Celebrations> {
    let unit = user.unit_code.as_deref().unwrap_or("roxwood");
    let viewer = user.id as i32;
    let today = db::query!(
        r#"SELECT TO_CHAR(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta', 'YYYY-MM-DD') AS date_key,
        EXTRACT(YEAR FROM CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::integer AS year"#
    )
    .select_one()
    .await?
    .unwrap();
    let date_key: String = today.try_get("date_key")?;
    let year: i32 = today.try_get("year")?;
    let rows = db::query!(r#"
        WITH today AS (SELECT (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date AS day)
        SELECT u.id, 'birthday' AS kind, u.full_name AS name, u.position, u.division,
               EXTRACT(YEAR FROM AGE(today.day, u.tanggal_lahir_ic))::integer AS years,
               TO_CHAR(u.tanggal_lahir_ic, 'YYYY-MM-DD') AS date, NULL::text AS greeting, NULL::text AS status
        FROM user_rh u CROSS JOIN today
        WHERE u.is_active = 1 AND LOWER(COALESCE(u.unit_code, 'roxwood')) = LOWER({unit})
          AND TO_CHAR(u.tanggal_lahir_ic, 'MM-DD') = TO_CHAR(today.day, 'MM-DD')
          AND NOT EXISTS (SELECT 1 FROM user_rh viewer WHERE viewer.id={viewer} AND viewer.is_active=1
              AND TO_CHAR(viewer.tanggal_lahir_ic,'MM-DD')=TO_CHAR(today.day,'MM-DD'))
        UNION ALL
        SELECT u.id, 'anniversary', u.full_name, u.position, u.division,
               EXTRACT(YEAR FROM today.day)::integer - EXTRACT(YEAR FROM u.tanggal_masuk)::integer,
               TO_CHAR(u.tanggal_masuk, 'DD Mon'),
               CASE WHEN CHAR_LENGTH(TRIM(g.greeting)) >= 2400 THEN g.greeting ELSE NULL END,
               (SELECT CASE WHEN q.status IN ('queued','running','failed') THEN q.status ELSE NULL END FROM system_ai_request_queue q
                WHERE q.job_type = 'work_anniversary_generate'
                  AND q.references_json::jsonb ->> 'user_id' = u.id::text
                  AND q.references_json::jsonb ->> 'year' = EXTRACT(YEAR FROM today.day)::integer::text
                ORDER BY q.id DESC LIMIT 1)
        FROM user_rh u CROSS JOIN today
        LEFT JOIN work_anniversary_greetings g ON g.user_id = u.id AND g.anniversary_year = EXTRACT(YEAR FROM today.day)::integer
        WHERE u.is_active = 1 AND LOWER(COALESCE(u.unit_code, 'roxwood')) = LOWER({unit})
          AND TO_CHAR(u.tanggal_masuk, 'MM-DD') = TO_CHAR(today.day, 'MM-DD')
          AND u.tanggal_masuk <= today.day - INTERVAL '1 year'
          AND u.last_farmasi_web_login_at >= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - INTERVAL '1 month'
        ORDER BY kind, name
    "#).select().await?;
    let mut items = rows
        .into_iter()
        .map(|r| -> laravel::Result<Celebration> {
            let kind: String = r.try_get("kind")?;
            let raw_date: String = r.try_get("date")?;
            let (date, zodiac) = if kind == "birthday" {
                birthday_label(&raw_date)
            } else {
                (raw_date, None)
            };
            Ok(Celebration {
                id: r.try_get("id")?,
                kind,
                name: r.try_get("name")?,
                position: r.try_get("position")?,
                division: r.try_get("division")?,
                years: r.try_get("years")?,
                date,
                zodiac,
                greeting: r.try_get("greeting")?,
                status: r.try_get("status")?,
                image_url: None,
            })
        })
        .collect::<laravel::Result<Vec<_>>>()?;
    for item in items
        .iter_mut()
        .filter(|item| item.kind == "anniversary" && item.greeting.is_some())
    {
        for extension in ["png", "jpg"] {
            let path = format!("storage/work_anniversary/{}_{year}.{extension}", item.id);
            if storage::exists(&path).await? {
                item.image_url = Some(format!("/ajax/secure_file.php?path={path}"));
                break;
            }
        }
    }
    Ok(Celebrations { date_key, year, items })
}

fn birthday_label(value: &str) -> (String, Option<String>) {
    use chrono::{Datelike, NaiveDate};
    let Ok(date) = NaiveDate::parse_from_str(value, "%Y-%m-%d") else {
        return (value.to_owned(), None);
    };
    let days = ["Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu", "Minggu"];
    let months = [
        "Januari",
        "Februari",
        "Maret",
        "April",
        "Mei",
        "Juni",
        "Juli",
        "Agustus",
        "September",
        "Oktober",
        "November",
        "Desember",
    ];
    let md = date.month() * 100 + date.day();
    let zodiac = match md {
        321..=419 => "Aries",
        420..=520 => "Taurus",
        521..=620 => "Gemini",
        621..=722 => "Cancer",
        723..=822 => "Leo",
        823..=922 => "Virgo",
        923..=1022 => "Libra",
        1023..=1121 => "Scorpio",
        1122..=1221 => "Sagittarius",
        1222..=1231 | 101..=119 => "Capricorn",
        120..=218 => "Aquarius",
        _ => "Pisces",
    };
    (
        format!(
            "{}, {} {} {}",
            days[date.weekday().num_days_from_monday() as usize],
            date.day(),
            months[date.month0() as usize],
            date.year()
        ),
        Some(zodiac.into()),
    )
}

pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Json<Celebrations>> {
    Ok(Json(visible(&user).await?))
}

fn division_label(division: Option<&str>) -> String {
    let raw = division.unwrap_or("").trim();
    match crate::http::middleware::normalize_division(raw).as_str() {
        "" => "-".into(),
        "medis" => "Medis".into(),
        "executive" => "Executive".into(),
        "secretary" => "Secretary".into(),
        "human capital" => "Human Capital".into(),
        "human resource" => "Human Resource".into(),
        "disciplinary committee" => "Disciplinary Committee".into(),
        "general affair" => "General Affair".into(),
        "medical affair" => "Medical Affair".into(),
        "forensic" => "Forensic".into(),
        _ => raw.into(),
    }
}

pub async fn legacy_birthdays(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Json<serde_json::Value>> {
    limit_notices("birthday", user.id as i32, 20).await?;
    crate::jobs::birthday_messages::dispatch_evening().await?;
    let celebrations = visible(&user).await?;
    let items: Vec<_> = celebrations
        .items
        .iter()
        .filter(|item| item.kind == "birthday")
        .map(|item| {
            json!({
                "id": item.id, "name": item.name,
                "position": super::staff_search::position_label(item.position.as_deref()),
                "division": division_label(item.division.as_deref()),
                "zodiac": item.zodiac, "birthday_label": item.date,
                "age": item.years, "turning_age": item.years
            })
        })
        .collect();
    Ok(Json(
        json!({"success": true, "date_key": celebrations.date_key, "items": items}),
    ))
}

#[laravel::query]
pub struct AnniversaryQuery {
    mode: Option<String>,
    user_id: Option<i32>,
}

pub async fn legacy_anniversaries(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<AnniversaryQuery>,
) -> laravel::Result<Json<serde_json::Value>> {
    limit_notices("anniversary", user.id as i32, 10).await?;
    if query.mode.as_deref() == Some("generate") {
        laravel::abort!(405);
    }
    let celebrations = visible(&user).await?;
    let mut items = Vec::new();
    let mut pending = Vec::new();
    for item in celebrations.items.iter().filter(|item| item.kind == "anniversary") {
        if item.greeting.as_ref().is_none_or(|g| g.trim().chars().count() < 2400) {
            pending.push(json!({"id": item.id}));
            continue;
        }
        let id = item.id;
        let dates = db::query!("SELECT COALESCE(TO_CHAR(tanggal_lahir_ic,'YYYY-MM-DD'),'') AS birth, COALESCE(TO_CHAR(tanggal_masuk,'YYYY-MM-DD'),'') AS joined FROM user_rh WHERE id={id}")
            .select_one().await?.unwrap();
        let seed = crc32fast::hash(
            format!(
                "{}|{}",
                dates.try_get::<String>("birth")?,
                dates.try_get::<String>("joined")?
            )
            .as_bytes(),
        )
        .to_string();
        items.push(
            json!({"id":id,"name":item.name,"position":super::staff_search::position_label(item.position.as_deref()),
            "division":division_label(item.division.as_deref()),
            "years":item.years,"greeting":item.greeting,"image_url":item.image_url.as_deref().unwrap_or(""),"music_seed":seed}),
        );
    }
    Ok(Json(
        json!({"success":true,"year":celebrations.year,"date_key":celebrations.date_key,"items":items,"pending":pending}),
    ))
}

pub async fn legacy_generate_anniversary(
    Authenticated(user): Authenticated<UserRh>,
    Query(query): Query<AnniversaryQuery>,
) -> laravel::Result<Json<serde_json::Value>> {
    limit_notices("anniversary", user.id as i32, 10).await?;
    limit_notices("anniversary-generation", user.id as i32, 50).await?;
    if query.mode.as_deref() != Some("generate") {
        laravel::abort!(400);
    }
    let Some(id) = query.user_id.filter(|id| *id > 0) else {
        laravel::abort!(400);
    };
    let Json(result) = queue_anniversary(&user, id).await?;
    Ok(Json(
        json!({"success":true,"queued":true,"job_id":result["job_id"],"status":result["status"]}),
    ))
}

async fn limit_notices(kind: &str, user_id: i32, requests: u32) -> laravel::Result<()> {
    let key = format!("celebration-{kind}:{user_id}");
    let limit = Limit::per_minute(requests);
    rate_limit::check(&key, limit).await??;
    rate_limit::hit(&key, limit).await?;
    Ok(())
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i32>,
) -> laravel::Result<Json<serde_json::Value>> {
    queue_anniversary(&user, id).await
}

async fn queue_anniversary(user: &UserRh, id: i32) -> laravel::Result<Json<serde_json::Value>> {
    let celebrations = visible(user).await?;
    let Some(item) = celebrations
        .items
        .iter()
        .find(|item| item.id == id && item.kind == "anniversary")
    else {
        laravel::abort!(404);
    };
    if item.greeting.is_some() || matches!(item.status.as_deref(), Some("queued" | "running")) {
        return Ok(Json(json!({"status": "existing"})));
    }
    let settings = db::query!(
        "SELECT is_enabled,ai_max_queue_size,daily_request_limit FROM system_ai_settings ORDER BY id LIMIT 1"
    )
    .select_one()
    .await?;
    let Some(settings) = settings else {
        invalid!(id => "Konfigurasi AI belum tersedia.");
    };
    let enabled: bool = db::query!("SELECT COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='all_external_apis'),1)=1 AND COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='ai_providers'),1)=1 AS enabled")
        .select_one().await?.unwrap().try_get("enabled")?;
    if !enabled || settings.try_get::<i16>("is_enabled")? != 1 {
        invalid!(id => "Layanan AI sedang dinonaktifkan.");
    }
    let requester = user.id as i32;
    let counts = db::query!(r#"SELECT count(*) FILTER (WHERE status IN ('queued','running')) AS active,
        count(*) FILTER (WHERE requester_id = {requester} AND queued_at >= ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date)::timestamp) AS today
        FROM system_ai_request_queue"#).select_one().await?.unwrap();
    let capacity = settings.try_get::<i32>("ai_max_queue_size")?;
    let daily = settings.try_get::<i32>("daily_request_limit")?;
    if (capacity > 0 && counts.try_get::<i64>("active")? >= i64::from(capacity))
        || (daily > 0 && counts.try_get::<i64>("today")? >= i64::from(daily))
    {
        invalid!(id => "Batas antrean atau penggunaan AI hari ini tercapai.");
    }
    let year = celebrations.year;
    let refs = json!({"user_id": id, "year": year}).to_string();
    let hash = Sha256::digest(format!("work_anniversary:{id}:{year}").as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let row = db::query!(
        r#"INSERT INTO system_ai_request_queue
        (job_type,requester_id,feature_label,references_json,dedupe_key,active_dedupe_key)
        VALUES ('work_anniversary_generate',{requester},'Apresiasi masa kerja',{refs},{hash},{hash})
        ON CONFLICT (active_dedupe_key) DO NOTHING RETURNING id"#
    )
    .select_one()
    .await?;
    if let Some(row) = row {
        let request_id: i64 = row.try_get("id")?;
        if (GenerateWorkAnniversary {
            request_id,
            user_id: id,
            year,
        })
        .dispatch()
        .on_queue("interviews")
        .await
        .is_err()
        {
            db::query!("UPDATE system_ai_request_queue SET status='failed',active_dedupe_key=NULL,completed_at=CURRENT_TIMESTAMP,error_message='Antrean tidak tersedia.' WHERE id={request_id}").statement().await?;
            invalid!(id => "Antrean apresiasi tidak tersedia.");
        }
        return Ok(Json(json!({"status": "queued", "job_id": request_id})));
    }
    Ok(Json(json!({"status": "existing"})))
}

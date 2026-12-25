use std::time::Duration;

use chrono::{Datelike, NaiveDate, Weekday};
use laravel::db;
use laravel::http::client;
use laravel::queue::{Queueable, job};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::http::handlers::roxy_chat;

#[derive(Queueable)]
pub struct SendBirthdayMessage {
    pub request_id: i64,
    pub user_id: i32,
    pub date_key: String,
}

struct Activity {
    sales: i64,
    days: i64,
    status: String,
    points: i64,
}

impl Activity {
    fn summary(&self) -> &'static str {
        if self.sales >= 120 || self.days >= 35 {
            "Aktivitas farmasimu sangat aktif dan konsisten"
        } else if self.sales >= 45 || self.days >= 18 {
            "Kamu rutin berkontribusi dalam aktivitas farmasi"
        } else if self.sales > 0 || self.days > 0 {
            "Kamu turut terlibat dalam aktivitas farmasi"
        } else if self.status.eq_ignore_ascii_case("online") {
            "Kamu sedang aktif memantau farmasi"
        } else {
            "Terima kasih atas kebersamaanmu dengan tim"
        }
    }
}

fn birth_context(birth: NaiveDate) -> String {
    let weekday = match birth.weekday() {
        Weekday::Mon => "Senin",
        Weekday::Tue => "Selasa",
        Weekday::Wed => "Rabu",
        Weekday::Thu => "Kamis",
        Weekday::Fri => "Jumat",
        Weekday::Sat => "Sabtu",
        Weekday::Sun => "Minggu",
    };
    let day = birth.month() * 100 + birth.day();
    let zodiac = match day {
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
    format!("Hari lahirmu {weekday} dengan zodiak {zodiac}. ")
}

fn day_character(birth: NaiveDate) -> &'static str {
    match birth.weekday() {
        Weekday::Mon => "rapi memulai dan cepat menata arah",
        Weekday::Tue => "tegas dan berani mengambil langkah",
        Weekday::Wed => "adaptif dan komunikatif",
        Weekday::Thu => "tenang dan menjaga stabilitas tim",
        Weekday::Fri => "hangat dan reflektif",
        Weekday::Sat => "ulet dan kuat menjalani proses",
        Weekday::Sun => "ceria dan mudah membuat orang nyaman",
    }
}

fn family_reading(name: &str) -> String {
    let Some(last) = name.split_whitespace().last() else {
        return String::new();
    };
    let lower = last.to_lowercase();
    let reading = if lower.chars().count() >= 8 {
        "teliti dan tahan menjalani proses"
    } else {
        match lower.chars().last() {
            Some('a') => "hangat dan terbuka",
            Some('i') => "sigap dan praktis",
            Some('u') => "tenang dan sabar",
            Some('n') => "stabil dan dapat diandalkan",
            Some('r') => "tegas dan menjaga standar",
            _ => "kalem dan teguh memegang komitmen",
        }
    };
    format!(" Nama belakang {last} memberi kesan {reading}.")
}

#[job(retry_for = 1.days(), max_errors = 3)]
impl SendBirthdayMessage {
    fn middleware(&self) -> impl laravel::queue::IntoMiddleware {
        crate::jobs::ai_queue::wait_for_turn(self.request_id)
    }
    pub async fn handle(self) -> laravel::Result<()> {
        let request = self.request_id;
        let claimed = crate::actions::ai_queue::claim(
            request,
            "birthday_message",
            120,
            Some(self.user_id),
            Some(("date_key", self.date_key.clone())),
        )
        .await?;
        if claimed.is_none() {
            return Ok(());
        }
        let result = self.send_at(None).await;
        let status = if result.is_ok() { "completed" } else { "failed" };
        db::query!("UPDATE system_ai_request_queue SET status={status},completed_at=CURRENT_TIMESTAMP,active_dedupe_key=NULL WHERE id={request}")
            .statement().await?;
        result
    }

    pub async fn send_at(&self, clock: Option<&str>) -> laravel::Result<()> {
        let user = self.user_id;
        let date = &self.date_key;
        let row = db::query!(r#"SELECT full_name, tanggal_lahir_ic::text AS birth_date, EXTRACT(YEAR FROM {date}::date)::integer - EXTRACT(YEAR FROM tanggal_lahir_ic)::integer AS age
            FROM user_rh WHERE id={user} AND is_active=1
            AND TO_CHAR(tanggal_lahir_ic,'MM-DD')=TO_CHAR({date}::date,'MM-DD')
            AND {date}::date=(coalesce({clock}::timestamptz,CURRENT_TIMESTAMP) AT TIME ZONE 'Asia/Jakarta')::date
            AND EXTRACT(HOUR FROM coalesce({clock}::timestamptz,CURRENT_TIMESTAMP) AT TIME ZONE 'Asia/Jakarta') >= 19"#)
            .select_one().await?;
        let Some(row) = row else { return Ok(()) };
        let name: String = row.try_get("full_name")?;
        let age: i32 = row.try_get("age")?;
        let birth: String = row.try_get("birth_date")?;
        let birth = NaiveDate::parse_from_str(&birth, "%Y-%m-%d").ok();
        let activity = self.activity(clock).await?;
        let hospital = crate::http::unit_scope::hospital_name();
        let fallback = format!(
            "Selamat ulang tahun ke-{age}, {name}. Terima kasih atas kontribusimu untuk tim {hospital} Hospital. {}. {}Semoga selalu sehat, tetap semangat bekerja, dan menemukan banyak kebahagiaan di tahun yang baru.{}",
            activity.summary(),
            birth.map(birth_context).unwrap_or_default()
                + &birth
                    .map(|d| format!("Kesan hari lahirmu adalah {0}. ", day_character(d)))
                    .unwrap_or_default(),
            family_reading(&name)
        );
        let message = self
            .generate(&name, age, &activity, birth)
            .await
            .unwrap_or(None)
            .unwrap_or(fallback);
        let title = format_title(age);
        db::transaction(async |tx| {
            db::query!(tx, "SELECT pg_advisory_xact_lock(875321905, {user})").statement().await?;
            db::query!(tx, r#"INSERT INTO user_inbox (user_id,title,message,type,is_read,created_at)
                SELECT {user},{title},{message},'birthday_evening',0,coalesce({clock}::timestamptz,CURRENT_TIMESTAMP) AT TIME ZONE 'Asia/Jakarta'
                WHERE NOT EXISTS (SELECT 1 FROM user_inbox WHERE user_id={user} AND type='birthday_evening' AND created_at::date={date}::date)"#)
                .statement().await?;
            Ok(())
        }).await
    }

    async fn activity(&self, clock: Option<&str>) -> laravel::Result<Activity> {
        let user = self.user_id;
        let row = db::query!(
            r#"SELECT count(*) AS sales, count(DISTINCT created_at::date) AS days,
            coalesce((SELECT status FROM user_farmasi_status WHERE user_id={user}),'unknown') AS status,
            coalesce((SELECT sum(total_points) FROM disciplinary_cases WHERE subject_user_id={user}),0)::bigint AS points
            FROM sales WHERE medic_user_id={user}
            AND created_at >= (coalesce({clock}::timestamptz,CURRENT_TIMESTAMP) AT TIME ZONE 'Asia/Jakarta') - INTERVAL '90 days'
            AND created_at <= (coalesce({clock}::timestamptz,CURRENT_TIMESTAMP) AT TIME ZONE 'Asia/Jakarta')"#
        )
        .select_one()
        .await?
        .unwrap();
        Ok(Activity {
            sales: row.try_get("sales")?,
            days: row.try_get("days")?,
            status: row.try_get("status")?,
            points: row.try_get("points")?,
        })
    }

    async fn generate(
        &self,
        name: &str,
        age: i32,
        activity: &Activity,
        birth: Option<NaiveDate>,
    ) -> laravel::Result<Option<String>> {
        let settings = db::query!(r#"SELECT provider,is_enabled,gemini_api_key,custom_api_key,custom_base_url,default_model,custom_default_model,timeout_seconds
            FROM system_ai_settings ORDER BY id LIMIT 1"#).select_one().await?;
        let Some(settings) = settings else { return Ok(None) };
        let enabled: bool = db::query!("SELECT coalesce((SELECT is_enabled FROM system_api_controls WHERE control_key='all_external_apis'),1)=1 AND coalesce((SELECT is_enabled FROM system_api_controls WHERE control_key='ai_providers'),1)=1 AS enabled")
            .select_one().await?.unwrap().try_get("enabled")?;
        if !enabled || settings.try_get::<i16>("is_enabled")? != 1 {
            return Ok(None);
        }
        let provider: String = settings.try_get("provider")?;
        let gemini = provider == "gemini";
        if !gemini && provider != "openai_compatible" {
            return Ok(None);
        }
        let Some(key) =
            roxy_chat::key_value(settings.try_get(if gemini { "gemini_api_key" } else { "custom_api_key" })?)
        else {
            return Ok(None);
        };
        let model = settings
            .try_get::<Option<String>>(if gemini {
                "default_model"
            } else {
                "custom_default_model"
            })?
            .unwrap_or_default();
        if !roxy_chat::valid_provider_model(&model) || (gemini && model.contains('/')) {
            return Ok(None);
        }
        let base = if gemini {
            "https://generativelanguage.googleapis.com/v1beta".to_owned()
        } else {
            let raw: Option<String> = settings.try_get("custom_base_url")?;
            let Some(base) = raw.as_deref().and_then(roxy_chat::allowed_url) else {
                return Ok(None);
            };
            if url::Url::parse(&base).is_ok_and(|u| u.path() == "/") {
                format!("{base}/v1")
            } else {
                base
            }
        };
        let timeout = Duration::from_secs(settings.try_get::<i32>("timeout_seconds")?.clamp(5, 120) as u64);
        let hospital = crate::http::unit_scope::hospital_name();
        let prompt = format!(
            "Tulis ucapan ulang tahun ke-{age} untuk {name}, staf {hospital} Hospital, dalam bahasa Indonesia. Buat 3-4 kalimat hangat dan profesional, sertakan semangat kerja dan hidup. Konteks kelahiran: {} Aktivitas: {}. Transaksi 90 hari: {}, hari aktif: {}, status farmasi: {}, poin disiplin: {}. Gunakan konteks untuk memahami situasi, jangan menyebut poin disiplin atau mengarang fakta pribadi. Balas JSON {{\"message\":\"...\"}}.",
            birth.map(birth_context).unwrap_or_default() + &family_reading(name),
            activity.summary(),
            activity.sales,
            activity.days,
            activity.status,
            activity.points
        );
        let response = if gemini {
            client::post(&format!("{base}/models/{model}:generateContent")).header("x-goog-api-key",&key).timeout(timeout)
                .json(json!({"contents":[{"parts":[{"text":prompt}]}],"generationConfig":{"responseMimeType":"application/json"}})).await
        } else {
            client::post(&format!("{base}/chat/completions"))
                .token(&key)
                .timeout(timeout)
                .json(json!({"model":model,"messages":[{"role":"user","content":prompt}]}))
                .await
        };
        let Ok(response) = response else { return Ok(None) };
        if !response.status().is_success() {
            return Ok(None);
        }
        let body: Value = response.json().unwrap_or(Value::Null);
        let message = body
            .pointer(if gemini {
                "/candidates/0/content/parts/0/text"
            } else {
                "/choices/0/message/content"
            })
            .and_then(Value::as_str)
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
            .and_then(|v| {
                v.get("message")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| (20..=4000).contains(&s.len()))
                    .map(str::to_owned)
            });
        Ok(message)
    }
}

fn format_title(age: i32) -> String {
    format!("Ucapan Ulang Tahun ke-{age}")
}

pub async fn queue_for_evening(clock: Option<&str>) -> laravel::Result<Vec<(i64, i32, String)>> {
    db::transaction(async |tx| {
        db::query!(tx, "SELECT pg_advisory_xact_lock(875321906)").statement().await?;
        let rows = db::query!(tx, r#"WITH local AS (
            SELECT (coalesce({clock}::timestamptz,CURRENT_TIMESTAMP) AT TIME ZONE 'Asia/Jakarta')::date AS day,
                   EXTRACT(HOUR FROM coalesce({clock}::timestamptz,CURRENT_TIMESTAMP) AT TIME ZONE 'Asia/Jakarta') AS hour)
            SELECT u.id, TO_CHAR(local.day,'YYYY-MM-DD') AS date_key
            FROM user_rh u CROSS JOIN local
            WHERE local.hour >= 19 AND u.is_active=1
              AND TO_CHAR(u.tanggal_lahir_ic,'MM-DD')=TO_CHAR(local.day,'MM-DD')
              AND NOT EXISTS (SELECT 1 FROM user_inbox i WHERE i.user_id=u.id
                  AND i.type='birthday_evening' AND i.created_at::date=local.day)
              AND NOT EXISTS (SELECT 1 FROM system_ai_request_queue q
                  WHERE q.job_type='birthday_message' AND q.status IN ('queued','running')
                    AND q.references_json::jsonb->>'user_id'=u.id::text
                    AND q.references_json::jsonb->>'date_key'=TO_CHAR(local.day,'YYYY-MM-DD')
                    AND q.queued_at > CURRENT_TIMESTAMP - INTERVAL '15 minutes')
            ORDER BY u.id"#).select().await?;
        let mut requests = Vec::new();
        for row in rows {
            let user: i32 = row.try_get("id")?;
            let date: String = row.try_get("date_key")?;
            let hash = Sha256::digest(format!("birthday:{user}:{date}").as_bytes())
                .iter().map(|b| format!("{b:02x}")).collect::<String>();
            db::query!(tx, "UPDATE system_ai_request_queue SET status='failed',active_dedupe_key=NULL,completed_at=CURRENT_TIMESTAMP WHERE active_dedupe_key={hash} AND status IN ('queued','running') AND queued_at <= CURRENT_TIMESTAMP - INTERVAL '15 minutes'").statement().await?;
            let refs = serde_json::json!({"user_id":user,"date_key":date}).to_string();
            let inserted = db::query!(tx, r#"INSERT INTO system_ai_request_queue
                (job_type,requester_id,feature_label,references_json,dedupe_key,active_dedupe_key)
                VALUES ('birthday_message',{user},'Ucapan ulang tahun',{refs},{hash},{hash})
                ON CONFLICT (active_dedupe_key) DO NOTHING RETURNING id"#).select_one().await?;
            if let Some(inserted) = inserted {
                requests.push((inserted.try_get::<i64>("id")?,user,date));
            }
        }
        Ok(requests)
    }).await
}

pub async fn dispatch_evening() -> laravel::Result<usize> {
    let requests = queue_for_evening(None).await?;
    let count = requests.len();
    for (request_id, user_id, date_key) in requests {
        if (SendBirthdayMessage {
            request_id,
            user_id,
            date_key,
        })
        .dispatch()
        .on_queue("interviews")
        .await
        .is_err()
        {
            db::query!("UPDATE system_ai_request_queue SET status='failed',active_dedupe_key=NULL,completed_at=CURRENT_TIMESTAMP WHERE id={request_id}")
                .statement().await?;
        }
    }
    Ok(count)
}

use std::time::{Duration, Instant};

use laravel::db;
use laravel::http::client;
use laravel::queue::{Queueable, job};
use laravel::storage;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::http::handlers::roxy_chat;

#[derive(Queueable)]
pub struct GenerateWorkAnniversary {
    pub request_id: i64,
    pub user_id: i32,
    pub year: i32,
}

#[job(retry_for = 1.days(), max_errors = 3)]
impl GenerateWorkAnniversary {
    fn middleware(&self) -> impl laravel::queue::IntoMiddleware {
        crate::jobs::ai_queue::wait_for_turn(self.request_id)
    }
    pub async fn handle(self) -> laravel::Result<()> {
        let request_id = self.request_id;
        let claimed = crate::actions::ai_queue::claim(
            request_id,
            "work_anniversary_generate",
            120,
            None,
            Some(("user_id", self.user_id.to_string())),
        )
        .await?;
        let Some(claimed) = claimed else {
            return Ok(());
        };
        let requester = claimed.requester_id;
        let result = self.generate(requester).await;
        match result {
            Ok(true) => {
                db::query!("UPDATE system_ai_request_queue SET status='completed',completed_at=CURRENT_TIMESTAMP,active_dedupe_key=NULL WHERE id={request_id}").statement().await?;
            }
            Ok(false) | Err(_) => {
                db::query!("UPDATE system_ai_request_queue SET status='failed',completed_at=CURRENT_TIMESTAMP,active_dedupe_key=NULL,error_message='Apresiasi gagal dibuat. Periksa konfigurasi AI dan coba lagi.' WHERE id={request_id}").statement().await?;
            }
        }
        Ok(())
    }

    async fn generate(&self, requester: i32) -> laravel::Result<bool> {
        let id = self.user_id;
        let year = self.year;
        let row = db::query!(r#"SELECT u.full_name,u.position,u.division,
              EXTRACT(YEAR FROM (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'))::integer - EXTRACT(YEAR FROM u.tanggal_masuk)::integer AS years
            FROM user_rh u JOIN user_rh requester ON requester.id={requester}
            WHERE u.id={id} AND u.is_active=1 AND requester.is_active=1 AND requester.is_verified=1
              AND LOWER(COALESCE(u.unit_code,'roxwood'))=LOWER(COALESCE(requester.unit_code,'roxwood'))
              AND EXTRACT(YEAR FROM (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'))::integer={year}
              AND TO_CHAR(u.tanggal_masuk,'MM-DD')=TO_CHAR(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta','MM-DD')
              AND u.tanggal_masuk <= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - INTERVAL '1 year'
              AND NOT EXISTS (SELECT 1 FROM work_anniversary_greetings g WHERE g.user_id=u.id AND g.anniversary_year={year} AND CHAR_LENGTH(TRIM(g.greeting)) >= 2400)"#)
            .select_one().await?;
        let Some(row) = row else {
            return Ok(false);
        };
        let name: String = row.try_get("full_name")?;
        let position = row.try_get::<Option<String>>("position")?.unwrap_or_default();
        let division = row.try_get::<Option<String>>("division")?.unwrap_or_default();
        let years: i32 = row.try_get("years")?;
        let settings = db::query!("SELECT provider,is_enabled,gemini_api_key,custom_api_key,custom_base_url,default_model,custom_default_model,timeout_seconds,max_output_tokens FROM system_ai_settings ORDER BY id LIMIT 1")
            .select_one().await?;
        let Some(settings) = settings else {
            return Ok(false);
        };
        let enabled: bool = db::query!("SELECT COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='all_external_apis'),1)=1 AND COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='ai_providers'),1)=1 AS enabled")
            .select_one().await?.unwrap().try_get("enabled")?;
        if !enabled || settings.try_get::<i16>("is_enabled")? != 1 {
            return Ok(false);
        }
        let provider: String = settings.try_get("provider")?;
        let gemini = provider == "gemini";
        if !gemini && provider != "openai_compatible" {
            return Ok(false);
        }
        let Some(key) =
            roxy_chat::key_value(settings.try_get(if gemini { "gemini_api_key" } else { "custom_api_key" })?)
        else {
            return Ok(false);
        };
        let model = settings
            .try_get::<Option<String>>(if gemini {
                "default_model"
            } else {
                "custom_default_model"
            })?
            .unwrap_or_default();
        if !roxy_chat::valid_provider_model(&model) || (gemini && model.contains('/')) {
            return Ok(false);
        }
        let base = if gemini {
            "https://generativelanguage.googleapis.com/v1beta".to_owned()
        } else {
            let raw: Option<String> = settings.try_get("custom_base_url")?;
            let Some(base) = raw.as_deref().and_then(roxy_chat::allowed_url) else {
                return Ok(false);
            };
            if url::Url::parse(&base).is_ok_and(|u| u.path() == "/") {
                format!("{base}/v1")
            } else {
                base
            }
        };
        let facts = anniversary_facts(id, year).await?;
        let hospital = crate::http::unit_scope::hospital_name();
        let prompt = format!(
            "Tulis cerita apresiasi masa kerja berbahasa Indonesia yang hangat dan personal untuk {name}, jabatan {position}, divisi {division}, genap {years} tahun bergabung di {hospital} Hospital. Buat sekitar 900–1200 kata dalam 10–14 paragraf. Gunakan fakta yang tersedia tentang perjalanan karier, transaksi dan sesi farmasi, cuti yang disetujui, serta judul dokumen. Jangan mengarang kegiatan, sifat, prestasi, alasan atau pendapatan. Sebut nilai bagian staf sebagai estimasi. Lewati fakta yang kosong. Akhiri dengan apresiasi dan harapan untuk jenjang berikutnya sesuai jalur profesi. Kembalikan JSON dengan greeting berisi ucapan dan image_prompt berisi deskripsi pemandangan simbolis inspiratif berdasarkan fakta, tanpa teks, logo, atau identitas medis. Data: {facts}"
        );
        let timeout = Duration::from_secs(settings.try_get::<i32>("timeout_seconds")?.clamp(5, 120) as u64);
        let max = settings.try_get::<i32>("max_output_tokens")?.clamp(128, 8192);
        let started = Instant::now();
        let response = if gemini {
            client::post(&format!("{base}/models/{model}:generateContent"))
                .header("x-goog-api-key", &key)
                .timeout(timeout)
                .json(json!({"contents":[{"role":"user","parts":[{"text":prompt}]}],"generationConfig":{"maxOutputTokens":max,"responseMimeType":"application/json"}}))
                .await
        } else {
            client::post(&format!("{base}/chat/completions"))
                .token(&key)
                .timeout(timeout)
                .json(json!({"model":model,"messages":[{"role":"user","content":prompt}],"max_tokens":max,"response_format":{"type":"json_object"}}))
                .await
        };
        let (status, body) = match response {
            Ok(r) => (r.status().as_u16() as i32, r.json::<Value>().ok()),
            Err(_) => (0, None),
        };
        let body = body.unwrap_or(Value::Null);
        let result = body
            .pointer(if gemini {
                "/candidates/0/content/parts/0/text"
            } else {
                "/choices/0/message/content"
            })
            .and_then(Value::as_str)
            .and_then(anniversary_response);
        let answer = result.as_ref().map(|(greeting, _)| greeting.as_str());
        let success: i16 = if (200..300).contains(&status) && answer.is_some() {
            1
        } else {
            0
        };
        let hash = Sha256::digest(prompt.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let elapsed = started.elapsed().as_millis().min(i32::MAX as u128) as i32;
        db::query!("INSERT INTO system_ai_request_logs (feature_key,provider,model_name,request_hash,http_status,latency_ms,success_flag,created_by) VALUES ('work_anniversary',{provider},{model},{hash},{status},{elapsed},{success},{requester})").statement().await?;
        let Some((answer, image_prompt)) = result.filter(|_| success == 1) else {
            return Ok(false);
        };
        db::query!("INSERT INTO work_anniversary_greetings (user_id,anniversary_year,greeting) VALUES ({id},{year},{answer}) ON CONFLICT (user_id,anniversary_year) DO UPDATE SET greeting=EXCLUDED.greeting WHERE CHAR_LENGTH(TRIM(work_anniversary_greetings.greeting)) < 2400")
            .statement().await?;
        if gemini {
            let _ = generate_anniversary_image(id, year, &image_prompt, &key, timeout).await;
        }
        Ok(true)
    }
}

async fn anniversary_facts(id: i32, year: i32) -> laravel::Result<String> {
    let row = db::query!(r#"
        WITH period AS (
            SELECT (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date AS finish,
                   ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - INTERVAL '1 year' + INTERVAL '1 day')::date AS start
        )
        SELECT jsonb_build_object(
            'nama',u.full_name,'jabatan',u.position,'divisi',u.division,
            'tanggal_bergabung',u.tanggal_masuk,'tahun_masa_kerja',{year} - EXTRACT(YEAR FROM u.tanggal_masuk)::integer,
            'periode_mulai',p.start,'periode_selesai',p.finish,'tanggal_lahir',u.tanggal_lahir_ic,
            'usia',EXTRACT(YEAR FROM AGE(p.finish,u.tanggal_lahir_ic))::integer,
            'kunjungan_farmasi_terakhir',u.last_farmasi_web_login_at,
            'transaksi_farmasi',s.total,'nilai_transaksi',s.revenue,'estimasi_bagian_staf',FLOOR(s.revenue * 0.4),
            'sesi_farmasi',f.total,'detik_online_farmasi',f.seconds,
            'riwayat_jabatan',jsonb_build_object('paramedis',u.tanggal_naik_paramedic,
                'co_assistant',u.tanggal_naik_co_asst,'dokter',u.tanggal_naik_dokter,
                'spesialis',u.tanggal_naik_dokter_spesialis,'manajemen',u.tanggal_join_manager,
                'gelar_spesialis',u.specialist_degrees),
            'cuti_disetujui',coalesce((
                SELECT jsonb_agg(jsonb_build_object('mulai',c.start_date,'selesai',coalesce(c.actual_end_date,c.end_date),
                    'hari',coalesce(nullif(c.actual_days_used,0),c.days_total),'alasan_ic',c.reason_ic,
                    'alasan_ooc',c.reason_ooc,'balasan',c.manager_approval_reply) ORDER BY c.start_date)
                FROM cuti_requests c WHERE c.user_id=u.id AND c.status='approved'
                  AND c.start_date<=p.finish AND coalesce(c.actual_end_date,c.end_date)>=p.start
            ),'[]'::jsonb),
            'dokumen',coalesce((
                SELECT jsonb_agg(to_jsonb(d) ORDER BY d.created_at) FROM (
                    SELECT title,division,created_at FROM document_files
                    WHERE uploaded_by=u.id AND unit_code=coalesce(u.unit_code,'roxwood')
                      AND created_at::date BETWEEN p.start AND p.finish ORDER BY created_at LIMIT 30
                ) d
            ),'[]'::jsonb)
        )::text AS facts
        FROM user_rh u CROSS JOIN period p
        CROSS JOIN LATERAL (SELECT count(*) AS total,coalesce(sum(price),0) AS revenue FROM sales
            WHERE medic_user_id=u.id AND coalesce(unit_code,'roxwood')=coalesce(u.unit_code,'roxwood')
              AND created_at::date BETWEEN p.start AND p.finish) s
        CROSS JOIN LATERAL (SELECT count(*) AS total,coalesce(sum(duration_seconds),0) AS seconds
            FROM user_farmasi_sessions WHERE user_id=u.id AND session_start::date BETWEEN p.start AND p.finish) f
        WHERE u.id={id}
    "#).select_one().await?;
    Ok(row.and_then(|r| r.try_get::<String>("facts").ok()).unwrap_or_default())
}

fn anniversary_response(raw: &str) -> Option<(String, String)> {
    let cleaned = raw
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();
    let data: Value = serde_json::from_str(cleaned).ok()?;
    let greeting = data.get("greeting")?.as_str()?.trim();
    let image_prompt = data.get("image_prompt")?.as_str()?.trim();
    if !(2400..=20000).contains(&greeting.chars().count())
        || image_prompt.is_empty()
        || image_prompt.chars().count() > 4000
    {
        return None;
    }
    Some((greeting.to_owned(), image_prompt.to_owned()))
}

async fn generate_anniversary_image(
    id: i32,
    year: i32,
    prompt: &str,
    key: &str,
    timeout: Duration,
) -> laravel::Result<()> {
    use base64::Engine;
    let response = client::post(
        "https://generativelanguage.googleapis.com/v1beta/models/gemini-3.1-flash-image:generateContent",
    )
    .header("x-goog-api-key", key)
    .timeout(timeout)
    .json(json!({"contents":[{"parts":[{"text":prompt}]}],"generationConfig":{"responseModalities":["TEXT","IMAGE"]}}))
    .await;
    let Ok(response) = response else {
        return Ok(());
    };
    if !response.status().is_success() {
        return Ok(());
    }
    let Ok(body) = response.json::<Value>() else {
        return Ok(());
    };
    let Some(parts) = body.pointer("/candidates/0/content/parts").and_then(Value::as_array) else {
        return Ok(());
    };
    for part in parts {
        let Some(inline) = part.get("inlineData").or_else(|| part.get("inline_data")) else {
            continue;
        };
        let mime = inline
            .get("mimeType")
            .or_else(|| inline.get("mime_type"))
            .and_then(Value::as_str);
        let extension = match mime {
            Some("image/png") => "png",
            Some("image/jpeg") => "jpg",
            _ => continue,
        };
        let Some(data) = inline
            .get("data")
            .and_then(Value::as_str)
            .filter(|s| s.len() <= 12 * 1024 * 1024)
        else {
            continue;
        };
        let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(data) else {
            continue;
        };
        let expected = if extension == "png" {
            image::ImageFormat::Png
        } else {
            image::ImageFormat::Jpeg
        };
        if bytes.len() > 8 * 1024 * 1024 || image::guess_format(&bytes).ok() != Some(expected) {
            continue;
        }
        storage::put(&format!("storage/work_anniversary/{id}_{year}.{extension}"), bytes).await?;
        break;
    }
    Ok(())
}

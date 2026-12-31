use super::*;
use chrono::{Datelike, NaiveDate};
use laravel::http::client;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use tokio::sync::OnceCell;

type Advice = Arc<OnceCell<String>>;
static DAILY: LazyLock<Mutex<HashMap<(NaiveDate, [u8; 32]), Advice>>> = LazyLock::new(Default::default);

fn weton(date: NaiveDate) -> (String, u32) {
    let day = date.weekday().num_days_from_monday() as usize;
    let weekday = ["Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu", "Minggu"][day];
    let legi = NaiveDate::from_ymd_opt(1945, 8, 17).unwrap();
    let index = (date - legi).num_days().rem_euclid(5) as usize;
    let market = ["Legi", "Pahing", "Pon", "Wage", "Kliwon"][index];
    let neptu = [4, 3, 7, 8, 6, 9, 5][day] + [5, 9, 7, 4, 8][index];
    (format!("{weekday} {market}"), neptu)
}

fn zodiac(date: NaiveDate) -> &'static str {
    let month = date.month0() as usize;
    let next = date.day() >= [20, 19, 21, 20, 21, 21, 23, 23, 23, 23, 22, 22][month];
    [
        "Capricorn",
        "Aquarius",
        "Pisces",
        "Aries",
        "Taurus",
        "Gemini",
        "Cancer",
        "Leo",
        "Virgo",
        "Libra",
        "Scorpio",
        "Sagitarius",
    ][(month + usize::from(next)) % 12]
}

fn shio(date: NaiveDate) -> Option<&'static str> {
    // Imlek 1900–2100, hari ke-N sejak 1 Januari (Intl Chinese calendar, UTC).
    let boundary = *IMLEK.get((date.year() - 1900) as usize)?;
    let year = date.year() - i32::from(date.ordinal() < u32::from(boundary));
    Some(
        [
            "Tikus", "Kerbau", "Macan", "Kelinci", "Naga", "Ular", "Kuda", "Kambing", "Monyet", "Ayam", "Anjing",
            "Babi",
        ][(year - 1900).rem_euclid(12) as usize],
    )
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(input): Valid<MdtRequest>,
) -> laravel::Result<Json<Value>> {
    require_pharmacy_access(&user).await?;
    require_own_pharmacy_unit(&user, &input.unit)?;
    if std::env::var("EMS_DAILY_ADVICE").as_deref() != Ok("1") {
        laravel::abort!(404);
    }
    let cid = input.citizen_id.trim().to_ascii_uppercase();
    if !cid.bytes().all(|b| b.is_ascii_alphanumeric()) {
        laravel::abort!(422);
    }
    let key = format!("daily-advice:{}", user.id);
    let limit = Limit::per_minute(20);
    rate_limit::check(&key, limit).await??;
    rate_limit::hit(&key, limit).await?;
    let profile = local_consumer_profile(&cid).await?.or_abort(404)?;
    let row=db::query!("SELECT to_char(now() AT TIME ZONE 'Asia/Jakarta','YYYY-MM-DD HH24') AS moment WHERE NOT EXISTS (SELECT 1 FROM system_api_controls WHERE control_key IN ('all_external_apis','ai_providers') AND is_enabled=0)").select_one().await?.or_abort(503)?;
    let moment: String = row.try_get("moment")?;
    let today = NaiveDate::parse_from_str(&moment[..10], "%Y-%m-%d")
        .ok()
        .or_abort(500)?;
    let birth = profile
        .birth_date
        .and_then(|d| d.parse::<NaiveDate>().ok())
        .filter(|d| *d <= today);
    let hash: [u8; 32] = Sha256::digest(format!("{cid}:{birth:?}:{today}")).into();
    let name = profile
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or("Konsumen ini");
    let cell = {
        let mut cache = DAILY.lock().unwrap();
        cache.retain(|(day, _), _| *day == today);
        cache.entry((today, hash)).or_default().clone()
    };
    let advice = cell.get_or_try_init(|| async {
        let (day, daily_neptu) = weton(today);
        let symbols = birth.map(|date| {
            let (market, score) = weton(date);
            format!("{market} {score} {} {}", zodiac(date), shio(date).unwrap_or_default())
        }).unwrap_or_default();
        // Keep the fictional temperament stable while the daily reading changes.
        let seed = Sha256::digest(format!("{cid}:{symbols}"));
        let traits = [
            "pendiam tetapi jeli memperhatikan hal kecil",
            "aktif membuka obrolan dan spontan bercanda",
            "santai dan tidak mudah tersinggung saat bercanda",
            "peka terhadap perubahan nada bicara",
            "tenang dan lebih nyaman berbicara empat mata",
            "terus terang tetapi menghargai pendapat berbeda",
            "ramah meski perlu waktu untuk akrab",
            "antusias bercerita saat merasa didengarkan",
        ];
        let style = traits[seed[0] as usize % traits.len()];
        // Fictional daily draws inspired by omikuji and the 64 Yijing hexagrams.
        let fortune = [
            "mendapat kabar baik dari seseorang yang dirindukan",
            "beruntung saat memulai percakapan baru",
            "menemukan kesempatan untuk berbaikan",
            "mendapat kejutan kecil dari orang terdekat",
            "mengalami sedikit kesialan berupa rencana yang tertunda",
            "menghadapi salah paham karena pesan singkat",
        ][(hash[0] as usize + daily_neptu as usize) % 6];
        let hexagram = 1 + hash[1] % 64;
        let prompt = format!("Inspirasi simbolik internal: {symbols}, {day} {daily_neptu}, {moment} WIB, heksagram Yijing {hexagram}. Tokoh fiktif ini {style} dan hari ini mungkin {fortune}. Sarankan cara teman bicaranya menghadapi sifat itu dalam konteks asmara. Tulis satu frasa perintah 10–20 kata dengan pola '... dan hindari ...', misalnya 'beri dia waktu menjawab dan hindari mendesaknya bercerita'. Mulai dengan kata kerja huruf kecil. Tanpa mengulang sifat, ramalan, nama, simbol, angka atau kata kamu.");
        let action = match generate(&prompt).await {
            Some(text) => text,
            None => generate(&prompt).await.ok_or(())?,
        };
        Ok::<_, ()>(format!("mungkin {style} dan hari ini bisa {fortune}, jadi dalam urusan asmara {action}."))
    }).await.ok().or_abort(503)?;
    Ok(Json(serde_json::json!({"advice":format!("{name} {advice}")})))
}

async fn generate(prompt: &str) -> Option<String> {
    let base = std::env::var("AI_BASE_URL").ok()?;
    if !matches!(base.as_str(), "https://9router.saijaan.my.id/v1" | "http://127.0.0.1:20129/v1") {
        return None;
    }
    let response=client::post(&format!("{base}/chat/completions"))
        .token(&std::env::var("AI_API_KEY").ok()?)
        .timeout(Duration::from_secs(25))
        .json(serde_json::json!({"model":std::env::var("AI_MODEL").ok()?,"messages":[{"role":"system","content":"Balas hanya dengan frasa bahasa Indonesia yang diminta, tanpa pembuka atau tanda baca akhir."},{"role":"user","content":prompt}],"max_tokens":400}))
        .await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let body = response.json::<Value>().ok()?;
    let raw = body.pointer("/choices/0/message/content")?.as_str()?.trim();
    let line = raw.trim_matches(['"', ' ', '*', '.', '!', '?']);
    let lower = line.to_lowercase();
    let hidden = [
        "kamu",
        "anda ",
        "neptu",
        "shio",
        "weton",
        "zodiak",
        "heksagram",
        "yijing",
        "omikuji",
        "legi",
        "pahing",
        "pon ",
        "wage",
        "kliwon",
        "aries",
        "taurus",
        "gemini",
        "cancer",
        "leo",
        "virgo",
        "libra",
        "scorpio",
        "sagitarius",
        "capricorn",
        "aquarius",
        "pisces",
    ];
    (lower.contains("hindari ")
        && !hidden.iter().any(|word| lower.contains(word))
        && lower.chars().count() <= 185
        && !lower.chars().any(|c| c.is_numeric())
        && !lower.contains(['{', '<', '.', '!', '?', '\n']))
    .then_some(lower)
}
const IMLEK: [u8; 201] = [
    31, 50, 39, 29, 47, 35, 25, 44, 33, 22, 41, 30, 49, 37, 26, 45, 34, 23, 42, 32, 51, 39, 28, 47, 36, 24, 44, 33, 23,
    41, 30, 48, 37, 26, 45, 35, 24, 42, 31, 50, 39, 27, 46, 36, 25, 44, 33, 22, 41, 29, 48, 37, 27, 45, 35, 24, 43, 31,
    49, 39, 28, 46, 36, 25, 44, 33, 21, 40, 30, 48, 37, 27, 46, 34, 23, 42, 31, 49, 38, 28, 47, 36, 25, 44, 33, 51, 40,
    29, 48, 37, 27, 46, 35, 23, 41, 31, 50, 38, 28, 47, 36, 24, 43, 32, 22, 40, 29, 49, 38, 26, 45, 34, 23, 41, 31, 50,
    39, 28, 47, 36, 25, 43, 32, 22, 41, 29, 48, 38, 26, 44, 33, 23, 42, 31, 50, 39, 28, 46, 35, 24, 43, 32, 22, 41, 30,
    48, 37, 26, 45, 33, 23, 42, 32, 50, 39, 28, 46, 35, 24, 43, 33, 21, 40, 29, 48, 36, 26, 45, 34, 23, 42, 31, 50, 38,
    27, 46, 36, 24, 43, 33, 22, 40, 29, 48, 37, 26, 45, 34, 24, 41, 30, 49, 38, 27, 46, 36, 25, 43, 32, 21, 40,
];

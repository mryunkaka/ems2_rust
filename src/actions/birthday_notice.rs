use laravel::db;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::actions::ai_queue::QueueJob;
use crate::actions::ai_queue_worker::WorkerError;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct References {
    user_id: i64,
    date_key: String,
}

#[derive(laravel::db::FromRow)]
struct BirthdayPerson {
    id: i64,
    full_name: String,
    birth_date: String,
    weekday: String,
    turning_age: i64,
}

#[derive(Default)]
struct ActivityProfile {
    sales_count_90d: i64,
    sales_days_90d: i64,
    pharmacy_status: String,
}

pub(super) async fn process(job: &QueueJob) -> Result<Value, WorkerError> {
    let references: References = serde_json::from_str(&job.references_json).map_err(|_| WorkerError::InvalidJob)?;
    if references.user_id != job.requester_id || references.user_id <= 0 {
        return Err(WorkerError::InvalidJob);
    }

    process_local(references.user_id, &references.date_key)
        .await
        .map_err(WorkerError::from)
}

pub(crate) async fn process_local(user_id: i64, date_key: &str) -> laravel::Result<Value> {
    if user_id <= 0 {
        return Err(laravel::Error::new(
            400,
            std::io::Error::other("invalid birthday recipient"),
        ));
    }

    let today: String = db::query!("SELECT DATE_FORMAT(CURDATE(), '%Y-%m-%d')")
        .scalar()
        .await?
        .ok_or_else(|| laravel::Error::new(500, std::io::Error::other("database date unavailable")))?;
    if date_key != today {
        return Err(laravel::Error::new(
            400,
            std::io::Error::other("birthday date is not current"),
        ));
    }
    if !table_exists("user_inbox").await? {
        return Err(laravel::Error::new(
            500,
            std::io::Error::other("inbox table unavailable"),
        ));
    }

    if birthday_inbox_exists(user_id).await? {
        return Ok(json!({"sent": false, "already_exists": true}));
    }

    let person = db::query!(
        "SELECT id, full_name, DATE_FORMAT(tanggal_lahir_ic, '%Y-%m-%d') AS birth_date, DATE_FORMAT(tanggal_lahir_ic, '%W') AS weekday, TIMESTAMPDIFF(YEAR, tanggal_lahir_ic, CURDATE()) AS turning_age FROM user_rh WHERE id = {user_id} AND is_active = 1 AND tanggal_lahir_ic IS NOT NULL AND DATE_FORMAT(tanggal_lahir_ic, '%m-%d') = DATE_FORMAT(CURDATE(), '%m-%d') LIMIT 1"
    )
    .select_one_as::<BirthdayPerson>()
    .await?
    .ok_or_else(|| laravel::Error::new(404, std::io::Error::other("birthday recipient is not eligible")))?;

    let profile = activity_profile(person.id).await?;
    let message = fallback_message(&person, &profile);
    let title = if person.turning_age > 0 {
        format!("Ucapan Ulang Tahun ke-{}", person.turning_age)
    } else {
        "Ucapan Ulang Tahun".to_owned()
    };
    let user_id = person.id;

    let connection = db::default_connection()?;
    let inserted = connection
        .transaction(async |tx| {
            db::query!(
                tx,
                "INSERT INTO user_inbox (user_id, title, message, type) SELECT {user_id}, {title}, {message}, 'birthday_evening' WHERE NOT EXISTS (SELECT 1 FROM user_inbox WHERE user_id = {user_id} AND type = 'birthday_evening' AND DATE(created_at) = CURDATE())"
            )
            .insert()
            .await
        })
        .await?;

    Ok(json!({
        "sent": inserted.rows_affected() == 1,
        "already_exists": inserted.rows_affected() == 0,
        "date_key": today,
    }))
}

async fn activity_profile(user_id: i64) -> laravel::Result<ActivityProfile> {
    let mut profile = ActivityProfile {
        pharmacy_status: "unknown".to_owned(),
        ..ActivityProfile::default()
    };
    if table_exists("sales").await?
        && column_exists("sales", "medic_user_id").await?
        && column_exists("sales", "created_at").await?
    {
        let sales = db::query!(
            "SELECT COUNT(*) AS total_sales, COUNT(DISTINCT DATE(created_at)) AS active_days FROM sales WHERE medic_user_id = {user_id} AND created_at >= DATE_SUB(NOW(), INTERVAL 90 DAY)"
        )
        .select_one_as::<SalesActivity>()
        .await?;
        if let Some(sales) = sales {
            profile.sales_count_90d = sales.total_sales;
            profile.sales_days_90d = sales.active_days;
        }
    }
    if table_exists("user_farmasi_status").await? {
        let status: Option<String> =
            db::query!("SELECT LOWER(TRIM(status)) FROM user_farmasi_status WHERE user_id = {user_id} LIMIT 1")
                .scalar()
                .await?;
        profile.pharmacy_status = status.unwrap_or_else(|| "unknown".to_owned());
    }
    Ok(profile)
}

#[derive(laravel::db::FromRow)]
struct SalesActivity {
    total_sales: i64,
    active_days: i64,
}

async fn birthday_inbox_exists(user_id: i64) -> laravel::Result<bool> {
    Ok(db::query!(
        "SELECT EXISTS(SELECT 1 FROM user_inbox WHERE user_id = {user_id} AND type = 'birthday_evening' AND DATE(created_at) = CURDATE())"
    )
    .scalar::<i64>()
    .await?
    .unwrap_or_default()
        > 0)
}

async fn table_exists(table: &str) -> laravel::Result<bool> {
    Ok(db::query!(
        "SELECT COUNT(*) FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name = {table}"
    )
    .scalar::<i64>()
    .await?
    .unwrap_or_default()
        > 0)
}

async fn column_exists(table: &str, column: &str) -> laravel::Result<bool> {
    Ok(db::query!(
        "SELECT COUNT(*) FROM information_schema.columns WHERE table_schema = DATABASE() AND table_name = {table} AND column_name = {column}"
    )
    .scalar::<i64>()
    .await?
    .unwrap_or_default()
        > 0)
}

fn activity_summary(profile: &ActivityProfile) -> &'static str {
    if profile.sales_count_90d >= 120 || profile.sales_days_90d >= 35 {
        "sangat aktif dan konsisten di aktivitas web farmasi"
    } else if profile.sales_count_90d >= 45 || profile.sales_days_90d >= 18 {
        "cukup aktif dan rutin berkontribusi di web farmasi"
    } else if profile.sales_count_90d > 0 || profile.sales_days_90d > 0 {
        "tetap terlibat dan sesekali aktif di web farmasi"
    } else if profile.pharmacy_status == "online" {
        "sedang aktif memantau web farmasi"
    } else {
        "aktivitas web farmasinya cenderung tenang namun tetap terhubung dengan tim"
    }
}

fn fallback_message(person: &BirthdayPerson, profile: &ActivityProfile) -> String {
    let day = weekday_label(&person.weekday);
    let day_character = match day.as_str() {
        "Senin" => "rapi memulai, cepat menata arah, dan cocok jadi penggerak awal",
        "Selasa" => "tegas, berani ambil langkah, dan kuat saat ritme kerja padat",
        "Rabu" => "adaptif, komunikatif, dan enak diajak menyambung banyak hal",
        "Kamis" => "tenang, dewasa, dan biasanya kuat menjaga stabilitas tim",
        "Jumat" => "hangat, reflektif, dan mudah membuat suasana kerja lebih manusiawi",
        "Sabtu" => "ulet, tahan proses, dan tidak mudah goyah saat target panjang",
        "Minggu" => "cerah, membawa energi sosial, dan gampang membuat orang nyaman",
        _ => "punya ritme yang unik dan tidak kaku",
    };
    let surname = person.full_name.split_whitespace().last().unwrap_or_default();
    let name_character = if surname.chars().count() >= 8 {
        format!(
            "Nama belakang {surname} memberi kesan teliti, tahan proses, dan kuat memegang tanggung jawab yang panjang."
        )
    } else {
        match surname.chars().last().unwrap_or_default().to_ascii_lowercase() {
            'a' => format!("Nama belakang {surname} memberi nuansa hangat, terbuka, dan mudah mengikat pertemanan."),
            'i' => format!("Nama belakang {surname} memberi kesan sigap, praktis, dan cepat menangkap inti masalah."),
            'u' => format!("Nama belakang {surname} terasa tenang, setia proses, dan tidak gampang terpancing."),
            'n' => {
                format!("Nama belakang {surname} memberi kesan stabil, bisa diandalkan, dan cocok menjaga ritme tim.")
            }
            'r' => format!("Nama belakang {surname} terasa tegas, lurus, dan kuat saat harus menjaga standar kerja."),
            _ if surname.is_empty() => "Nama kamu memberi kesan sederhana, membumi, dan mudah dipercaya.".to_owned(),
            _ => format!(
                "Nama belakang {surname} memberi kesan khas: kalem di luar, tapi kuat saat sudah memegang komitmen."
            ),
        }
    };
    let birthday_number = if person.turning_age > 0 {
        format!("ke-{}", person.turning_age)
    } else {
        "tahun ini".to_owned()
    };
    format!(
        "Selamat ulang tahun {birthday_number}, {}. Terima kasih karena selama ini kamu terlihat {}, karena konsistensi yang tenang sering justru jadi fondasi paling kuat dalam tim. Semoga di usia ini langkah hidupmu makin matang, hati tetap tenang, dan nuansa {} yang hangat serta tekun terus membawa kamu ke keputusan-keputusan yang baik. Lahir di hari {day} biasanya membawa karakter yang {day_character}, dan itu terasa sejalan dengan caramu hadir untuk pekerjaan dan orang-orang di sekitarmu. {name_character}",
        person.full_name,
        activity_summary(profile),
        zodiac(&person.birth_date),
    )
}

fn weekday_label(value: &str) -> String {
    match value {
        "Sunday" | "Minggu" => "Minggu".to_owned(),
        "Monday" | "Senin" => "Senin".to_owned(),
        "Tuesday" | "Selasa" => "Selasa".to_owned(),
        "Wednesday" | "Rabu" => "Rabu".to_owned(),
        "Thursday" | "Kamis" => "Kamis".to_owned(),
        "Friday" | "Jumat" => "Jumat".to_owned(),
        "Saturday" | "Sabtu" => "Sabtu".to_owned(),
        _ => "".to_owned(),
    }
}

fn zodiac(value: &str) -> &'static str {
    let mut parts = value.split('-');
    let (Some(_), Some(month), Some(day)) = (parts.next(), parts.next(), parts.next()) else {
        return "Tidak diketahui";
    };
    let (Ok(month), Ok(day)) = (month.parse::<u16>(), day.parse::<u16>()) else {
        return "Tidak diketahui";
    };
    let month_day = month.saturating_mul(100).saturating_add(day);
    match month_day {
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
        219..=320 => "Pisces",
        _ => "Tidak diketahui",
    }
}

#[cfg(test)]
mod tests {
    use super::{ActivityProfile, BirthdayPerson, References, activity_summary, fallback_message, zodiac};

    #[test]
    fn birthday_job_references_reject_unexpected_payload_fields() {
        let valid: References = serde_json::from_str(r#"{"user_id":42,"date_key":"2026-12-05"}"#).unwrap();
        assert_eq!(valid.user_id, 42);
        assert!(
            serde_json::from_str::<References>(r#"{"user_id":42,"date_key":"2026-12-05","api_key":"secret"}"#).is_err()
        );
    }

    #[test]
    fn birthday_fallback_uses_synthetic_profile_and_locale_day() {
        let person = BirthdayPerson {
            id: 1,
            full_name: "Synthetic Staff Kurnia".to_owned(),
            birth_date: "1990-04-10".to_owned(),
            weekday: "Monday".to_owned(),
            turning_age: 36,
        };
        let profile = ActivityProfile {
            sales_count_90d: 120,
            sales_days_90d: 35,
            pharmacy_status: "online".to_owned(),
        };
        let message = fallback_message(&person, &profile);
        assert!(message.contains("Synthetic Staff Kurnia"));
        assert!(message.contains("sangat aktif dan konsisten"));
        assert!(message.contains("hari Senin"));
        assert_eq!(
            activity_summary(&profile),
            "sangat aktif dan konsisten di aktivitas web farmasi"
        );
    }

    #[test]
    fn zodiac_boundaries_match_legacy_month_day_ranges() {
        assert_eq!(zodiac("1990-03-21"), "Aries");
        assert_eq!(zodiac("1990-12-22"), "Capricorn");
        assert_eq!(zodiac("invalid"), "Tidak diketahui");
    }
}

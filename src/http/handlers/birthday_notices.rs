use laravel::db;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use serde::Serialize;
use std::time::Duration;

use crate::models::User;

#[derive(Serialize)]
struct BirthdayResponse {
    success: bool,
    viewer_id: i64,
    date_key: String,
    items: Vec<BirthdayItem>,
}

#[derive(Serialize)]
struct BirthdayItem {
    id: i64,
    name: String,
    position: String,
    division: String,
    zodiac: String,
    birthday_label: String,
    age: i64,
    turning_age: i64,
}

#[derive(laravel::db::FromRow)]
struct CelebrantRow {
    id: i64,
    full_name: Option<String>,
    position: Option<String>,
    division: Option<String>,
    birth_date: String,
    age: i64,
}

pub async fn index(Authenticated(user): Authenticated<User>, request: Request) -> Response {
    if user.id <= 0 {
        return error_response(401, "Unauthorized");
    }

    let key = format!("ems2:request:birthday_notices:user:{}:ip:{}", user.id, request.ip());
    match rate_limit::attempt(&key, Limit::per(20, Duration::from_secs(60))).await {
        Ok(Ok(_)) => {}
        Ok(Err(blocked)) => {
            let retry_after: Duration = blocked.retry_after().into();
            let retry_after = retry_after.as_secs().max(1);
            return Json(serde_json::json!({
                "success": false,
                "message": "Permintaan notifikasi ulang tahun terlalu sering.",
                "retry_after": retry_after,
            }))
            .into_response()
            .with_status(429)
            .with_header("retry-after", retry_after.to_string());
        }
        Err(_) => {
            tracing::error!("Birthday notice rate-limit check failed; details redacted.");
            return error_response(503, "Notifikasi ulang tahun sementara tidak tersedia.");
        }
    }

    match load_birthday_notices(user.id).await {
        Ok(response) => private_json(response),
        Err(error) => {
            tracing::error!(error = %error, "Birthday notice lookup failed");
            error_response(503, "Notifikasi ulang tahun sementara tidak tersedia.")
        }
    }
}

async fn load_birthday_notices(user_id: i64) -> laravel::Result<BirthdayResponse> {
    let date_key: String = db::query!("SELECT DATE_FORMAT(CURDATE(), '%Y-%m-%d')")
        .scalar()
        .await?
        .unwrap_or_default();
    let has_birthday_column: bool = db::query!(
        "SELECT EXISTS(SELECT 1 FROM information_schema.columns WHERE table_schema = DATABASE() AND table_name = 'user_rh' AND column_name = 'tanggal_lahir_ic')"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    if !has_birthday_column {
        return Ok(BirthdayResponse {
            success: true,
            viewer_id: user_id,
            date_key,
            items: Vec::new(),
        });
    }

    let viewer_is_celebrating: bool = db::query!(
        "SELECT EXISTS(SELECT 1 FROM user_rh WHERE id = {user_id} AND is_active = 1 AND tanggal_lahir_ic IS NOT NULL AND DATE_FORMAT(tanggal_lahir_ic, '%m-%d') = DATE_FORMAT(CURDATE(), '%m-%d'))"
    )
    .scalar()
    .await?
    .unwrap_or_default();
    if viewer_is_celebrating {
        return Ok(BirthdayResponse {
            success: true,
            viewer_id: user_id,
            date_key,
            items: Vec::new(),
        });
    }

    let rows: Vec<CelebrantRow> = db::query!(
        "SELECT id, full_name, position, division, DATE_FORMAT(tanggal_lahir_ic, '%Y-%m-%d') AS birth_date, TIMESTAMPDIFF(YEAR, tanggal_lahir_ic, CURDATE()) AS age FROM user_rh WHERE is_active = 1 AND tanggal_lahir_ic IS NOT NULL AND DATE_FORMAT(tanggal_lahir_ic, '%m-%d') = DATE_FORMAT(CURDATE(), '%m-%d') AND id != {user_id} ORDER BY full_name ASC"
    )
    .select_as()
    .await?;

    let items = rows
        .into_iter()
        .map(|row| {
            let position_raw = row.position.unwrap_or_default();
            let normalized_position = crate::http::handlers::auth::normalize_position(Some(&position_raw));
            let position = match normalized_position.as_str() {
                "trainee" => "Trainee".to_owned(),
                "paramedic" => "Paramedic".to_owned(),
                "co_asst" => "Co. Asst".to_owned(),
                "general_practitioner" => "Dokter Umum".to_owned(),
                "specialist" => "Dokter Spesialis".to_owned(),
                "" => "-".to_owned(),
                _ => position_raw,
            };
            let division = normalize_division(row.division.as_deref().unwrap_or_default());
            let (birthday_label, zodiac) = birthday_details(&row.birth_date);
            BirthdayItem {
                id: row.id,
                name: row
                    .full_name
                    .filter(|name| !name.trim().is_empty())
                    .unwrap_or_else(|| "Medis".to_owned()),
                position,
                division: if division.is_empty() { "-".to_owned() } else { division },
                zodiac,
                birthday_label,
                age: row.age,
                turning_age: row.age,
            }
        })
        .collect();
    Ok(BirthdayResponse {
        success: true,
        viewer_id: user_id,
        date_key,
        items,
    })
}

fn birthday_details(value: &str) -> (String, String) {
    let format = time::format_description::parse_borrowed::<1>("[year]-[month]-[day]");
    let Ok(format) = format else {
        return (value.to_owned(), "Tidak diketahui".to_owned());
    };
    let Ok(date) = time::Date::parse(value, &format) else {
        return (value.to_owned(), "Tidak diketahui".to_owned());
    };
    let weekday = match date.weekday() {
        time::Weekday::Sunday => "Minggu",
        time::Weekday::Monday => "Senin",
        time::Weekday::Tuesday => "Selasa",
        time::Weekday::Wednesday => "Rabu",
        time::Weekday::Thursday => "Kamis",
        time::Weekday::Friday => "Jumat",
        time::Weekday::Saturday => "Sabtu",
    };
    let month = match date.month() {
        time::Month::January => "Januari",
        time::Month::February => "Februari",
        time::Month::March => "Maret",
        time::Month::April => "April",
        time::Month::May => "Mei",
        time::Month::June => "Juni",
        time::Month::July => "Juli",
        time::Month::August => "Agustus",
        time::Month::September => "September",
        time::Month::October => "Oktober",
        time::Month::November => "November",
        time::Month::December => "Desember",
    };
    let month_day = u8::from(date.month()) as u32 * 100 + u32::from(date.day());
    let zodiac = match month_day {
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
    };
    (
        format!("{weekday}, {} {month} {}", date.day(), date.year()),
        zodiac.to_owned(),
    )
}

fn normalize_division(value: &str) -> String {
    let raw = value.split_whitespace().collect::<Vec<_>>().join(" ");
    match raw.to_ascii_lowercase().as_str() {
        "medis" | "medical" | "devisi medis" | "divisi medis" | "division medis" => "Medis".to_owned(),
        "executive" | "devisi executive" | "divisi executive" | "division executive" => "Executive".to_owned(),
        "secretary" | "sekertaris" | "sekretaris" | "devisi sekertaris" | "divisi sekertaris"
        | "division secretary" => "Secretary".to_owned(),
        "human capital" | "devisi human capital" | "divisi human capital" | "division human capital" => {
            "Human Capital".to_owned()
        }
        "human resource" | "devisi human resource" | "divisi human resource" | "division human resource" => {
            "Human Resource".to_owned()
        }
        "disciplinary committee"
        | "discipline committee"
        | "disiplin committee"
        | "disiplin committe"
        | "deivisi disiplin committe"
        | "devisi disiplin committe"
        | "divisi disiplin committe"
        | "division disciplinary committee" => "Disciplinary Committee".to_owned(),
        "general affair" | "devisi general affair" | "divisi general affair" | "division general affair" => {
            "General Affair".to_owned()
        }
        "medical affair"
        | "devisi medical affair"
        | "divisi medical affair"
        | "division medical affair"
        | "specialist medical authority"
        | "devisi specialist medical authority"
        | "divisi specialist medical authority"
        | "division specialist medical authority" => "Medical Affair".to_owned(),
        "forensic" | "forensik" | "devisi forensic" | "divisi forensic" | "division forensic" => "Forensic".to_owned(),
        _ if value.trim().is_empty() => "-".to_owned(),
        _ => value.trim().to_owned(),
    }
}

fn private_json<T: Serialize>(body: T) -> Response {
    Json(body)
        .into_response()
        .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
        .with_header("pragma", "no-cache")
}

fn error_response(status: u16, message: &str) -> Response {
    Json(serde_json::json!({ "success": false, "message": message }))
        .into_response()
        .with_status(status)
        .with_header("cache-control", "private, no-store, max-age=0, must-revalidate")
}

#[cfg(test)]
mod tests {
    use super::{birthday_details, normalize_division};

    #[test]
    fn birthday_labels_match_legacy_indonesian_weekday_month_and_zodiac() {
        assert_eq!(
            birthday_details("2000-03-21"),
            ("Selasa, 21 Maret 2000".to_owned(), "Aries".to_owned())
        );
        assert_eq!(birthday_details("2000-12-25").1, "Capricorn");
        assert_eq!(birthday_details("invalid").1, "Tidak diketahui");
    }

    #[test]
    fn divisions_match_legacy_labels() {
        assert_eq!(normalize_division("  divisi   medis "), "Medis");
        assert_eq!(normalize_division(""), "-");
        assert_eq!(normalize_division("Unlisted"), "Unlisted");
    }
}

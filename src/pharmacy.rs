use laravel::db;

pub mod export;
pub mod online_check;
pub mod quiz;

#[derive(laravel::db::FromRow)]
struct ExpiredPharmacyUser {
    user_id: i64,
    medic_name: String,
}

#[derive(laravel::db::FromRow)]
struct SettingsTable {
    _table_name: String,
}

#[derive(laravel::db::FromRow)]
struct PharmacyToggleSettings {
    max_online_medics: Option<i32>,
    cooldown_minutes: Option<i32>,
}

#[derive(laravel::db::FromRow)]
struct PharmacyUserProfile {
    full_name: String,
    position: Option<String>,
}

/// Menutup sesi jaga farmasi pengguna jika batas waktu tugas telah terlewati.
pub async fn auto_offline_expired_session(user_id: i64) -> laravel::Result<()> {
    auto_offline_expired_sessions(Some(user_id)).await
}

/// Menutup sesi pengguna tertentu atau semua sesi farmasi yang telah melewati batas waktu.
pub async fn auto_offline_expired_sessions(user_id: Option<i64>) -> laravel::Result<()> {
    let settings_table = db::query!(
        "SELECT table_name AS _table_name FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name = 'farmasi_online_settings' LIMIT 1"
    )
    .select_one_as::<SettingsTable>()
    .await?;
    if settings_table.is_none() {
        return Ok(());
    }

    let max_duty_minutes: Option<i32> =
        db::query!("SELECT max_duty_minutes FROM farmasi_online_settings ORDER BY id ASC LIMIT 1")
            .scalar()
            .await?;
    let threshold_seconds = max_duty_minutes.unwrap_or_default().max(0).saturating_mul(60);
    if threshold_seconds == 0 {
        return Ok(());
    }

    let expired_users = if let Some(user_id) = user_id {
        db::query!(
            "SELECT s.user_id, COALESCE(ur.full_name, 'Unknown') AS medic_name FROM user_farmasi_sessions s INNER JOIN user_farmasi_status fs ON fs.user_id = s.user_id AND fs.status = 'online' LEFT JOIN user_rh ur ON ur.id = s.user_id WHERE s.session_end IS NULL AND TIMESTAMPDIFF(SECOND, s.session_start, NOW()) >= {threshold_seconds} AND s.user_id = {user_id} GROUP BY s.user_id, ur.full_name"
        )
        .select_as::<ExpiredPharmacyUser>()
        .await?
    } else {
        db::query!(
            "SELECT s.user_id, COALESCE(ur.full_name, 'Unknown') AS medic_name FROM user_farmasi_sessions s INNER JOIN user_farmasi_status fs ON fs.user_id = s.user_id AND fs.status = 'online' LEFT JOIN user_rh ur ON ur.id = s.user_id WHERE s.session_end IS NULL AND TIMESTAMPDIFF(SECOND, s.session_start, NOW()) >= {threshold_seconds} GROUP BY s.user_id, ur.full_name"
        )
        .select_as::<ExpiredPharmacyUser>()
        .await?
    };
    if expired_users.is_empty() {
        return Ok(());
    }

    let connection = db::default_connection()?;
    connection
        .transaction(async |tx| {
            for expired in expired_users {
                let user_id = expired.user_id;
                let medic_name = expired.medic_name;
                db::query!(
                    tx,
                    "UPDATE user_farmasi_status SET status = 'offline', auto_offline_at = NOW(), current_session_number = 0, updated_at = NOW() WHERE user_id = {user_id}"
                )
                .update()
                .await?;
                db::query!(
                    tx,
                    "UPDATE user_farmasi_sessions SET session_end = NOW(), duration_seconds = TIMESTAMPDIFF(SECOND, session_start, NOW()), end_reason = 'auto_offline' WHERE user_id = {user_id} AND session_end IS NULL"
                )
                .update()
                .await?;
                db::query!(
                    tx,
                    "INSERT INTO farmasi_activities (activity_type, medic_user_id, medic_name, description) VALUES ('auto_offline', {user_id}, {medic_name}, 'Auto offline: Mencapai batas waktu jaga maksimal')"
                )
                .insert()
                .await?;
            }
            Ok(())
        })
        .await?;

    Ok(())
}

pub async fn toggle_status(user_id: i64, status: &str) -> laravel::Result<Option<String>> {
    let connection = db::default_connection()?;
    let result = connection
        .transaction(async |tx| {
            let settings = db::query!(
                tx,
                "SELECT max_online_medics, cooldown_minutes FROM farmasi_online_settings ORDER BY id ASC LIMIT 1 FOR UPDATE"
            )
            .select_one_as::<PharmacyToggleSettings>()
            .await?
            .unwrap_or(PharmacyToggleSettings {
                max_online_medics: None,
                cooldown_minutes: None,
            });
            let max_online_medics = settings.max_online_medics.unwrap_or_default().max(0);
            let cooldown_minutes = settings.cooldown_minutes.unwrap_or_default().max(0);

            if status == "online" && max_online_medics > 0 {
                let other_online_count: i64 = db::query!(
                    tx,
                    "SELECT COUNT(*) AS total FROM user_farmasi_status WHERE status = 'online' AND user_id <> {user_id}"
                )
                .scalar()
                .await?
                .unwrap_or_default();
                if other_online_count >= i64::from(max_online_medics) {
                    return Ok(Some("Maksimal medis online sudah tercapai.".to_owned()));
                }
            }

            if status == "online" && cooldown_minutes > 0 {
                let last_offline_seconds: Option<i64> = db::query!(
                    tx,
                    "SELECT TIMESTAMPDIFF(SECOND, session_end, NOW()) AS seconds_since_offline FROM user_farmasi_sessions WHERE user_id = {user_id} AND session_end IS NOT NULL ORDER BY session_end DESC LIMIT 1"
                )
                .scalar()
                .await?;
                if let Some(seconds_since_offline) = last_offline_seconds {
                    let cooldown_seconds = i64::from(cooldown_minutes) * 60;
                    let remaining_seconds = cooldown_seconds - seconds_since_offline.max(0);
                    if remaining_seconds > 0 {
                        let remaining_minutes = (remaining_seconds + 59) / 60;
                        return Ok(Some(format!(
                            "Cooldown masih aktif. Coba online lagi dalam {remaining_minutes} menit."
                        )));
                    }
                }
            }

            let active_session: Option<i64> = if status == "online" {
                db::query!(
                    tx,
                    "SELECT id FROM user_farmasi_sessions WHERE user_id = {user_id} AND session_end IS NULL LIMIT 1"
                )
                .scalar()
                .await?
            } else {
                None
            };
            let profile = if status == "online" && active_session.is_none() {
                db::query!(
                    tx,
                    "SELECT full_name, position FROM user_rh WHERE id = {user_id} LIMIT 1"
                )
                .select_one_as::<PharmacyUserProfile>()
                .await?
            } else {
                None
            };
            if status == "online" && active_session.is_none() && profile.is_none() {
                return Ok(Some("Gagal update status".to_owned()));
            }

            db::query!(
                tx,
                "INSERT INTO user_farmasi_status (user_id, status, last_activity_at, last_confirm_at, auto_offline_at, current_session_number) VALUES ({user_id}, {status}, NOW(), NOW(), NULL, 0) ON DUPLICATE KEY UPDATE status = VALUES(status), last_confirm_at = NOW(), auto_offline_at = NULL, current_session_number = CASE WHEN VALUES(status) = 'offline' THEN 0 ELSE current_session_number END, updated_at = NOW()"
            )
            .insert()
            .await?;

            if status == "online" {
                if active_session.is_none() {
                    let profile = profile.expect("profile existence checked before status update");
                    let session_number: Option<i64> = db::query!(
                        tx,
                        "SELECT COALESCE(MAX(session_number), 0) + 1 AS new_session_number FROM user_farmasi_sessions WHERE user_id = {user_id}"
                    )
                    .scalar()
                    .await?;
                    let session_number = session_number.unwrap_or(1);
                    let full_name = profile.full_name;
                    let position = profile.position;
                    db::query!(
                        tx,
                        "INSERT INTO user_farmasi_sessions (user_id, medic_name, medic_jabatan, session_start, session_number) VALUES ({user_id}, {full_name}, {position}, NOW(), {session_number})"
                    )
                    .insert()
                    .await?;
                    db::query!(
                        tx,
                        "INSERT INTO user_farmasi_status (user_id, status, last_activity_at, last_confirm_at, auto_offline_at, current_session_number) VALUES ({user_id}, 'online', NOW(), NOW(), NULL, {session_number}) ON DUPLICATE KEY UPDATE status = 'online', last_confirm_at = NOW(), auto_offline_at = NULL, current_session_number = VALUES(current_session_number), updated_at = NOW()"
                    )
                    .insert()
                    .await?;
                }
            } else {
                db::query!(
                    tx,
                    "UPDATE user_farmasi_sessions SET session_end = NOW(), duration_seconds = TIMESTAMPDIFF(SECOND, session_start, NOW()), end_reason = 'manual_offline', ended_by_user_id = {user_id} WHERE user_id = {user_id} AND session_end IS NULL"
                )
                .update()
                .await?;
            }

            Ok(None)
        })
        .await?;

    if result.is_none() {
        let activity_type = status;
        let description = if status == "online" {
            "Mulai bertugas di farmasi"
        } else {
            "Selesai bertugas"
        };
        let full_name: Option<String> = db::query!("SELECT full_name FROM user_rh WHERE id = {user_id} LIMIT 1")
            .scalar()
            .await
            .unwrap_or_default();
        let medic_name = full_name
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| "Medis".to_owned());
        if db::query!(
            "INSERT INTO farmasi_activities (activity_type, medic_user_id, medic_name, description) VALUES ({activity_type}, {user_id}, {medic_name}, {description})"
        )
        .insert()
        .await
        .is_err()
        {
            tracing::error!("Farmasi status activity logging failed; details redacted.");
        }
    }

    Ok(result)
}

pub async fn force_offline(
    forced_by_user_id: i64,
    forced_by_name: &str,
    forced_by_role: &str,
    forced_by_position: Option<&str>,
    target_user_id: i64,
    reason: &str,
) -> laravel::Result<()> {
    let connection = db::default_connection()?;
    connection
        .transaction(async |tx| {
            db::query!(
                tx,
                "UPDATE user_farmasi_status SET status = 'offline', auto_offline_at = NOW(), current_session_number = 0, updated_at = NOW() WHERE user_id = {target_user_id}"
            )
            .update()
            .await?;
            db::query!(
                tx,
                "UPDATE user_farmasi_sessions SET session_end = NOW(), duration_seconds = TIMESTAMPDIFF(SECOND, session_start, NOW()), end_reason = 'force_offline', ended_by_user_id = {forced_by_user_id} WHERE user_id = {target_user_id} AND session_end IS NULL ORDER BY session_start DESC LIMIT 1"
            )
            .update()
            .await?;
            db::query!(
                tx,
                "INSERT INTO user_farmasi_force_logs (target_user_id, forced_by_user_id, reason, forced_at) VALUES ({target_user_id}, {forced_by_user_id}, {reason}, NOW())"
            )
            .insert()
            .await?;

            let name = if forced_by_name.trim().is_empty() {
                "Sistem"
            } else {
                forced_by_name.trim()
            };
            let position = forced_by_position
                .unwrap_or("staff")
                .trim()
                .to_lowercase();
            let role = forced_by_role.trim().to_lowercase();
            let actor_identity = if position != "staff" && !role.is_empty() {
                format!(
                    "<strong>{}</strong> ({} / {})",
                    escape_html(name),
                    capitalize(&position),
                    capitalize(&role)
                )
            } else {
                format!("<strong>{}</strong> ({})", escape_html(name), capitalize(&position))
            };
            let message = format!(
                "Anda telah di force offline oleh {actor_identity}.<br><br><strong>Alasan:</strong><br>{}",
                escape_html(reason)
                    .replace("\r\n", "\n")
                    .replace(['\r', '\n'], "<br>")
            );
            let title = "Force Offline";
            let inbox_type = "force_offline";
            db::query!(
                tx,
                "INSERT INTO user_inbox (user_id, title, message, type) VALUES ({target_user_id}, {title}, {message}, {inbox_type})"
            )
            .insert()
            .await?;
            Ok(())
        })
        .await?;

    let target_name: Option<String> = db::query!("SELECT full_name FROM user_rh WHERE id = {target_user_id} LIMIT 1")
        .scalar()
        .await
        .unwrap_or_default();
    let target_name = target_name.unwrap_or_else(|| "Medis".to_owned());
    let actor_name = if forced_by_name.trim().is_empty() {
        "Admin"
    } else {
        forced_by_name.trim()
    };
    let reason_summary: String = reason.chars().take(50).collect();
    let description = format!("Di-force offline oleh {actor_name} - Alasan: {reason_summary}");
    let activity_type = "force_offline";
    if db::query!(
        "INSERT INTO farmasi_activities (activity_type, medic_user_id, medic_name, description) VALUES ({activity_type}, {target_user_id}, {target_name}, {description})"
    )
    .insert()
    .await
    .is_err()
    {
        tracing::error!("Farmasi force-offline activity logging failed; details redacted.");
    }

    Ok(())
}

pub fn parse_duty_duration(value: &str) -> Option<i32> {
    let parts: Vec<&str> = value.split(':').collect();
    let (hours, minutes, seconds) = match parts.as_slice() {
        [minutes, seconds] => (
            0_u128,
            parse_duration_component(minutes)?,
            parse_duration_component(seconds)?,
        ),
        [hours, minutes, seconds] => (
            hours.parse::<u128>().ok()?,
            parse_duration_component(minutes)?,
            parse_duration_component(seconds)?,
        ),
        _ => return None,
    };
    let total_minutes = hours
        .checked_mul(60)?
        .checked_add(minutes)?
        .checked_add(u128::from(seconds > 0))?;
    Some(total_minutes.min(i32::MAX as u128) as i32)
}

fn parse_duration_component(value: &str) -> Option<u128> {
    if value.is_empty() || value.len() > 2 || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let parsed = value.parse::<u128>().ok()?;
    (parsed <= 59).then_some(parsed)
}

pub async fn save_settings(
    user_id: i64,
    user_name: &str,
    max_online_medics: i32,
    max_duty_minutes: i32,
    cooldown_minutes: i32,
) -> laravel::Result<()> {
    db::query!(
        "INSERT INTO farmasi_online_settings (id, max_online_medics, max_duty_minutes, cooldown_minutes, updated_by) VALUES (1, {max_online_medics}, {max_duty_minutes}, {cooldown_minutes}, {user_id}) ON DUPLICATE KEY UPDATE max_online_medics = VALUES(max_online_medics), max_duty_minutes = VALUES(max_duty_minutes), cooldown_minutes = VALUES(cooldown_minutes), updated_by = VALUES(updated_by), updated_at = NOW()"
    )
    .insert()
    .await?;

    let actor_name = if user_name.trim().is_empty() {
        "Admin"
    } else {
        user_name.trim()
    };
    let description = format!(
        "Update setting Medis Online - Max Medis: {max_online_medics}, Max Waktu: {max_duty_minutes} menit, Cooldown: {cooldown_minutes} menit"
    );
    let activity_type = "settings_update";
    if db::query!(
        "INSERT INTO farmasi_activities (activity_type, medic_user_id, medic_name, description) VALUES ({activity_type}, {user_id}, {actor_name}, {description})"
    )
    .insert()
    .await
    .is_err()
    {
        tracing::error!("Farmasi settings activity logging failed; details redacted.");
    }

    Ok(())
}

pub async fn confirm_online(user_id: i64) -> laravel::Result<()> {
    let connection = db::default_connection()?;
    connection
        .transaction(async |tx| {
            db::query!(
                tx,
                "UPDATE user_farmasi_status SET status = 'online', last_confirm_at = NOW(), last_activity_at = NOW(), auto_offline_at = NULL, updated_at = NOW() WHERE user_id = {user_id}"
            )
            .update()
            .await?;
            db::query!(
                tx,
                "UPDATE user_farmasi_notifications SET is_read = 1 WHERE user_id = {user_id} AND type = 'check_online'"
            )
            .update()
            .await?;
            Ok(())
        })
        .await?;
    Ok(())
}

pub async fn set_offline(user_id: i64) -> laravel::Result<()> {
    let connection = db::default_connection()?;
    connection
        .transaction(async |tx| {
            db::query!(
                tx,
                "UPDATE user_farmasi_status SET status = 'offline', auto_offline_at = NOW() WHERE user_id = {user_id}"
            )
            .update()
            .await?;
            db::query!(tx, "DELETE FROM user_farmasi_notifications WHERE user_id = {user_id}")
                .delete()
                .await?;
            Ok(())
        })
        .await?;
    Ok(())
}

pub async fn auto_offline(user_id: i64, medic_name: &str) -> laravel::Result<()> {
    let connection = db::default_connection()?;
    connection
        .transaction(async |tx| {
            db::query!(
                tx,
                "UPDATE user_farmasi_status SET status = 'offline', auto_offline_at = NOW(), current_session_number = 0, updated_at = NOW() WHERE user_id = {user_id}"
            )
            .update()
            .await?;
            db::query!(
                tx,
                "UPDATE user_farmasi_sessions SET session_end = NOW(), duration_seconds = TIMESTAMPDIFF(SECOND, session_start, NOW()), end_reason = 'auto_offline' WHERE user_id = {user_id} AND session_end IS NULL"
            )
            .update()
            .await?;
            Ok(())
        })
        .await?;

    let activity_type = "auto_offline";
    let description = "Auto offline: Mencapai batas waktu jaga maksimal";
    if db::query!(
        "INSERT INTO farmasi_activities (activity_type, medic_user_id, medic_name, description) VALUES ({activity_type}, {user_id}, {medic_name}, {description})"
    )
    .insert()
    .await
    .is_err()
    {
        tracing::error!("Farmasi auto-offline activity logging failed; details redacted.");
    }
    Ok(())
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn capitalize(value: &str) -> String {
    let mut characters = value.chars();
    let Some(first) = characters.next() else {
        return String::new();
    };
    first.to_uppercase().collect::<String>() + characters.as_str()
}

#[cfg(test)]
mod tests {
    use super::parse_duty_duration;

    #[test]
    fn duration_parser_accepts_legacy_formats_and_rounds_seconds_up() {
        assert_eq!(parse_duty_duration("1:02:30"), Some(63));
        assert_eq!(parse_duty_duration("02:00:00"), Some(120));
        assert_eq!(parse_duty_duration("0:00:01"), Some(1));
    }

    #[test]
    fn duration_parser_rejects_invalid_minute_and_second_fields() {
        assert_eq!(parse_duty_duration("1:60:00"), None);
        assert_eq!(parse_duty_duration("01:00:61"), None);
        assert_eq!(parse_duty_duration("one hour"), None);
    }
}

use laravel::db;

#[derive(laravel::db::FromRow)]
struct ExpiredPharmacyUser {
    user_id: i64,
    medic_name: String,
}

#[derive(laravel::db::FromRow)]
struct SettingsTable {
    _table_name: String,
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

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"UPDATE user_farmasi_status status SET auto_offline_at=NULL
        FROM user_farmasi_sessions session, user_rh staff
        WHERE status.user_id=session.user_id AND staff.id=status.user_id
          AND status.status='online' AND session.session_end IS NULL
          AND status.auto_offline_at IS NOT NULL
          AND NOT EXISTS (SELECT 1 FROM user_farmasi_notifications notification
              WHERE notification.user_id=status.user_id AND notification.type='check_online' AND notification.is_read=0)
          AND status.auto_offline_at=session.session_start + (
              (SELECT max_duty_minutes FROM farmasi_online_settings
               WHERE lower(unit_code)=lower(coalesce(staff.unit_code,'roxwood'))
               ORDER BY updated_at DESC NULLS LAST,id DESC LIMIT 1) * INTERVAL '1 minute'
          )"#).statement().await?;
    Ok(())
}

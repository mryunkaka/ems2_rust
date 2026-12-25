use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE salary ADD COLUMN audit_origin text NOT NULL DEFAULT 'legacy', ALTER COLUMN audit_origin SET DEFAULT 'rust'")
        .statement().await?;
    tx.query("ALTER TABLE user_farmasi_sessions ADD COLUMN audit_origin text NOT NULL DEFAULT 'legacy', ALTER COLUMN audit_origin SET DEFAULT 'rust'")
        .statement().await?;
    tx.query(r#"CREATE VIEW dashboard_work_sessions AS
        SELECT local_user_id, 'source:' || source_user_id::text AS source_key,
          unit_code, medic_name, session_start, session_end, duration_seconds
        FROM ems2_work_session_snapshots
        UNION ALL
        SELECT s.user_id, 'local:' || s.user_id::text, LOWER(u.unit_code), s.medic_name,
          s.session_start, s.session_end, s.duration_seconds::bigint
        FROM user_farmasi_sessions s JOIN user_rh u ON u.id=s.user_id
        WHERE s.audit_origin='rust' AND NOT EXISTS (
          SELECT 1 FROM ems2_work_session_snapshots e
          WHERE e.local_user_id=s.user_id AND e.session_start=s.session_start
        )"#).statement().await?;
    tx.query(r#"CREATE VIEW dashboard_salary AS
        SELECT medic_user_id, medic_name, LOWER(unit_code) AS unit_code, period_start, period_end, bonus_40
        FROM ems2_salary_snapshots
        UNION ALL
        SELECT s.medic_user_id, s.medic_name, LOWER(s.unit_code), s.period_start, s.period_end, s.bonus_40
        FROM salary s WHERE s.audit_origin='rust' AND NOT EXISTS (
          SELECT 1 FROM ems2_salary_snapshots e
          WHERE LOWER(e.unit_code) IS NOT DISTINCT FROM LOWER(s.unit_code)
            AND e.period_start=s.period_start AND e.period_end=s.period_end
            AND LOWER(TRIM(e.medic_name))=LOWER(TRIM(s.medic_name))
        )"#).statement().await?;
    Ok(())
}

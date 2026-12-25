use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(r#"CREATE OR REPLACE VIEW dashboard_salary AS
        SELECT medic_user_id, medic_name, LOWER(unit_code) AS unit_code, period_start, period_end, bonus_40
        FROM ems2_current_salary_snapshots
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

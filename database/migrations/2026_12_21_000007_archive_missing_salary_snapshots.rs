use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE ems2_salary_snapshots ADD COLUMN source_present boolean NOT NULL DEFAULT true, ADD COLUMN source_missing_at timestamptz")
        .statement().await?;
    tx.query("CREATE VIEW ems2_current_salary_snapshots AS SELECT * FROM ems2_salary_snapshots WHERE source_present")
        .statement().await?;
    tx.query(r#"CREATE OR REPLACE VIEW salary_duplicate_links AS
      WITH groups AS (
        SELECT medic_user_id,period_start,period_end,
          coalesce(max(id) FILTER (WHERE status='paid'),max(id) FILTER (WHERE unit_code IS NOT NULL)) AS canonical_id,
          min(medic_name) AS medic_name,min(total_transaksi) AS total_transaksi,min(total_item) AS total_item,
          min(total_rupiah) AS total_rupiah,min(bonus_40) AS bonus_40
        FROM salary WHERE medic_user_id IS NOT NULL AND lower(coalesce(unit_code,'roxwood'))='roxwood'
        GROUP BY medic_user_id,period_start,period_end
        HAVING count(*)=2 AND count(*) FILTER (WHERE unit_code IS NULL)=1
          AND count(*) FILTER (WHERE unit_code IS NOT NULL)=1
          AND count(*) FILTER (WHERE status='paid')<=1
          AND bool_and(status IN ('pending','paid'))
          AND bool_and(status<>'pending' OR (paid_at IS NULL AND nullif(paid_by,'') IS NULL))
          AND count(DISTINCT (medic_name,total_transaksi,total_item,total_rupiah,bonus_40))=1
      ), sources AS (
        SELECT medic_user_id,period_start,period_end,min(source_id) AS source_id
        FROM ems2_current_salary_snapshots WHERE medic_user_id IS NOT NULL AND lower(unit_code)='roxwood'
        GROUP BY medic_user_id,period_start,period_end HAVING count(*)=1
      )
      SELECT l.id AS salary_id,g.canonical_id
      FROM groups g JOIN sources x USING (medic_user_id,period_start,period_end)
      JOIN ems2_current_salary_snapshots s ON s.source_id=x.source_id
      JOIN salary l ON l.medic_user_id=g.medic_user_id AND l.period_start=g.period_start
        AND l.period_end=g.period_end AND lower(coalesce(l.unit_code,'roxwood'))='roxwood'
      WHERE s.medic_name=g.medic_name AND s.total_transaksi=g.total_transaksi
        AND s.total_item=g.total_item AND s.total_rupiah=g.total_rupiah AND s.bonus_40=g.bonus_40
        AND s.status IN ('pending','paid')
        AND (s.status='paid' OR NOT EXISTS (
          SELECT 1 FROM salary p WHERE p.id=g.canonical_id AND p.status='paid'
          AND NOT EXISTS (SELECT 1 FROM salary_payment_audits a WHERE a.salary_id=p.id AND a.amount=p.bonus_40)
        ))"#).statement().await?;
    Ok(())
}

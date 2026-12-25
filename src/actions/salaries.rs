use laravel::db;

pub async fn generate_missing_weeks(unit: &str) -> laravel::Result<i64> {
    db::transaction(async |tx| {
        db::query!(
            tx,
            "SELECT pg_advisory_xact_lock(hashtext('salary-backfill'), hashtext({unit}))"
        )
        .select_one()
        .await?;
        let rows = db::query!(
            tx,
            r#"WITH weekly AS (
            SELECT DATE_TRUNC('week', s.created_at)::date AS start, s.medic_user_id,
                MAX(s.medic_name) AS name, MAX(s.medic_jabatan) AS position,
                COUNT(*)::integer AS transactions,
                SUM(s.qty_bandage+s.qty_ifaks+s.qty_painkiller)::integer AS items,
                SUM(s.price)::integer AS revenue
            FROM sales s
            WHERE LOWER(COALESCE(s.unit_code,'roxwood'))=LOWER({unit})
              AND DATE_TRUNC('week',s.created_at)::date + 6 < (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date
            GROUP BY DATE_TRUNC('week',s.created_at)::date, s.medic_user_id
        ), inserted AS (
            INSERT INTO salary (medic_name,medic_user_id,medic_jabatan,unit_code,period_start,period_end,
                total_transaksi,total_item,total_rupiah,bonus_40,status,created_at)
            SELECT w.name,w.medic_user_id,w.position,{unit},w.start,w.start+6,w.transactions,
                COALESCE(w.items,0),COALESCE(w.revenue,0),FLOOR(COALESCE(w.revenue,0)*0.4)::integer,
                'pending',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'
            FROM weekly w WHERE w.name IS NOT NULL AND NOT EXISTS (
                SELECT 1 FROM salary existing WHERE existing.period_start=w.start AND existing.period_end=w.start+6
                AND LOWER(COALESCE(existing.unit_code,'roxwood'))=LOWER({unit})
            ) ON CONFLICT DO NOTHING RETURNING period_start
        ) SELECT COUNT(DISTINCT period_start)::bigint AS count FROM inserted"#
        )
        .select_one()
        .await?
        .expect("salary backfill count");
        Ok(rows.try_get::<i64>("count")?)
    })
    .await
}

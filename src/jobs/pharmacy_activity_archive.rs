use laravel::db;
use laravel::prelude::OrAbort;

pub async fn archive_expired() -> laravel::Result<i64> {
    db::transaction(async |tx| {
        db::query!(tx, "SELECT pg_advisory_xact_lock(1804202620)")
            .statement()
            .await?;
        let row = db::query!(
            tx,
            r#"WITH moved AS (
            DELETE FROM farmasi_activities WHERE created_at < CURRENT_TIMESTAMP - INTERVAL '14 days'
            RETURNING id,activity_type,medic_user_id,medic_name,description,created_at,unit_code,ems2_source_id
        ), archived AS (
            INSERT INTO farmasi_activities_archive
              (id,activity_type,medic_user_id,medic_name,description,created_at,unit_code,ems2_source_id)
            SELECT id,activity_type,medic_user_id,medic_name,description,created_at,unit_code,ems2_source_id
            FROM moved RETURNING id
        ) SELECT count(*)::bigint AS count FROM archived"#
        )
        .select_one()
        .await?
        .or_abort(500)?;
        Ok(row.try_get("count")?)
    })
    .await
}

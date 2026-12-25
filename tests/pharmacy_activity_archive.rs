use app::jobs::pharmacy_activity_archive::archive_expired;
use laravel::db;
use laravel::testing::prelude::*;

#[laravel::test]
async fn pharmacy_archive_preserves_history_and_is_idempotent(_app: Application) -> laravel::Result<()> {
    db::query!(
        r#"INSERT INTO farmasi_activities
        (activity_type,medic_name,description,unit_code,created_at,ems2_source_id)
        VALUES ('online','Archive QA','Old activity','roxwood',CURRENT_TIMESTAMP-INTERVAL '15 days',999001),
               ('online','Archive QA','Recent activity','alta',CURRENT_TIMESTAMP-INTERVAL '13 days',999002),
               ('online','Archive QA','Undated activity','roxwood',NULL,NULL)"#
    )
    .statement()
    .await?;
    assert_eq!(archive_expired().await?, 1);
    let row =
        db::query!("SELECT count(*)::bigint AS count FROM farmasi_activity_history WHERE medic_name='Archive QA'")
            .select_one()
            .await?
            .unwrap();
    assert_eq!(row.try_get::<i64>("count")?, 3);
    let row = db::query!("SELECT count(*)::bigint AS count FROM farmasi_activities_archive WHERE ems2_source_id=999001 AND unit_code='roxwood' AND description='Old activity'")
        .select_one().await?.unwrap();
    assert_eq!(row.try_get::<i64>("count")?, 1);
    assert_eq!(archive_expired().await?, 0);
    Ok(())
}

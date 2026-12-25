use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn activity_feed_uses_second_precision_and_normalizes_names(_app: Application) -> laravel::Result<()> {
    db::query!(
        "INSERT INTO farmasi_activities (ems2_source_id,activity_type,medic_name,description,unit_code,created_at)
        VALUES (8000901,'online','  Medic QA  ','  Later QA  ','roxwood',to_timestamp(1000000000.9)),
               (8000902,'online','   ','Earlier QA','roxwood',to_timestamp(1000000000.1)),
               (8000903,'online','Invalid QA','Before epoch','roxwood',to_timestamp(0))"
    )
    .statement()
    .await?;
    let activities = app::http::handlers::activity_feed::load("roxwood").await?;
    let first = activities.iter().position(|a| a.id == "farmasi-8000902").unwrap();
    let second = activities.iter().position(|a| a.id == "farmasi-8000901").unwrap();
    assert!(first < second);
    assert_eq!(activities[first].timestamp, 1_000_000_000);
    assert_eq!(activities[first].medic_name, "System");
    assert_eq!(activities[second].medic_name, "Medic QA");
    assert_eq!(activities[second].description, "Later QA");
    assert!(!activities.iter().any(|a| a.id == "farmasi-8000903"));
    Ok(())
}

#[laravel::test]
async fn activity_feed_combines_sources_and_excludes_other_units_and_private_records(
    app: Application,
) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Activity QA",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Other Activity QA",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    db::query!("INSERT INTO farmasi_activities (activity_type,medic_user_id,medic_name,description,unit_code) VALUES ('online',{user.id},'Activity QA','Pharmacy QA','roxwood'),('online',{other.id},'Other Activity QA','Other unit secret','alta')").statement().await?;
    db::query!("INSERT INTO farmasi_activities (activity_type,medic_user_id,medic_name,description,unit_code,created_at)
        VALUES ('online',{user.id},'Activity QA','Archived pharmacy QA','roxwood',CURRENT_TIMESTAMP - INTERVAL '15 days')")
        .statement().await?;
    db::query!("INSERT INTO farmasi_activities_archive (id,activity_type,medic_user_id,medic_name,description,unit_code,created_at)
        VALUES (9000001,'online',{user.id},'Activity QA','Archive history QA','roxwood',CURRENT_TIMESTAMP - INTERVAL '20 days'),
               (9000002,'online',{other.id},'Other Activity QA','Other archive secret','alta',CURRENT_TIMESTAMP)")
        .statement().await?;
    db::query!("INSERT INTO farmasi_activities_archive (id,ems2_source_id,activity_type,medic_user_id,medic_name,description,unit_code,created_at)
        VALUES (9000003,8000003,'online',{user.id},'Activity QA','Linked activity QA','roxwood',CURRENT_TIMESTAMP)")
        .statement().await?;
    db::query!("INSERT INTO cuti_requests (user_id,request_code,start_date,end_date,days_total,status) VALUES ({user.id},'QA-LEAVE',CURRENT_DATE,CURRENT_DATE,1,'pending')").statement().await?;
    db::query!("INSERT INTO position_promotion_requests (user_id,from_position,to_position,status) VALUES ({user.id},'trainee','paramedic','pending')").statement().await?;
    db::query!("INSERT INTO medical_records (patient_name,created_by,visibility_scope,medical_result_html,operasi_type) VALUES ('Standard QA',{user.id},'standard','QA','minor'),('Private QA secret',{user.id},'forensic_private','QA','minor')").statement().await?;
    db::query!("INSERT INTO ems_sales (service_type,service_detail,medic_name,medic_jabatan,unit_code) VALUES ('QA service','QA detail','Activity QA','Staff','roxwood')").statement().await?;
    let activities = app::http::handlers::activity_feed::load("roxwood").await?;
    assert!(
        activities
            .iter()
            .any(|a| a.id.starts_with("farmasi-") && a.description == "Pharmacy QA")
    );
    assert!(
        activities
            .iter()
            .any(|a| a.id.starts_with("cuti_request-") && a.description.contains("QA-LEAVE"))
    );
    assert!(
        activities
            .iter()
            .any(|a| a.id.starts_with("promotion_request-") && a.description.contains("Trainee -> Paramedic"))
    );
    assert!(
        activities
            .iter()
            .any(|a| a.id.starts_with("medical_record-") && a.description.contains("Standard QA"))
    );
    assert!(
        activities
            .iter()
            .any(|a| a.id.starts_with("ems_service-") && a.description.contains("QA service"))
    );
    assert!(activities.iter().any(|a| a.description == "Archive history QA"));
    assert!(activities.iter().any(|a| a.description == "Archived pharmacy QA"));
    assert!(
        activities
            .iter()
            .any(|a| a.id == "farmasi-8000003" && a.description == "Linked activity QA")
    );
    assert!(
        activities
            .iter()
            .any(|a| a.id == "farmasi-local-9000001" && a.description == "Archive history QA")
    );
    assert!(!activities.iter().any(|a| a.description.contains("Private QA secret")
        || a.description.contains("Other unit secret")
        || a.description.contains("Other archive secret")));
    app.assert_database_has("farmasi_activities", json!({"description":"Archived pharmacy QA"}))
        .await;
    app.get("/actions/get_activities.php")
        .acting_as(&user)
        .await
        .assert_ok();
    Ok(())
}

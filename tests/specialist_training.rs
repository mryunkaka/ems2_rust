use app::models::UserRh;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn specialist_training_validates_dates_permissions_and_persists(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Training QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Training QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let manager_id = manager.id as i32;
    laravel::db::query!("UPDATE user_rh SET division='Medical Affair' WHERE id={manager_id}")
        .statement()
        .await?;
    let input = json!({ "user_id": staff.id, "training_name": "Pelatihan QA", "provider_name": "Roxwood",
        "category": "Klinis", "certificate_number": "QA-123", "start_date": "2026-12-01",
        "end_date": "2026-12-02", "status": "completed", "notes": "Pengujian" });
    app.get("/dashboard/specialist-training")
        .await
        .assert_redirect_to("/login");
    app.get("/dashboard/specialist-training")
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.post("/dashboard/specialist-training")
        .acting_as(&staff)
        .json(input.clone())
        .await
        .assert_forbidden();
    let mut invalid = input.clone();
    invalid["end_date"] = json!("2026-11-30");
    app.post("/dashboard/specialist-training")
        .acting_as(&manager)
        .json(invalid)
        .await
        .assert_status(422);
    app.post("/dashboard/specialist-training")
        .acting_as(&manager)
        .json(input)
        .await
        .assert_redirect();
    app.assert_database_has(
        "specialist_training_records",
        json!({ "user_id": staff.id, "training_name": "Pelatihan QA", "status": "completed" }),
    )
    .await;
    app.get("/dashboard/specialist-training")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("SpecialistTraining")
        .equals("trainings.0.training_name", "Pelatihan QA");
    laravel::db::query!(
        r#"INSERT INTO specialist_training_source_snapshots
        (training_code,unit_code,user_name,training_name,category,start_date,status)
        VALUES ('SOURCE-QA','roxwood','Sumber QA','Pelatihan Sumber','Klinis','2026-12-03','ongoing'),
               ('OTHER-QA','alta','Unit Lain','Pelatihan Lain','Klinis','2026-12-04','ongoing')"#
    )
    .statement()
    .await?;
    app.get("/dashboard/specialist-training")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("SpecialistTraining")
        .equals("trainings.0.training_name", "Pelatihan Sumber")
        .equals("trainings.1.training_name", "Pelatihan QA");
    Ok(())
}

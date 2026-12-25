use app::models::UserRh;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn legacy_emt_actions_preserve_permissions_and_delivery_limits(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Legacy EMT Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Legacy EMT Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let path = "/dashboard/emt_doj_action.php";
    let create = json!({"action":"create_emt","full_name":"QA DOJ","cid":"QA123789","target_patients":1});
    app.post(path)
        .acting_as(&staff)
        .json(create.clone())
        .await
        .assert_forbidden();
    app.post(path).acting_as(&manager).json(create).await.assert_redirect();
    let id = laravel::db::query!("SELECT id FROM emt_doj WHERE cid='QA123789'")
        .select_one()
        .await?
        .or_abort(500)?
        .try_get::<i64>("id")?;
    app.post(path).acting_as(&manager)
        .json(json!({"action":"update_emt","emt_id":id,"full_name":"QA DOJ Updated","cid":"QA123789","target_patients":2,"is_active":1}))
        .await.assert_redirect();
    app.post(path)
        .acting_as(&manager)
        .json(json!({"action":"create_delivery","emt_id":id}))
        .await
        .assert_redirect();
    let delivery = laravel::db::query!("SELECT id FROM emt_doj_deliveries WHERE emt_id={id}")
        .select_one()
        .await?
        .or_abort(500)?
        .try_get::<i64>("id")?;
    app.post(path)
        .acting_as(&staff)
        .json(json!({"action":"delete_delivery","delivery_id":delivery}))
        .await
        .assert_forbidden();
    app.post(path)
        .acting_as(&manager)
        .json(json!({"action":"delete_delivery","delivery_id":delivery}))
        .await
        .assert_redirect();
    app.post(path)
        .acting_as(&manager)
        .json(json!({"action":"delete_emt","emt_id":id}))
        .await
        .assert_redirect();
    app.post(path)
        .acting_as(&manager)
        .json(json!({"action":"create_emt","full_name":"QA","cid":"QA123789","target_patients":0}))
        .await
        .assert_status(422);
    Ok(())
}

#[laravel::test]
async fn emt_doj_enforces_targets_and_manager_permissions(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "EMT QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "EMT QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let path = "/dashboard/emt-doj";
    let form = json!({"name":"QA EMT","cid":"QA123456","target":1,"active":true});
    app.get(path)
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .component("EmtDoj");
    app.post(path)
        .acting_as(&staff)
        .json(form.clone())
        .await
        .assert_forbidden();
    app.post(path).acting_as(&manager).json(form).await.assert_redirect();
    let id = laravel::db::query!("SELECT id FROM emt_doj WHERE cid='QA123456'")
        .select_one()
        .await?
        .or_abort(500)?
        .try_get::<i64>("id")?;
    let delivery = format!("{path}/deliveries");
    app.post(&delivery)
        .acting_as(&staff)
        .json(json!({"emt_id":id}))
        .await
        .assert_forbidden();
    app.post(&delivery)
        .acting_as(&manager)
        .json(json!({"emt_id":id}))
        .await
        .assert_redirect();
    app.post(&delivery)
        .acting_as(&manager)
        .json(json!({"emt_id":id}))
        .await
        .assert_status(422);
    app.post(&format!("{path}/{id}/delete"))
        .acting_as(&manager)
        .await
        .assert_redirect();
    Ok(())
}

#[laravel::test]
async fn emt_doj_accepts_probation_managers_and_normalizes_citizen_ids(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "EMT Probation QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Probation Manager",
        unit_code: "roxwood"
    })
    .await?;
    let path = "/dashboard/emt-doj";
    app.post(path)
        .acting_as(&manager)
        .json(json!({"name":"EMT QA","cid":"123456","target":1,"active":true}))
        .await
        .assert_status(422);
    app.post(path)
        .acting_as(&manager)
        .json(json!({"name":"EMT QA","cid":"qa-123456","target":1,"active":true}))
        .await
        .assert_redirect();
    let saved = laravel::db::query!("SELECT id FROM emt_doj WHERE cid='QA123456'")
        .select_one()
        .await?;
    assert!(saved.is_some());
    app.post(path)
        .acting_as(&manager)
        .json(json!({"name":"Duplicate","cid":"QA123456","target":1,"active":true}))
        .await
        .assert_status(422);
    Ok(())
}

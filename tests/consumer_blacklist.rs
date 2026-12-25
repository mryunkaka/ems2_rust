use app::models::UserRh;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn consumer_blacklist_is_scoped_and_can_be_disabled(app: Application) -> laravel::Result<()> {
    let manager = create_user("Blacklist QA Manager", "Manager", "roxwood").await?;
    let staff = create_user("Blacklist QA Staff", "Staff", "roxwood").await?;
    let other = create_user("Blacklist QA Other", "Manager", "alta").await?;
    laravel::db::query!("UPDATE user_rh SET division='General Affair' WHERE id={manager.id}")
        .statement()
        .await?;
    let input = json!({ "citizen_id": " qa1234 ", "note": "Pengujian" });
    app.get("/dashboard/consumer-blacklist")
        .await
        .assert_redirect_to("/login");
    app.post("/dashboard/consumer-blacklist")
        .acting_as(&staff)
        .json(input.clone())
        .await
        .assert_forbidden();
    app.post("/dashboard/consumer-blacklist")
        .acting_as(&manager)
        .json(input.clone())
        .await
        .assert_redirect();
    app.post("/dashboard/consumer-blacklist")
        .acting_as(&manager)
        .json(input)
        .await
        .assert_redirect();
    let count = laravel::db::query!("SELECT COUNT(*) AS n FROM consumer_blacklist WHERE consumer_name_key='QA1234'")
        .select_one()
        .await?
        .or_abort(500)?
        .try_get::<i64>("n")?;
    assert_eq!(count, 1);
    let row = laravel::db::query!("SELECT id FROM consumer_blacklist WHERE consumer_name_key = 'QA1234'")
        .select_one()
        .await?
        .or_abort(500)?;
    let id: i64 = row.try_get("id")?;
    let url = format!("/dashboard/consumer-blacklist/{id}/state");
    app.post(&url)
        .acting_as(&other)
        .json(json!({ "active": false }))
        .await
        .assert_forbidden();
    app.post(&url)
        .acting_as(&manager)
        .json(json!({ "active": false }))
        .await
        .assert_redirect();
    app.assert_database_has("consumer_blacklist", json!({ "id": id, "is_active": 0 }))
        .await;
    app.post(&format!("/dashboard/consumer-blacklist/{id}/update"))
        .acting_as(&manager)
        .json(json!({ "citizen_id": "QA1234", "note": "Diperbarui" }))
        .await
        .assert_redirect();
    app.get("/dashboard/consumer-blacklist")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("ConsumerBlacklist")
        .has("entries");
    Ok(())
}

async fn create_user(full_name: &str, role: &str, unit_code: &str) -> laravel::Result<UserRh> {
    create!(UserRh {
        full_name,
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role,
        unit_code
    })
    .await
}

#[laravel::test]
async fn legacy_blacklist_is_global_and_requires_division_access(app: Application) -> laravel::Result<()> {
    use laravel::db;
    let roxwood = create_user("Blacklist GA Roxwood", "Manager", "roxwood").await?;
    let alta = create_user("Blacklist GA Alta", "Manager", "alta").await?;
    let outsider = create_user("Blacklist Outsider", "Manager", "roxwood").await?;
    db::query!("UPDATE user_rh SET division='General Affair' WHERE id IN ({roxwood.id},{alta.id})")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET division='Medical Affair' WHERE id={outsider.id}")
        .statement()
        .await?;
    let path = "/dashboard/blacklist_names.php";
    let create = json!({"action":"create","consumer_name":"QA123456","note":"QA"});
    app.post(path)
        .acting_as(&outsider)
        .json(create.clone())
        .await
        .assert_forbidden();
    app.post(path)
        .acting_as(&roxwood)
        .json(create.clone())
        .await
        .assert_redirect();
    app.get("/dashboard/pharmacy-summary/eligibility?citizen_id=QA123456")
        .acting_as(&alta)
        .await
        .assert_ok()
        .assert_json_fragment(json!({"eligible":false,"mdt_status":"blocked"}));
    app.post(path).acting_as(&alta).json(create).await.assert_redirect();
    let id: i64 = db::query!("SELECT id FROM consumer_blacklist WHERE consumer_name_key='QA123456'")
        .select_one()
        .await?
        .unwrap()
        .try_get("id")?;
    app.post(path)
        .acting_as(&alta)
        .json(json!({"action":"toggle","id":id,"target_state":"0"}))
        .await
        .assert_redirect();
    app.assert_database_has("consumer_blacklist", json!({"id":id,"is_active":0}))
        .await;
    app.post(path)
        .acting_as(&roxwood)
        .json(json!({"action":"create","consumer_name":"QA123456","note":"Reactivated"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "consumer_blacklist",
        json!({"id":id,"is_active":1,"note":"Reactivated"}),
    )
    .await;
    app.post(path)
        .acting_as(&alta)
        .json(json!({"action":"update","id":id,"consumer_name":"QA654321","note":"Updated"}))
        .await
        .assert_redirect();
    app.assert_database_has("consumer_blacklist", json!({"id":id,"consumer_name_key":"QA654321"}))
        .await;
    Ok(())
}

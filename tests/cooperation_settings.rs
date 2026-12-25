use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn legacy_cooperation_settings_preserve_member_history_and_enforce_access(
    app: Application,
) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "QA Legacy GA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "QA Legacy Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='General Affair' WHERE id={manager.id}")
        .statement()
        .await?;
    let path = "/dashboard/general_affair_kerjasama_action.php";
    let fields = [
        ("action", "create_cooperation"),
        ("institution_name", "QA Legacy Institution"),
        ("period_type", "weekly"),
        ("claim_scope", "per_person"),
        ("calculation_mode", "per_member_auto"),
        ("bandage_qty", "2"),
        ("ifaks_qty", "1"),
        ("painkiller_qty", "0"),
        ("members[0][citizen_id]", "QA123456"),
        ("members[0][member_name]", "Member One"),
        ("members[1][citizen_id]", "QA654321"),
        ("members[1][member_name]", "Member Two"),
    ];
    app.post(path).acting_as(&staff).form(fields).await.assert_forbidden();
    app.post(path)
        .acting_as(&manager)
        .form(fields)
        .await
        .assert_redirect_to("/dashboard/cooperation-settings");
    let id = db::query!("SELECT id FROM general_affair_cooperations WHERE institution_name='QA Legacy Institution'")
        .select_one()
        .await?
        .or_abort(500)?
        .try_get::<i64>("id")?;
    let member_id = db::query!(
        "SELECT id FROM general_affair_cooperation_members WHERE cooperation_id={id} AND citizen_id='QA123456'"
    )
    .select_one()
    .await?
    .or_abort(500)?
    .try_get::<i64>("id")?;
    let id_text = id.to_string();
    app.post(path)
        .acting_as(&manager)
        .form([
            ("action", "update_cooperation"),
            ("cooperation_id", id_text.as_str()),
            ("institution_name", "QA Legacy Institution"),
            ("period_type", "daily"),
            ("bandage_qty", "3"),
            ("members[0][citizen_id]", "QA123456"),
            ("members[0][member_name]", "Updated Member"),
        ])
        .await
        .assert_redirect_to("/dashboard/cooperation-settings");
    app.assert_database_has(
        "general_affair_cooperation_members",
        json!({"id":member_id,"member_name":"Updated Member","is_active":1}),
    )
    .await;
    app.assert_database_has(
        "general_affair_cooperation_members",
        json!({"cooperation_id":id,"citizen_id":"QA654321","is_active":0}),
    )
    .await;
    app.post(path)
        .acting_as(&manager)
        .form([
            ("action", "toggle_cooperation_status"),
            ("cooperation_id", id_text.as_str()),
            ("is_active", "0"),
        ])
        .await
        .assert_redirect_to("/dashboard/cooperation-settings");
    app.post(path)
        .acting_as(&manager)
        .json(json!({
            "action":"create_cooperation","institution_name":"QA Conflicting Institution",
            "period_type":"daily","bandage_qty":1,"members":[{"citizen_id":"QA123456"}]
        }))
        .await
        .assert_redirect_to("/dashboard/cooperation-settings");
    app.post(path)
        .acting_as(&manager)
        .json(json!({
            "action":"toggle_cooperation_status","cooperation_id":id,"is_active":1
        }))
        .await
        .assert_status(422);
    db::query!("INSERT INTO general_affair_cooperation_inputs (code,unit_code,cooperation_id,document_at,setting_snapshot,quota_snapshot,medicine_total) VALUES ('QA-REFERENCE','roxwood',{id},'2026-12-17 10:00','{{}}','1x',10)")
        .statement().await?;
    app.post(path)
        .acting_as(&manager)
        .json(json!({
            "action":"delete_cooperation","cooperation_id":id
        }))
        .await
        .assert_status(422);
    db::query!("DELETE FROM general_affair_cooperation_inputs WHERE code='QA-REFERENCE'")
        .statement()
        .await?;
    app.post(path)
        .acting_as(&manager)
        .form([("action", "delete_cooperation"), ("cooperation_id", id_text.as_str())])
        .await
        .assert_redirect_to("/dashboard/cooperation-settings");
    Ok(())
}

#[laravel::test]
async fn cooperation_history_groups_claims_and_scopes_exports(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "QA History Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood",
    })
    .await?;
    db::query!("UPDATE user_rh SET division='General Affair' WHERE id={manager.id}")
        .statement()
        .await?;
    let institution = db::query!("INSERT INTO general_affair_cooperations (unit_code,institution_name,period_type) VALUES ('roxwood','QA History Institution','weekly') RETURNING id")
        .select_one().await?.or_abort(500)?.try_get::<i64>("id")?;
    let member = db::query!("INSERT INTO general_affair_cooperation_members (cooperation_id,citizen_id,member_name) VALUES ({institution},'QA-123','QA Member') RETURNING id")
        .select_one().await?.or_abort(500)?.try_get::<i64>("id")?;
    let package = db::query!("INSERT INTO packages (name,price) VALUES ('QA Paket',100) RETURNING id")
        .select_one()
        .await?
        .or_abort(500)?
        .try_get::<i32>("id")?;
    db::query!(r#"INSERT INTO sales
        (consumer_name,medic_name,medic_jabatan,package_id,package_name,price,tx_hash,created_at,
         cooperation_id,cooperation_member_id,cooperation_claimed_free,cooperation_discount_amount,
         cooperation_period_type,cooperation_period_key)
        VALUES ('QA-123','QA Medic','Paramedic',{package},'Paket A',0,md5(random()::text)||md5(random()::text),'2026-12-01 10:30',
            {institution},{member},1,100,'weekly','2026-W49'),
          ('QA-123','QA Medic','Paramedic',{package},'Paket B',0,md5(random()::text)||md5(random()::text),'2026-12-01 10:30',
            {institution},{member},1,200,'weekly','2026-W49')"#).statement().await?;
    let query = "?range=custom&from=2026-12-01&to=2026-12-01";
    app.get(&format!("/dashboard/cooperation-history{query}"))
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("rows.0.count", 2)
        .equals("rows.0.discount", 300)
        .equals("rows.0.citizen", "QA123")
        .equals("rows.0.period", "30 Nov 2026 - 06 Dec 2026");
    app.get(&format!(
        "/dashboard/general_affair_kerjasama_history_export.php{query}"
    ))
    .acting_as(&manager)
    .await
    .assert_ok();
    app.get("/dashboard/general_affair_kerjasama_history_export.php")
        .await
        .assert_redirect_to("/login");
    Ok(())
}

#[laravel::test]
async fn cooperation_settings_validate_members_and_unit_access(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "GA QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Other QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "other"
    })
    .await?;
    let actor = manager.id as i32;
    db::query!("UPDATE user_rh SET division='General Affair' WHERE id={actor}")
        .statement()
        .await?;
    let path = "/dashboard/cooperation-settings";
    let payload = json!({"name":"QA Institution","period":"daily","scope":"per_person","mode":"manual",
        "bandage":2,"ifaks":1,"painkiller":0,"notes":"QA","members":[{"citizen_id":"QA123456","member_name":"QA Member"}]});
    app.get(path)
        .acting_as(&other)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.post(path)
        .acting_as(&manager)
        .json(payload.clone())
        .await
        .assert_redirect();
    app.get(path)
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("CooperationSettings");
    app.post(path)
        .acting_as(&manager)
        .json(payload.clone())
        .await
        .assert_status(422);
    let id = db::query!("SELECT id FROM general_affair_cooperations WHERE institution_name='QA Institution'")
        .select_one()
        .await?
        .or_abort(500)?
        .try_get::<i64>("id")?;
    app.post(&format!("{path}/{id}"))
        .acting_as(&manager)
        .json(payload)
        .await
        .assert_redirect();
    app.post(&format!("{path}/{id}/status"))
        .acting_as(&manager)
        .json(json!({"active":false}))
        .await
        .assert_redirect();
    app.get("/dashboard/cooperation-history")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("CooperationHistory");
    app.get("/dashboard/cooperation-history/export")
        .acting_as(&manager)
        .await
        .assert_ok();
    app.post(&format!("{path}/{id}/delete"))
        .acting_as(&manager)
        .await
        .assert_redirect();
    Ok(())
}

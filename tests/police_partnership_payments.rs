use app::models::UserRh;
use laravel::db;
mod support;

use laravel::storage;
use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn police_recap_unit_selection_uses_account_permission(app: Application) -> laravel::Result<()> {
    let director = create!(UserRh {
        full_name: "Police Unit Director QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/dashboard/police-partnership/recap?unit=alta")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit_code", "roxwood")
        .equals("can_choose_unit", false);
    db::query!("UPDATE user_rh SET can_view_all_units=1 WHERE id={director.id}")
        .statement()
        .await?;
    app.get("/dashboard/police-partnership/recap?unit=alta")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit_code", "alta")
        .equals("can_choose_unit", true);
    app.get("/dashboard/police-partnership?unit=alta")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit_code", "alta");
    let id: i32 = db::query!(
        "INSERT INTO police_partnership_records
        (police_badge_no,action_type,service_date,input_by_name,unit_code)
        VALUES ('QA-TAB','Treatment','2026-01-06','QA Tab','alta') RETURNING id"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get("id")?;
    let url = format!("/dashboard/police-partnership/{id}/delete?unit=alta");
    let session = json!({(format!("ems_active_unit_{}", director.id)): "roxwood"});
    db::query!("UPDATE user_rh SET can_view_all_units=0 WHERE id={director.id}")
        .statement()
        .await?;
    app.post(&url)
        .acting_as(&director)
        .with_session(session.clone())
        .await
        .assert_forbidden();
    app.assert_database_has("police_partnership_records", json!({"id":id,"unit_code":"alta"}))
        .await;
    db::query!("UPDATE user_rh SET can_view_all_units=1 WHERE id={director.id}")
        .statement()
        .await?;
    app.post(&url)
        .acting_as(&director)
        .with_session(session)
        .await
        .assert_redirect_to("/dashboard/police-partnership?unit=alta");
    app.assert_database_missing("police_partnership_records", json!({"id":id}))
        .await;
    Ok(())
}

#[laravel::test]
async fn police_legacy_name_groups_support_detail_and_native_payment(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Police Group Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!(
        r#"INSERT INTO police_partnership_records
        (police_badge_no,action_type,service_date,service_at,input_by_name,unit_code)
        VALUES ('QA-N1','Treatment','2026-01-05','2026-01-06 12:00','Legacy Medic','roxwood'),
               ('QA-N2','Treatment','2026-01-06',NULL,'Legacy Medic','alta'),
               ('QA-N3','Treatment','2026-01-06',NULL,'Different Medic','roxwood')"#
    )
    .statement()
    .await?;
    db::query!(
        r#"INSERT INTO police_partnership_records
        (police_badge_no,action_type,service_date,input_by_user_id,input_by_name,unit_code)
        VALUES ('QA-N4','Treatment','2026-01-06',{manager.id},'Legacy Medic','roxwood')"#
    )
    .statement()
    .await?;
    let detail =
        "/dashboard/police-partnership/recap/0/details?range=custom&from=2026-01-06&to=2026-01-06&name=Legacy%20Medic";
    app.get(detail).acting_as(&manager).await.assert_ok();
    app.post("/dashboard/police-partnership/recap/pricing")
        .acting_as(&manager)
        .json(json!({"from":"2026-01-06","to":"2026-01-06","unit_code":"alta",
            "pricing_mode":"per_week","total_amount":101}))
        .await
        .assert_forbidden();
    app.post("/dashboard/police-partnership/recap/payment")
        .acting_as(&manager)
        .json(
            json!({"input_by_user_id":null,"input_by_name":"Legacy Medic","from":"2026-01-06",
            "to":"2026-01-06","unit_code":"alta","pay_method":"direct"}),
        )
        .await
        .assert_forbidden();
    app.assert_database_has(
        "police_partnership_records",
        json!({"police_badge_no":"QA-N1","payment_status":"pending"}),
    )
    .await;
    app.post("/dashboard/police-partnership/recap/pricing")
        .acting_as(&manager)
        .json(json!({"from":"2026-01-06","to":"2026-01-06","unit_code":"roxwood",
            "pricing_mode":"per_week","total_amount":100}))
        .await
        .assert_redirect();
    for (badge, amount) in [("QA-N1", 33), ("QA-N3", 34), ("QA-N4", 33)] {
        app.assert_database_has(
            "police_partnership_records",
            json!({"police_badge_no":badge,"amount":amount}),
        )
        .await;
    }
    app.post("/dashboard/police-partnership/recap/payment")
        .acting_as(&manager)
        .json(
            json!({"input_by_user_id":null,"input_by_name":"Legacy Medic","from":"2026-01-06",
            "to":"2026-01-06","unit_code":"roxwood","pay_method":"direct"}),
        )
        .await
        .assert_redirect();
    app.assert_database_has(
        "police_partnership_records",
        json!({"police_badge_no":"QA-N1","payment_status":"paid"}),
    )
    .await;
    app.assert_database_has(
        "police_partnership_records",
        json!({"police_badge_no":"QA-N2","payment_status":"pending"}),
    )
    .await;
    app.assert_database_has(
        "police_partnership_records",
        json!({"police_badge_no":"QA-N3","payment_status":"pending"}),
    )
    .await;
    app.assert_database_has(
        "police_partnership_records",
        json!({"police_badge_no":"QA-N4","payment_status":"pending"}),
    )
    .await;
    app.get("/dashboard/police-partnership/recap/0/details?range=week3")
        .acting_as(&manager)
        .await
        .assert_status(400);
    Ok(())
}

#[laravel::test]
async fn police_actions_respect_ownership_and_reset_pricing_status(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("public")?;
    let owner = create!(UserRh {
        full_name: "Police Action Owner",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Police Action Other",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let manager = create!(UserRh {
        full_name: "Police Action Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    disk.put("police-partnership/badges/qa.jpg", b"QA".as_slice()).await?;
    let id: i32 = db::query!(r#"INSERT INTO police_partnership_records
        (police_badge_no,action_type,service_date,input_by_user_id,input_by_name,unit_code,badge_file_path,payment_status,paid_by)
        VALUES ('QA-ACTION','Treatment','2026-01-05',{owner.id},'Owner','roxwood','police-partnership/badges/qa.jpg','paid','Manager')
        RETURNING id"#).select_one().await?.unwrap().try_get("id")?;
    let action = "/dashboard/police_partnership_action.php";
    app.post(action)
        .acting_as(&other)
        .json(json!({"action":"delete_record","id":id}))
        .await
        .assert_not_found();
    app.post(action)
        .acting_as(&owner)
        .json(json!({"action":"update_amount","id":id,"amount":20}))
        .await
        .assert_forbidden();
    app.post(action)
        .acting_as(&manager)
        .json(json!({"action":"update_pricing","range_start":"2026-01-05",
        "range_end":"2026-01-11","pricing_mode":"per_week","total_amount":101}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "police_partnership_records",
        json!({"id":id,"amount":101,"payment_status":"pending","paid_by":null}),
    )
    .await;
    app.post(action)
        .acting_as(&manager)
        .json(json!({"action":"update_amount","id":id,"amount":250}))
        .await
        .assert_redirect();
    app.assert_database_has("police_partnership_records", json!({"id":id,"amount":250}))
        .await;
    app.post(action)
        .acting_as(&owner)
        .json(json!({"action":"delete_record","id":id}))
        .await
        .assert_redirect();
    disk.assert_missing("police-partnership/badges/qa.jpg").await;
    Ok(())
}

#[laravel::test]
async fn police_recap_export_checks_access_and_date_ranges(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Police Export Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Police Export Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let url = "/dashboard/police_partnership_recap_export.php?range=custom&from=2026-01-05&to=2026-01-11";
    for path in [
        "/dashboard/police-partnership/recap",
        "/dashboard/police_partnership_recap.php",
        "/dashboard/police-partnership/recap/1/details?range=week3",
    ] {
        app.get(path).await.assert_redirect_to("/login");
        app.get(path)
            .acting_as(&staff)
            .header("Accept", "application/json")
            .await
            .assert_forbidden();
        app.get(path).acting_as(&manager).await.assert_ok();
    }
    app.get(url).await.assert_redirect_to("/login");
    app.get(url)
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get(url)
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_header_contains("content-disposition", ".xlsx");
    app.get("/dashboard/police-partnership/recap/export?range=custom&from=2026-01-11&to=2026-01-05")
        .acting_as(&manager)
        .await
        .assert_redirect();
    for range in ["today", "yesterday", "last7", "month1", "week3"] {
        app.get(&format!("/dashboard/police-partnership/recap/export?range={range}"))
            .acting_as(&manager)
            .await
            .assert_ok();
    }
    Ok(())
}

#[laravel::test]
async fn legacy_police_payment_respects_unit_dates_and_recipient(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Police QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Police QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let outsider = create!(UserRh {
        full_name: "Police QA Other Unit",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    let subject = staff.id as i32;
    db::query!(
        r#"INSERT INTO police_partnership_records
        (police_badge_no,action_type,service_date,service_at,input_by_user_id,input_by_name,unit_code)
        VALUES ('QA1','Treatment','2026-01-05',NULL,{subject},'QA Staff','roxwood'),
               ('QA2','Treatment','2026-01-06','2026-01-06 10:00',{subject},'QA Staff','roxwood'),
               ('QA3','Treatment','2026-01-12',NULL,{subject},'QA Staff','roxwood'),
               ('QA4','Treatment','2026-01-05',NULL,{subject},'QA Staff','alta'),
               ('QA5','Treatment','2026-01-05',NULL,NULL,'Legacy Name','roxwood')"#
    )
    .statement()
    .await?;
    let payload = json!({"input_by_user_id":subject.to_string(),"input_by_name":"QA Staff",
        "range_start":"2026-01-05","range_end":"2026-01-11","pay_method":"titip","titip_to":outsider.id});
    let url = "/dashboard/police_partnership_pay_process.php";
    app.post(url)
        .acting_as(&staff)
        .json(payload.clone())
        .await
        .assert_forbidden();
    app.post(url).acting_as(&manager).json(payload).await.assert_status(422);
    app.post(url)
        .acting_as(&manager)
        .json(
            json!({"input_by_user_id":subject.to_string(),"input_by_name":"QA Staff",
        "range_start":"2026-01-05","range_end":"2026-01-11","pay_method":"titip","titip_to":subject}),
        )
        .await
        .assert_ok();
    app.assert_database_has(
        "police_partnership_records",
        json!({"police_badge_no":"QA1","payment_status":"paid",
        "paid_by":"Titip ke: Police QA Staff (oleh Police QA Manager)"}),
    )
    .await;
    app.assert_database_has(
        "police_partnership_records",
        json!({"police_badge_no":"QA3","payment_status":"pending"}),
    )
    .await;
    app.assert_database_has(
        "police_partnership_records",
        json!({"police_badge_no":"QA4","payment_status":"pending"}),
    )
    .await;
    app.post(url)
        .acting_as(&manager)
        .json(json!({"input_by_name":"Legacy Name",
        "range_start":"2026-01-05","range_end":"2026-01-11","pay_method":"direct"}))
        .await
        .assert_ok();
    app.assert_database_has(
        "police_partnership_records",
        json!({"police_badge_no":"QA5","payment_status":"paid"}),
    )
    .await;
    Ok(())
}

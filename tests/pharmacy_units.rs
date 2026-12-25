use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn pharmacy_daily_summary_period_rankings_and_monthly_duty_are_independent(
    app: Application,
) -> laravel::Result<()> {
    let medic = create!(UserRh {
        full_name: "Pharmacy Summary Period QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id = medic.id as i32;
    let package =
        db::query!("INSERT INTO packages (name,price,unit_code) VALUES ('QA Period',100,'roxwood') RETURNING id")
            .select_one()
            .await?
            .or_abort(500)?;
    let package_id: i32 = package.try_get("id")?;
    db::query!(
        r#"INSERT INTO sales (consumer_name,medic_name,medic_user_id,medic_jabatan,unit_code,
        package_id,package_name,price,qty_bandage,qty_ifaks,qty_painkiller,tx_hash,created_at)
        SELECT 'QA-PERIOD','QA Medic',{id},'Paramedic','roxwood',{package_id},'QA Period',100,2,1,1,
          md5(random()::text)||md5(random()::text),
          (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date::timestamp + offset_day * INTERVAL '1 day'
        FROM (VALUES (0),(0),(-1)) AS days(offset_day)"#
    )
    .statement()
    .await?;
    db::query!(
        r#"INSERT INTO user_farmasi_sessions (user_id,medic_name,session_start,session_end,duration_seconds)
        SELECT {id},'QA Medic',date_trunc('month',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - INTERVAL '1 hour',
          date_trunc('month',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') + INTERVAL '1 hour',7200"#
    )
    .statement()
    .await?;
    app.get("/dashboard/pharmacy-summary?range=yesterday&search=unmatched")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("summary.transaction_count", 1)
        .equals("today_summary.transaction_count", 2)
        .equals("today_summary.item_count", 8)
        .equals("top_consumers.0.period", "Mingguan")
        .equals("top_consumers.2.period", "3 Bulan")
        .equals("top_consumers.2.transaction_count", 3);
    Ok(())
}

#[laravel::test]
async fn monthly_pharmacy_duty_respects_api_controls_and_authentication(app: Application) -> laravel::Result<()> {
    let medic = create!(UserRh {
        full_name: "QA Monthly Duty",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("INSERT INTO system_api_controls (control_key,is_enabled) VALUES ('medical_center',0) ON CONFLICT (control_key) DO UPDATE SET is_enabled=0")
        .statement().await?;
    app.get("/ajax/farmasi_monthly_duty.php").await.assert_redirect();
    app.get("/dashboard/pharmacy-summary/monthly-duty")
        .acting_as(&medic)
        .await
        .assert_json(json!({"success":false}));
    app.get("/ajax/farmasi_monthly_duty.php")
        .acting_as(&medic)
        .await
        .assert_status(502)
        .assert_header("cache-control", "no-store, private")
        .assert_json(json!({"success":false,"message":"Data jam duty sementara tidak tersedia."}));
    Ok(())
}

#[laravel::test]
async fn pharmacy_transactions_presence_and_settings_are_scoped_to_units(app: Application) -> laravel::Result<()> {
    let alta = create!(UserRh {
        full_name: "Pharmacy Alta QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    let alta_id = alta.id as i32;
    db::query!("UPDATE user_rh SET position='paramedic' WHERE id={alta_id}")
        .statement()
        .await?;
    let second = create!(UserRh {
        full_name: "Pharmacy Alta Second QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    let second_id = second.id as i32;
    db::query!("UPDATE user_rh SET position='paramedic' WHERE id={second_id}")
        .statement()
        .await?;
    let director = create!(UserRh {
        full_name: "Programmer Roxwood",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET can_view_all_units=1 WHERE id={director.id}")
        .statement()
        .await?;
    let director = UserRh::find_or_fail(director.id).await?;
    let package =
        db::query!("INSERT INTO packages (name,price,unit_code) VALUES ('PAKET A QA',2000,'alta') RETURNING id")
            .select_one()
            .await?
            .unwrap();
    let package_id: i32 = package.try_get("id")?;
    db::query!("INSERT INTO consumer_profiles (citizen_id,name) VALUES ('UNITQA123','QA Consumer')")
        .statement()
        .await?;
    app.post("/dashboard/pharmacy-summary/settings?unit=alta")
        .acting_as(&director)
        .json(json!({"max_online_medics": 1, "max_duty_minutes": 0, "auto_offline_minutes": 5, "cooldown_minutes": 0}))
        .await
        .assert_redirect();
    app.post("/dashboard/pharmacy-summary/status")
        .acting_as(&alta)
        .json(json!({"status": "online"}))
        .await
        .assert_redirect();
    app.post("/dashboard/pharmacy-summary/status")
        .acting_as(&second)
        .json(json!({"status":"online"}))
        .await
        .assert_status(422);
    app.post("/dashboard/pharmacy-summary?unit=alta")
        .acting_as(&director)
        .json(json!({"consumer_name":"UNITQA123","package_mode":"bundle","package_main":package_id}))
        .await
        .assert_status(403);
    app.post("/dashboard/pharmacy-summary")
        .acting_as(&alta)
        .json(json!({"consumer_name":"UNITQA123","package_mode":"bundle","package_main":package_id}))
        .await
        .assert_redirect();
    app.get("/dashboard/pharmacy-summary?unit=roxwood")
        .acting_as(&alta)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit", "alta")
        .equals("summary.transaction_count", 1)
        .equals("online_medics.max_online_medics", 1);
    app.get("/dashboard/pharmacy-summary?unit=roxwood")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("summary.transaction_count", 0)
        .equals("online_medics.max_online_medics", 0);
    app.get("/dashboard/pharmacy-summary?unit=alta")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("summary.transaction_count", 0)
        .equals("can_operate_unit", false);
    let session = json!({(format!("ems_active_unit_{}", director.id)): "alta"});
    app.get("/actions/get_online_medics.php")
        .acting_as(&director)
        .with_session(session.clone())
        .await
        .assert_ok()
        .assert_json_path("0.user_id", alta_id);
    app.get("/dashboard/pharmacy-summary/presence")
        .acting_as(&director)
        .with_session(session.clone())
        .await
        .assert_ok()
        .assert_json_path("max_online_medics", 1);
    app.get("/dashboard/pharmacy-summary/buyers?query=UNITQA")
        .acting_as(&director)
        .with_session(session.clone())
        .await
        .assert_ok()
        .assert_json_path("0.citizen_id", "UNITQA123");
    app.get("/dashboard/pharmacy-summary/eligibility?citizen_id=UNITQA123")
        .acting_as(&director)
        .with_session(session.clone())
        .await
        .assert_ok()
        .assert_json_path("eligible", false);
    app.get("/actions/get_online_medics.php?unit=roxwood")
        .acting_as(&director)
        .with_session(session.clone())
        .await
        .assert_ok()
        .assert_json(json!([]));
    db::query!("UPDATE user_rh SET can_view_all_units=0 WHERE id={director.id}")
        .statement()
        .await?;
    for path in [
        "/actions/get_online_medics.php?unit=alta",
        "/dashboard/pharmacy-summary/buyers?unit=alta&query=UNITQA",
    ] {
        app.get(path)
            .acting_as(&director)
            .with_session(session.clone())
            .await
            .assert_ok()
            .assert_json(json!([]));
    }
    for unit in ["alta", "invalid"] {
        app.post(&format!("/dashboard/pharmacy-summary/settings?unit={unit}"))
            .acting_as(&director)
            .with_session(session.clone())
            .json(json!({"max_online_medics": 9, "max_duty_minutes": 0, "auto_offline_minutes": 5, "cooldown_minutes": 0}))
            .await
            .assert_forbidden();
    }
    app.get("/dashboard/pharmacy-summary?unit=roxwood")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("online_medics.max_online_medics", 0);
    db::query!("UPDATE user_rh SET can_view_all_units=1 WHERE id={director.id}")
        .statement()
        .await?;
    app.assert_database_has("sales", json!({"consumer_name":"UNITQA123","unit_code":"alta"}))
        .await;
    app.assert_database_has(
        "farmasi_activities",
        json!({"activity_type":"transaction","unit_code":"alta"}),
    )
    .await;
    app.post(&format!(
        "/dashboard/pharmacy-summary/{alta_id}/force-offline?unit=roxwood"
    ))
    .acting_as(&director)
    .json(json!({"reason":"QA unit isolation"}))
    .await
    .assert_status(404);
    app.post(&format!(
        "/dashboard/pharmacy-summary/{alta_id}/force-offline?unit=alta"
    ))
    .acting_as(&director)
    .json(json!({"reason":"QA force offline"}))
    .await
    .assert_redirect();
    app.post("/dashboard/pharmacy-summary/status")
        .acting_as(&second)
        .json(json!({"status":"online"}))
        .await
        .assert_redirect();
    Ok(())
}

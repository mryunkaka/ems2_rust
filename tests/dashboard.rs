use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn dashboard_unit_selection_persists_only_for_authorized_accounts(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Programmer Roxwood",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let id = user.id as i64;
    db::query!("UPDATE user_rh SET can_view_all_units=1 WHERE id={id}")
        .statement()
        .await?;
    let login = app
        .post("/login")
        .json(json!({"full_name":"Programmer Roxwood","pin":"1234"}))
        .await;
    let selected = app.get("/dashboard?unit=alta").with_cookies_from(&login).await;
    selected
        .assert_ok()
        .assert_inertia()
        .equals("dashboard.weekly_unit", "alta");
    app.get("/dashboard")
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("dashboard.weekly_unit", "alta");
    app.get("/dashboard/dashboard_data.php?range=today")
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .await
        .assert_ok();
    let reset = app
        .get("/dashboard?unit=roxwood")
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .await;
    reset
        .assert_ok()
        .assert_inertia()
        .equals("dashboard.weekly_unit", "roxwood");
    db::query!("UPDATE user_rh SET can_view_all_units=0 WHERE id={id}")
        .statement()
        .await?;
    app.get("/dashboard?unit=alta")
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("dashboard.weekly_unit", "roxwood");
    Ok(())
}

#[laravel::test]
async fn selected_unit_follows_navigation_without_granting_access(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Programmer Roxwood",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let id = user.id as i64;
    db::query!("UPDATE user_rh SET can_view_all_units=1 WHERE id={id}")
        .statement()
        .await?;
    let login = app
        .post("/login")
        .json(json!({"full_name":"Programmer Roxwood","pin":"1234"}))
        .await;
    let selected = app.get("/dashboard?unit=alta").with_cookies_from(&login).await;
    selected
        .assert_ok()
        .assert_inertia()
        .equals("dashboard.weekly_unit", "alta");
    app.get("/dashboard/medical-ranking")
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit", "alta");
    app.get("/dashboard/police-partnership/recap")
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit_code", "alta");
    let changed = app
        .get("/dashboard/medical-ranking?unit=roxwood")
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .await;
    changed.assert_ok().assert_inertia().equals("unit", "roxwood");
    app.get("/dashboard")
        .with_cookies_from(&login)
        .with_cookies_from(&changed)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("dashboard.weekly_unit", "roxwood");
    let alta = app
        .get("/dashboard/police-partnership/recap?unit=alta")
        .with_cookies_from(&login)
        .with_cookies_from(&changed)
        .await;
    alta.assert_ok().assert_inertia().equals("unit_code", "alta");
    db::query!("UPDATE user_rh SET can_view_all_units=0 WHERE id={id}")
        .statement()
        .await?;
    app.get("/dashboard/medical-ranking")
        .with_cookies_from(&login)
        .with_cookies_from(&alta)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit", "roxwood");
    app.get("/dashboard")
        .with_cookies_from(&login)
        .with_cookies_from(&alta)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("dashboard.weekly_unit", "roxwood");
    Ok(())
}

#[laravel::test]
async fn dashboard_ranges_follow_source_defaults(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Dashboard Range QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    for query in [
        "range=unknown",
        "range=custom",
        "range=custom&from=2026-02-30&to=2026-03-01",
    ] {
        app.get(&format!("/dashboard?{query}"))
            .acting_as(&user)
            .await
            .assert_ok()
            .assert_inertia()
            .equals("dashboard.weekly.range", "week4");
    }
    app.get("/dashboard?range=today&from=invalid&to=invalid")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("dashboard.weekly.range", "today");
    app.get("/dashboard?range=custom&from=2026-03-02&to=2026-03-01")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("dashboard.weekly.range", "custom")
        .equals("dashboard.weekly.start", "2026-03-02")
        .equals("dashboard.weekly.end", "2026-03-01")
        .equals("dashboard.weekly.pharmacy.7.value", 0);
    Ok(())
}

#[laravel::test]
async fn dashboard_reflects_local_changes_and_deletions_of_linked_pharmacy_sales(
    app: Application,
) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Dashboard Linked QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let package =
        db::query!("INSERT INTO packages (name,price,unit_code) VALUES ('QA linked',2000,'roxwood') RETURNING id")
            .select_one()
            .await?
            .unwrap();
    let package_id: i32 = package.try_get("id")?;
    let sale = db::query!(
        r#"INSERT INTO sales (consumer_name,medic_name,medic_jabatan,unit_code,package_id,package_name,
           price,qty_bandage,qty_ifaks,qty_painkiller,tx_hash,audit_origin,created_at)
           VALUES ('QA','QA Medic','Staff','roxwood',{package_id},'Paket A',2000,15,5,5,'qa-linked','legacy',
           CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap();
    let sale_id: i32 = sale.try_get("id")?;
    db::query!(
        r#"INSERT INTO ems2_pharmacy_audit_sales
           (source_id,tx_hash,unit_code,source_unit_code,medic_name,consumer_name,package_name,price,
           qty_bandage,qty_ifaks,qty_painkiller,created_at)
           VALUES (1,'qa-linked','roxwood','roxwood','QA Medic','QA','Paket A',2000,15,5,5,
           CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')"#
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO ems2_pharmacy_sale_links (source_id,tx_hash,local_sale_id) VALUES (1,'qa-linked',{sale_id})"
    )
    .statement()
    .await?;
    app.get("/dashboard?range=today")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("dashboard.weekly.pharmacy.9.value", 2000);
    app.get("/dashboard/dashboard_data.php?range=today&unit=alta")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_json_fragment(json!({"total_transaksi":1,"total_income":2000,"total_paket_a":1}))
        .assert_json_path_where("top_earning.medic", |name: String| name == "QA Medic")
        .assert_json_path_where("monthly_current.bonus_40", |bonus: f64| bonus == 800.0);
    db::query!("UPDATE sales SET price=3500,qty_bandage=20 WHERE id={sale_id}")
        .statement()
        .await?;
    app.get("/dashboard?range=today")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("dashboard.weekly.pharmacy.4.value", 20)
        .equals("dashboard.weekly.pharmacy.9.value", 3500);
    db::query!("DELETE FROM sales WHERE id={sale_id}").statement().await?;
    app.get("/dashboard?range=today")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("dashboard.weekly.pharmacy.9.value", 0);
    Ok(())
}

#[laravel::test]
async fn trainee_dashboard_only_exposes_medical_summary(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Trainee Dashboard QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id = user.id as i32;
    db::query!("UPDATE user_rh SET position='trainee' WHERE id={id}")
        .statement()
        .await?;
    db::query!("INSERT INTO ems_sales (service_type,service_detail,medic_name,medic_jabatan,medicine_usage,operasi_tingkat,unit_code,created_at) VALUES ('QA','QA','QA','trainee','P3K BANDAGE','ringan','roxwood',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')")
        .statement().await?;
    app.get("/dashboard?range=today")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("TraineeDashboard")
        .equals("metrics.0.value", 1)
        .equals("metrics.6.value", 1);
    app.get("/dashboard/dashboard_data_medis.php?range=today")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_json_fragment(json!({"weekly_winner": [], "chart_weekly": {"labels": [], "values": []}}))
        .assert_json_path_where("rekap_medis.p3k", |count: i64| count == 1);
    Ok(())
}

#[laravel::test]
async fn dashboard_excludes_private_records_and_scopes_staff_units(app: Application) -> laravel::Result<()> {
    let staff = create!(UserRh {
        full_name: "Dashboard Staff QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Dashboard Other QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "alta"
    })
    .await?;
    let other_id = other.id as i32;
    db::query!("UPDATE user_rh SET can_view_all_units=1 WHERE id={other_id}")
        .statement()
        .await?;
    db::query!(
        "INSERT INTO medical_records (patient_name,medical_result_html,visibility_scope,operasi_type,doctor_id)
         VALUES ('Standard QA','QA','standard','minor',{staff.id}),
                ('Other Unit QA','QA','standard','minor',{other.id}),
                ('Private QA','QA','forensic_private','minor',{staff.id})"
    )
    .statement()
    .await?;
    app.get("/dashboard")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .equals("dashboard.stats.medical_records", 1)
        .equals("dashboard.stats.active_staff", 1);
    app.get("/dashboard")
        .acting_as(&other)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .equals("dashboard.stats.medical_records", 2)
        .equals("dashboard.stats.active_staff", 2);
    Ok(())
}

#[laravel::test]
async fn dashboard_weekly_summary_uses_selected_unit_and_calendar_week(app: Application) -> laravel::Result<()> {
    let director = create!(UserRh {
        full_name: "Programmer Roxwood",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let director_id = director.id as i32;
    db::query!("UPDATE user_rh SET can_view_all_units=1 WHERE id={director_id}")
        .statement()
        .await?;
    let staff = create!(UserRh {
        full_name: "Weekly Staff QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let package =
        db::query!("INSERT INTO packages (name,price,unit_code) VALUES ('QA Package',2000,'roxwood') RETURNING id")
            .select_one()
            .await?
            .unwrap();
    let package_id: i32 = package.try_get("id")?;
    db::query!(
        "INSERT INTO sales (consumer_name,medic_name,medic_jabatan,unit_code,package_id,package_name,price,
           qty_bandage,qty_ifaks,qty_painkiller,tx_hash,created_at)
         VALUES ('QA Consumer','QA Medic','Staff','roxwood',{package_id},'PAKET A',2000,15,5,5,'qa-current',
                   date_trunc('week',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')),
                ('QA Other','QA Other','Staff','alta',{package_id},'PAKET B',4000,10,10,10,'qa-other',
                   date_trunc('week',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')),
                ('QA Old','QA Old','Staff','roxwood',{package_id},'PAKET A',3000,1,1,1,'qa-old',
                   date_trunc('week',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')-interval '1 day')"
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO ems_sales (service_type,service_detail,operasi_tingkat,medicine_usage,
         medic_name,medic_jabatan,unit_code,created_at)
         VALUES ('Operasi','QA','Ringan','P3K, Bandage','QA Medic','Staff','roxwood',
          date_trunc('week',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'))"
    )
    .statement()
    .await?;
    app.get("/dashboard?unit=alta")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("dashboard.weekly_unit", "roxwood")
        .equals("dashboard.weekly.pharmacy.2.value", 1)
        .equals("dashboard.weekly.pharmacy.9.value", 2000)
        .equals("dashboard.weekly.medical.0.value", 1)
        .equals("dashboard.weekly.medical.6.value", 1);
    app.get("/dashboard?unit=alta")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("dashboard.weekly_unit", "alta")
        .equals("dashboard.weekly.pharmacy.3.value", 1)
        .equals("dashboard.weekly.pharmacy.9.value", 4000);
    db::query!(
        "INSERT INTO ems_sales (service_type,service_detail,operasi_tingkat,medicine_usage,
          medic_name,medic_jabatan,unit_code,created_at)
         VALUES ('QA','QA','plastik','P3K P3K BANDAGE BANDAGE','QA Medic','Staff','roxwood',
          date_trunc('week',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')-interval '1 day')"
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO ems_sales (service_type,service_detail,operasi_tingkat,medicine_usage,
          medic_name,medic_jabatan,unit_code,created_at)
         VALUES ('QA','QA','plastik','P3K BANDAGE','QA Medic','Staff',NULL,
          date_trunc('week',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')-interval '1 day')"
    )
    .statement()
    .await?;
    app.get("/dashboard?range=week3")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("dashboard.weekly.range", "week3")
        .equals("dashboard.weekly.pharmacy.9.value", 3000)
        .equals("dashboard.weekly.medical.0.value", 1)
        .equals("dashboard.weekly.medical.1.value", 1)
        .equals("dashboard.weekly.medical.5.value", 1);
    Ok(())
}

#[laravel::test]
async fn dashboard_uses_source_sales_and_new_local_sales_without_legacy_duplicates(
    app: Application,
) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Dashboard Snapshot QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let package =
        db::query!("INSERT INTO packages (name,price,unit_code) VALUES ('Paket A',100,'roxwood') RETURNING id")
            .select_one()
            .await?
            .unwrap()
            .try_get::<i32>("id")?;
    db::query!(
        r#"INSERT INTO ems2_pharmacy_audit_sales
        (source_id,tx_hash,unit_code,source_unit_code,medic_name,consumer_name,package_name,price,
         qty_bandage,qty_ifaks,qty_painkiller,created_at)
        VALUES (1,'source-hash','roxwood','roxwood','Source medic','Source consumer','Paket A',100,2,3,4,
          date_trunc('week',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'))"#
    )
    .statement()
    .await?;
    db::query!(r#"INSERT INTO sales (consumer_name,medic_name,medic_jabatan,unit_code,package_id,package_name,
        price,qty_bandage,qty_ifaks,qty_painkiller,tx_hash,audit_origin,created_at)
        SELECT 'Local','Local medic','Staff','roxwood',{package},'Paket B',200,1,1,1,'local-hash','rust',created_at
        FROM ems2_pharmacy_audit_sales WHERE source_id=1
        UNION ALL SELECT 'Duplicate','Source medic','Staff','roxwood',{package},'Paket A',100,2,3,4,'source-hash','rust',created_at
        FROM ems2_pharmacy_audit_sales WHERE source_id=1
        UNION ALL SELECT 'Legacy','Legacy medic','Staff','roxwood',{package},'Paket A',500,5,5,5,'legacy-hash','legacy',created_at
        FROM ems2_pharmacy_audit_sales WHERE source_id=1"#).statement().await?;
    app.get("/dashboard")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("dashboard.weekly.pharmacy.7.value", 2)
        .equals("dashboard.weekly.pharmacy.8.value", 12)
        .equals("dashboard.weekly.pharmacy.9.value", 300);
    Ok(())
}

#[laravel::test]
async fn dashboard_rankings_use_source_bonus_and_selected_unit_without_legacy_duplicates(
    app: Application,
) -> laravel::Result<()> {
    let director = create!(UserRh {
        full_name: "Programmer Roxwood",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let id = director.id as i32;
    db::query!("UPDATE user_rh SET can_view_all_units=1 WHERE id={id}")
        .statement()
        .await?;
    db::query!(
        r#"INSERT INTO ems2_work_session_snapshots
        (source_id,source_user_id,local_user_id,unit_code,medic_name,session_start,session_end,duration_seconds)
        VALUES (900001,900001,{id},'roxwood','Source QA',
          date_trunc('month',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'),
          date_trunc('month',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') + interval '2 hours',7200),
          (900002,900002,NULL,'alta','Other QA',
          date_trunc('month',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'),
          date_trunc('month',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') + interval '5 hours',18000)"#
    )
    .statement()
    .await?;
    db::query!(
        r#"INSERT INTO user_farmasi_sessions
        (user_id,medic_name,session_start,session_end,duration_seconds,audit_origin)
        VALUES ({id},'Duplicate QA',date_trunc('month',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'),
        date_trunc('month',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') + interval '2 hours',7200,'rust')"#
    )
    .statement()
    .await?;
    db::query!(
        r#"INSERT INTO ems2_salary_snapshots
        (source_id,medic_name,period_start,period_end,total_transaksi,total_item,total_rupiah,bonus_40,status,unit_code)
        SELECT id,name,monday,monday+6,1,1,total,bonus,'pending',unit
        FROM (VALUES (900001,'Source QA',1000,400,'roxwood'),
                     (900002,'Other QA',9000,3600,'alta')) v(id,name,total,bonus,unit)
        CROSS JOIN (SELECT date_trunc('week',now() AT TIME ZONE 'Asia/Jakarta')::date AS monday) w"#
    )
    .statement()
    .await?;
    app.get("/dashboard?unit=roxwood")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("dashboard.duty_ranking.0.full_name", "Source QA")
        .equals("dashboard.duty_ranking.0.hours", 2.0)
        .equals("dashboard.salary_ranking.estimated", false)
        .equals("dashboard.salary_ranking.ranking.0.amount", 400);
    app.get("/dashboard?unit=alta")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("dashboard.duty_ranking.0.full_name", "Other QA")
        .equals("dashboard.salary_ranking.ranking.0.amount", 3600);
    Ok(())
}

#[laravel::test]
async fn dashboard_salary_estimate_uses_only_current_jakarta_week(app: Application) -> laravel::Result<()> {
    let director = create!(UserRh {
        full_name: "QA Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let medic_id = director.id as i32;
    let photo = format!("/dashboard/medical-directory/{medic_id}/photo?unit=roxwood");
    db::query!("UPDATE user_rh SET position='paramedic', profile_photo='profile-photos/'||id||'/qa.jpg' WHERE id={medic_id}")
        .statement().await?;
    db::query!(r#"WITH w AS (SELECT date_trunc('week',now() AT TIME ZONE 'Asia/Jakarta')::date AS monday)
        INSERT INTO ems2_salary_snapshots
        (source_id,medic_name,period_start,period_end,total_transaksi,total_item,total_rupiah,bonus_40,status,unit_code)
        SELECT 900001,'Old',monday-7,monday-1,1,1,9000,3600,'pending','roxwood' FROM w"#)
        .statement().await?;
    db::query!(r#"WITH p AS (INSERT INTO packages (name,price,unit_code) VALUES ('QA salary',1000,'roxwood') RETURNING id)
        INSERT INTO sales (consumer_name,medic_name,medic_user_id,medic_jabatan,unit_code,package_id,package_name,price,
            qty_bandage,qty_ifaks,qty_painkiller,tx_hash,audit_origin,created_at)
        SELECT 'QA','Test Medic',{medic_id},'Staff',unit,p.id,'Paket A',price,1,1,1,hash,'rust',
            date_trunc('week',now() AT TIME ZONE 'Asia/Jakarta')+delta
        FROM p CROSS JOIN (VALUES ('before','roxwood',9000,interval '-1 second'),
            ('start','roxwood',1001,interval '0'),('end','roxwood',2001,interval '7 days -1 second'),
            ('next','roxwood',9000,interval '7 days'),('other','alta',9000,interval '1 day')
        ) v(hash,unit,price,delta)"#).statement().await?;
    app.get("/dashboard?range=week3").acting_as(&director).await.assert_ok().assert_inertia()
        .equals("dashboard.salary_ranking.estimated", true)
        .equals("dashboard.salary_ranking.ranking.0.photo_url", photo.clone())
        .equals("dashboard.weekly.weeks.3.photo_url", photo.clone())
        .equals("dashboard.pharmacy_winners.2.photo_url", photo)
        .equals("dashboard.salary_ranking.ranking.0.amount", 1200);
    Ok(())
}

#[laravel::test]
async fn dashboard_pharmacy_winners_follow_calendar_period_and_unit(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Dashboard Winner QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let package =
        db::query!("INSERT INTO packages (name,price,unit_code) VALUES ('QA winners',2000,'roxwood') RETURNING id")
            .select_one()
            .await?
            .unwrap();
    let package_id: i32 = package.try_get("id")?;
    db::query!(
        r#"INSERT INTO sales
      (consumer_name,medic_name,medic_jabatan,unit_code,package_id,package_name,price,
       qty_bandage,qty_ifaks,qty_painkiller,tx_hash,audit_origin,created_at)
      VALUES ('QA','Current Medic','Staff','roxwood',{package_id},'Paket A',2000,1,1,1,'qa-current','rust',
        CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'),
      ('QA','Previous Medic','Staff','roxwood',{package_id},'Paket A',5000,1,1,1,'qa-previous','rust',
        date_trunc('month',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')-interval '1 day'),
      ('QA','Other Unit Medic','Staff','alta',{package_id},'Paket A',9000,1,1,1,'qa-other','rust',
        CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')"#
    )
    .statement()
    .await?;
    app.get("/dashboard?range=today&unit=alta")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("dashboard.pharmacy_winners.0.medic", "Current Medic")
        .equals("dashboard.pharmacy_winners.0.bonus", 800.0)
        .equals("dashboard.pharmacy_winners.1.medic", "Previous Medic")
        .equals("dashboard.pharmacy_winners.1.bonus", 2000.0)
        .equals("dashboard.pharmacy_winners.2.medic", "Current Medic")
        .equals("dashboard.pharmacy_winners.2.bonus", 800.0);
    Ok(())
}

#[laravel::test]
async fn dashboard_counts_medic_names_without_case_duplicates(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Dashboard Case QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let package_id: i32 =
        db::query!("INSERT INTO packages (name,price,unit_code) VALUES ('QA Case',2000,'roxwood') RETURNING id")
            .select_one()
            .await?
            .unwrap()
            .try_get("id")?;
    db::query!(r#"INSERT INTO sales (consumer_name,medic_name,medic_jabatan,unit_code,package_id,package_name,
        price,qty_bandage,qty_ifaks,qty_painkiller,tx_hash,audit_origin,created_at)
        VALUES ('QA 1','QA Médic','Staff','roxwood',{package_id},'Paket A',2000,15,5,5,'qa-case-1','rust','2026-03-04'),
               ('QA 2','qa medic','Staff','roxwood',{package_id},'Paket A',2000,15,5,5,'qa-case-2','rust','2026-03-04'),
               ('QA 3','Other Medic','Staff','roxwood',{package_id},'Paket A',2000,15,5,5,'qa-case-3','rust','2026-03-04')"#)
        .statement().await?;
    app.get("/dashboard?range=custom&from=2026-03-04&to=2026-03-04")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("dashboard.weekly.pharmacy.0.value", 2)
        .equals("dashboard.weekly.pharmacy.7.value", 3);
    app.get("/dashboard/dashboard_data.php?range=custom&from=2026-03-04&to=2026-03-04")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_json_fragment(json!({"total_medic": 2, "total_transaksi": 3}));
    Ok(())
}

#[laravel::test]
async fn dashboard_winner_uses_source_name_order_for_spelling_variants(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Dashboard Winner QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let user_id = user.id as i64;
    let package_id: i32 =
        db::query!("INSERT INTO packages (name,price,unit_code) VALUES ('QA Winner',2000,'roxwood') RETURNING id")
            .select_one()
            .await?
            .unwrap()
            .try_get("id")?;
    db::query!(r#"INSERT INTO sales (consumer_name,medic_name,medic_user_id,medic_jabatan,unit_code,package_id,
        package_name,price,qty_bandage,qty_ifaks,qty_painkiller,tx_hash,audit_origin,created_at)
        VALUES ('QA 1','apple',{user_id},'Staff','roxwood',{package_id},'Paket A',2000,1,1,1,'qa-winner-1','rust','2026-03-04'),
               ('QA 2','Zebra',{user_id},'Staff','roxwood',{package_id},'Paket A',2000,1,1,1,'qa-winner-2','rust','2026-03-04')"#)
        .statement().await?;
    app.get("/dashboard?range=custom&from=2026-03-04&to=2026-03-04")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("dashboard.pharmacy_winners.2.medic", "Zebra")
        .equals("dashboard.pharmacy_winners.2.bonus", 1600.0);
    app.get("/dashboard/dashboard_data.php?range=custom&from=2026-03-04&to=2026-03-04")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_json_path_where("top_earning.medic", |name: String| name == "Zebra");
    Ok(())
}

#[laravel::test]
async fn dashboard_salary_excludes_archived_source_and_its_local_mirror(app: Application) -> laravel::Result<()> {
    db::query!(r#"INSERT INTO ems2_salary_snapshots
      (source_id,medic_name,period_start,period_end,total_transaksi,total_item,total_rupiah,bonus_40,status,unit_code,source_present)
      VALUES (999981,'Archived Ranking QA','2026-01-05','2026-01-11',1,1,1000,400,'paid','roxwood',false)"#)
      .statement().await?;
    db::query!(r#"INSERT INTO salary
      (medic_name,period_start,period_end,total_transaksi,total_item,total_rupiah,bonus_40,status,unit_code,audit_origin)
      VALUES ('Archived Ranking QA','2026-01-05','2026-01-11',1,1,1000,400,'paid','roxwood','rust'),
             ('Local Ranking QA','2026-01-05','2026-01-11',1,1,500,200,'pending','roxwood','rust')"#)
      .statement().await?;
    let rows = db::query!("SELECT medic_name FROM dashboard_salary WHERE period_start='2026-01-05'")
        .select()
        .await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].try_get::<String>("medic_name")?, "Local Ranking QA");
    Ok(())
}

#[laravel::test]
async fn legacy_flag_alone_cannot_switch_a_director_to_alta(app: Application) -> laravel::Result<()> {
    let director = create!(UserRh {
        full_name: "Dashboard Director QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET can_view_all_units=1 WHERE id={director.id}")
        .statement()
        .await?;
    app.get("/dashboard?unit=alta")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("dashboard.weekly_unit", "roxwood");
    Ok(())
}

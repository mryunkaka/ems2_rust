use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn source_review_snapshot_is_visible_until_a_local_review_overrides_it(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Snapshot Review QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!(
        r#"INSERT INTO ems2_pharmacy_audit_sales
        (source_id,tx_hash,unit_code,source_medic_id,medic_name,consumer_name,package_name,price,created_at)
        VALUES (990001,'snapshot-a','roxwood',999901,'QA','A','P',100,'2026-02-07 10:00:00'),
               (990002,'snapshot-b','roxwood',999901,'QA','B','P',100,'2026-02-07 10:00:01')"#
    )
    .statement()
    .await?;
    db::query!(
        r#"INSERT INTO ems2_pharmacy_review_snapshots
        (source_id,unit_code,review_date,source_medic_id,anomaly_score_snapshot,suspicious_tx_count,
         same_second_batch_count,estimated_loss_amount,status,reviewer_notes,created_at,updated_at)
        VALUES (990001,'roxwood','2026-02-07',999901,12,1,0,0,'clarified','Source review',
                '2026-02-07 11:00:00','2026-02-07 11:00:00')"#
    )
    .statement()
    .await?;
    let url = "/dashboard/pharmacy-billing-audit?range=custom&from=2026-02-07&to=2026-02-07";
    app.get(url)
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("rankings.0.status", "clarified")
        .equals("rankings.0.reviewer_notes", "Source review");
    app.post("/dashboard/pharmacy-billing-audit")
        .acting_as(&manager)
        .json(json!({"unit":"roxwood","from":"2026-02-07","to":"2026-02-07",
            "view":"source","day":"2026-02-07","medic":-999901,"status":"cleared",
            "reviewer_notes":"Local review"}))
        .await
        .assert_redirect();
    app.get(url)
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("rankings.0.status", "cleared")
        .equals("rankings.0.reviewer_notes", "Local review");
    Ok(())
}

#[laravel::test]
async fn pharmacy_audit_uses_selected_unit_for_reviews_and_details(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Programmer Roxwood",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let medic = create!(UserRh {
        full_name: "Audit Alta Medic QA",
        password: "1234",
        unit_code: "alta"
    })
    .await?;
    let local = medic.id as i32;
    db::query!("UPDATE user_rh SET can_view_all_units=1 WHERE id={manager.id}")
        .statement()
        .await?;
    db::query!(r#"INSERT INTO ems2_pharmacy_audit_sales
        (source_id,tx_hash,unit_code,source_medic_id,local_medic_id,medic_name,consumer_name,package_name,price,created_at)
        VALUES (940001,'qa-unit-a','alta',999981,{local},'QA Medic','A','P',100,'2026-02-06 10:00:00'),
               (940002,'qa-unit-b','alta',999981,{local},'QA Medic','B','P',100,'2026-02-06 10:00:01')"#)
        .statement().await?;
    let login = app
        .post("/login")
        .json(json!({"full_name":"Programmer Roxwood","pin":"1234"}))
        .await;
    let selected = app
        .get("/dashboard/pharmacy-billing-audit?unit=alta&range=custom&from=2026-02-06&to=2026-02-06")
        .with_cookies_from(&login)
        .await;
    selected.assert_ok();
    app.post("/dashboard/pharmacy-billing-audit")
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .json(json!({"day":"2026-02-06","medic":local,"view":"source","status":"clarified"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "farmasi_audit_reviews",
        json!({"unit_code":"alta","medic_user_id":local,"status":"clarified"}),
    )
    .await;
    laravel::db::query!("UPDATE user_rh SET can_view_all_units=0 WHERE id={manager.id}")
        .statement()
        .await?;
    app.get("/dashboard/pharmacy-billing-audit?unit=alta")
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    for path in [
        format!(
            "/dashboard/pharmacy-billing-audit/transactions?unit=alta&medic={local}&day=2026-02-06&from=2026-02-06&to=2026-02-06"
        ),
        "/dashboard/pharmacy-billing-audit/review-detail?unit=alta&focus_date=2026-02-06&focus_medic=999981"
            .to_string(),
        format!("/dashboard/pharmacy-billing-audit/duty?unit=alta&medic_ids={local}&from=2026-02-06&to=2026-02-06"),
        format!("/ajax/farmasi_audit_duty_hours.php?unit=alta&medic_ids={local}&from=2026-02-06&to=2026-02-06"),
    ] {
        app.get(&path)
            .with_cookies_from(&login)
            .with_cookies_from(&selected)
            .header("Accept", "application/json")
            .await
            .assert_forbidden();
    }
    app.post("/dashboard/pharmacy-billing-audit")
        .with_cookies_from(&login)
        .with_cookies_from(&selected)
        .json(json!({"day":"2026-02-06","unit":"alta","medic":local,"view":"source","status":"cleared"}))
        .await
        .assert_forbidden();
    app.assert_database_has(
        "farmasi_audit_reviews",
        json!({"unit_code":"alta","medic_user_id":local,"status":"clarified"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn pharmacy_audit_calendar_ranges_follow_jakarta_dates(app: Application) -> laravel::Result<()> {
    use chrono::{Datelike, Duration, NaiveDate};
    let manager = create!(UserRh {
        full_name: "Audit Calendar QA",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let clock = db::query!("SELECT (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date::text AS today")
        .select_one()
        .await?
        .unwrap();
    let today: String = clock.try_get("today")?;
    let today = NaiveDate::parse_from_str(&today, "%Y-%m-%d").unwrap();
    let monday = today - Duration::days(today.weekday().num_days_from_monday() as i64);
    let first = today.with_day(1).unwrap();
    let last = first.checked_add_months(chrono::Months::new(1)).unwrap() - Duration::days(1);
    for (range, start, end) in [
        ("today", today, today),
        ("yesterday", today - Duration::days(1), today - Duration::days(1)),
        ("last7", today - Duration::days(6), today),
        ("month1", first, last),
        ("week3", monday - Duration::days(7), monday - Duration::days(1)),
        ("week4", monday, monday + Duration::days(6)),
    ] {
        app.get(&format!("/dashboard/pharmacy-billing-audit?range={range}"))
            .acting_as(&manager)
            .await
            .assert_ok()
            .assert_inertia()
            .equals("from", start.to_string())
            .equals("to", end.to_string());
    }
    app.get("/dashboard/pharmacy-billing-audit?range=custom")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("from", monday.to_string())
        .equals("to", (monday + Duration::days(6)).to_string());
    Ok(())
}

#[laravel::test]
async fn duty_requests_are_limited_to_requested_medics_in_the_unit_and_date_range(
    app: Application,
) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "QA Duty Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "QA Duty Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!(
        r#"INSERT INTO ems2_pharmacy_audit_sales
        (source_id,tx_hash,unit_code,source_medic_id,medic_name,consumer_name,package_name,price,created_at)
        VALUES (900031,'qa-duty-other','alta',999991,'QA Other','A','P',100,'2026-01-05 10:00:00'),
               (900032,'qa-duty-old','roxwood',999992,'QA Old','B','P',100,'2026-01-04 10:00:00')"#
    )
    .statement()
    .await?;
    let query = "/dashboard/pharmacy-billing-audit/duty?from=2026-01-05&to=2026-01-05&medic_ids=999991,999992";
    app.get(query).await.assert_redirect_to("/login");
    app.get(query)
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get(&format!("{query}&unit=alta"))
        .acting_as(&manager)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get(query)
        .acting_as(&manager)
        .await
        .assert_json(json!({"success":true,"seconds":{},"duty_hours":{}}));
    app.get("/ajax/farmasi_audit_duty_hours.php?from=2026-01-05&to=2026-01-05")
        .acting_as(&manager)
        .await
        .assert_header("cache-control", "no-store, private")
        .assert_json(json!({"success":true,"duty_hours":[]}));
    app.get("/ajax/farmasi_audit_duty_hours.php")
        .acting_as(&manager)
        .await
        .assert_json(json!({"success":true,"duty_hours":[]}));
    app.get("/dashboard/pharmacy-billing-audit/duty?from=2026-01-06&to=2026-01-05")
        .acting_as(&manager)
        .await
        .assert_status(422);
    let staff_id = staff.id as i32;
    db::query!(r#"INSERT INTO ems2_pharmacy_audit_sales
        (source_id,tx_hash,unit_code,source_medic_id,local_medic_id,medic_name,consumer_name,package_name,price,created_at)
        VALUES (900033,'qa-duty-allowed','roxwood',999993,{staff_id},'QA Duty Staff','C','P',100,'2026-01-05 10:00:00')"#)
        .statement().await?;
    db::query!("INSERT INTO system_api_controls (control_key,is_enabled) VALUES ('medical_center',0) ON CONFLICT (control_key) DO UPDATE SET is_enabled=0")
        .statement().await?;
    app.get(&format!(
        "/dashboard/pharmacy-billing-audit/duty?from=2026-01-05&to=2026-01-05&medic_ids={staff_id}"
    ))
    .acting_as(&manager)
    .await
    .assert_json(json!({"success":false}));
    Ok(())
}

#[laravel::test]
async fn source_audit_orders_medic_names_without_case_priority(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "QA Name Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!(r#"INSERT INTO ems2_pharmacy_audit_sales
        (source_id,tx_hash,unit_code,source_medic_id,local_medic_id,medic_name,consumer_name,package_name,price,created_at)
        VALUES (900011,'qa-name-1','roxwood',999991,NULL,'rafaelvirgiawan','A','P',100,'2026-01-05 10:00:00'),
               (900012,'qa-name-2','roxwood',999991,NULL,'RH - RAFAEL VIRGIAWAN','B','P',100,'2026-01-05 10:00:01')"#)
        .statement().await?;
    app.get("/dashboard/pharmacy-billing-audit?range=custom&from=2026-01-05&to=2026-01-05")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("rankings.0.name", "RH - RAFAEL VIRGIAWAN");
    Ok(())
}

#[laravel::test]
async fn source_audit_compares_consumer_and_package_without_case_or_accent(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "QA Collation Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!(
        r#"INSERT INTO ems2_pharmacy_audit_sales
        (source_id,tx_hash,unit_code,source_medic_id,medic_name,consumer_name,package_name,price,created_at)
        VALUES (900021,'qa-ci-1','roxwood',999992,'QA Medic','ÉVA','PÁKET',100,'2026-01-06 10:00:00'),
               (900022,'qa-ci-2','roxwood',999992,'QA Medic','eva','paket',100,'2026-01-06 10:00:01'),
               (900023,'qa-ci-3','roxwood',999992,'QA Medic','Other','paket',100,'2026-01-06 10:01:01')"#
    )
    .statement()
    .await?;
    app.get(
        "/dashboard/pharmacy-billing-audit?range=custom&from=2026-01-06&to=2026-01-06&medic=-999992&day=2026-01-06",
    )
    .acting_as(&manager)
    .await
    .assert_ok()
    .assert_inertia()
    .equals("rankings.0.under_ten", 0)
    .equals("rankings.0.same_package", 1);
    Ok(())
}

#[laravel::test]
async fn source_audit_keeps_native_sales_and_excludes_legacy_duplicates(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "QA Source Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let medic = create!(UserRh {
        full_name: "QA Source Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id = medic.id as i32;
    db::query!(r#"INSERT INTO ems2_pharmacy_audit_sales
        (source_id,tx_hash,unit_code,source_medic_id,local_medic_id,medic_name,consumer_name,package_name,price,created_at)
        VALUES (900001,'qa-source-1','roxwood',{id},{id},'QA Source Medic','A','P',100,'2026-12-01 10:00:00'),
               (900002,'qa-source-2','roxwood',{id},{id},'QA Source Medic','B','P',100,'2026-12-01 10:00:01'),
               (900003,'qa-source-3','alta',999999,NULL,'Other','C','P',100,'2026-12-01 10:00:01')"#)
        .statement().await?;
    let package = db::query!("INSERT INTO packages (name,bandage_qty,ifaks_qty,painkiller_qty,price,unit_code) VALUES ('QA Source',1,1,1,100,'roxwood') RETURNING id")
        .select_one().await?.unwrap();
    let package_id: i32 = package.try_get("id")?;
    db::query!(r#"INSERT INTO sales (consumer_name,medic_name,medic_user_id,medic_jabatan,unit_code,
        package_id,package_name,price,tx_hash,created_at,audit_origin)
        VALUES ('A','QA Source Medic',{id},'Staff','roxwood',{package_id},'P',100,'qa-source-1','2026-12-01 10:00:00','rust'),
        ('C','QA Source Medic',{id},'Staff','roxwood',{package_id},'P',100,'qa-native','2026-12-01 10:00:02','rust'),
        ('D','QA Source Medic',{id},'Staff','roxwood',{package_id},'P',100,'qa-legacy','2026-12-01 09:59:59','legacy')"#)
        .statement().await?;
    app.get("/dashboard/pharmacy-billing-audit?range=custom&from=2026-12-01&to=2026-12-01")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("source", true)
        .equals("daily.0.transactions", 3)
        .equals("rankings.0.score", 24);
    app.get(&format!("/dashboard/pharmacy-billing-audit?range=custom&from=2026-12-01&to=2026-12-01&focus_date=2026-12-01&focus_medic={id}"))
        .acting_as(&manager).await.assert_ok().assert_inertia()
        .equals("focus_day", "2026-12-01").equals("focus_medic", id);
    app.get(&format!(
        "/dashboard/pharmacy-billing-audit/transactions?from=2026-12-01&to=2026-12-01&day=2026-12-01&medic={id}"
    ))
    .acting_as(&manager)
    .await
    .assert_ok();
    Ok(())
}

#[laravel::test]
async fn pharmacy_audit_calculates_and_scopes_reviews(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Audit Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let medic = create!(UserRh {
        full_name: "Audit Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let medic_id = medic.id as i32;
    let package = db::query!(
        r#"INSERT INTO packages (name,bandage_qty,ifaks_qty,painkiller_qty,price,unit_code)
        VALUES ('QA Audit',1,1,1,100,'roxwood') RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap();
    let package_id: i32 = package.try_get("id")?;
    db::query!(
        r#"INSERT INTO sales (consumer_name,medic_name,medic_user_id,medic_jabatan,unit_code,
        package_id,package_name,price,tx_hash,created_at)
        SELECT 'QA ' || n::text, 'Audit Medic', {medic_id}, 'Staff', 'roxwood', {package_id}, 'QA Audit', 100,
          md5(random()::text) || md5(random()::text),
          (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date::timestamp + INTERVAL '10 hours'
        FROM generate_series(1,3) AS n"#
    )
    .statement()
    .await?;
    let day = db::query!(r#"SELECT (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date::text AS day"#)
        .select_one()
        .await?
        .unwrap();
    let day: String = day.try_get("day")?;
    let url = format!("/dashboard/pharmacy-billing-audit?view=local&range=custom&from={day}&to={day}");
    app.get("/dashboard/pharmacy-billing-audit")
        .await
        .assert_redirect_to("/login");
    app.get("/dashboard/pharmacy-billing-audit")
        .acting_as(&medic)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get(&url)
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("PharmacyAudits");
    let detail = format!("{url}&medic={medic_id}&day={day}");
    app.get(&detail)
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("PharmacyAudits");
    app.get(&format!("{url}&unit=alta"))
        .acting_as(&manager)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    let transactions = format!(
        "/dashboard/pharmacy-billing-audit/transactions?view=local&from={day}&to={day}&day={day}&medic={medic_id}"
    );
    app.get(&transactions)
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_json_fragment(json!({"reason":"Beda konsumen di detik yang sama"}));
    app.get(&transactions)
        .acting_as(&medic)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get(&format!("{transactions}&unit=alta"))
        .acting_as(&manager)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.post("/dashboard/pharmacy-billing-audit")
        .acting_as(&manager)
        .json(json!({ "view": "local", "day": day, "medic": medic_id, "status": "clarified", "reviewer_notes": "QA", "from": day, "to": day }))
        .await
        .assert_redirect();
    app.assert_database_has(
        "farmasi_audit_reviews",
        json!({ "medic_user_id": medic_id,
        "status": "clarified", "anomaly_score_snapshot": 48, "same_second_batch_count": 1 }),
    )
    .await;
    app.post("/dashboard/pharmacy-billing-audit")
        .acting_as(&medic)
        .json(json!({ "day": day, "medic": medic_id, "status": "cleared" }))
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn legacy_review_requires_a_unique_local_medic_and_scopes_access(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "QA Legacy Audit Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let medic = create!(UserRh {
        full_name: "QA Legacy Audit Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let local_id = medic.id as i32;
    db::query!(r#"INSERT INTO ems2_pharmacy_audit_sales
        (source_id,tx_hash,unit_code,source_medic_id,local_medic_id,medic_name,consumer_name,package_name,price,created_at)
        VALUES (910001,'qa-legacy-a','roxwood',999991,{local_id},'QA Medic','A','P',100,'2026-02-05 10:00:00'),
               (910002,'qa-legacy-b','roxwood',999991,{local_id},'QA Medic','B','P',100,'2026-02-05 10:00:01'),
               (910003,'qa-legacy-c','roxwood',999991,{local_id},'QA Medic','C','P',100,'2026-02-05 10:00:02')"#)
        .statement().await?;
    let url = "/dashboard/farmasi_billing_audit.php";
    let form = json!({"save_farmasi_audit_review":"1","review_date":"2026-02-05",
        "medic_user_id":999991,"status":"clarified","reviewer_notes":"QA",
        "anomaly_score_snapshot":999999});
    app.post(url).json(form.clone()).await.assert_status(401);
    app.post(url)
        .acting_as(&medic)
        .json(form.clone())
        .await
        .assert_forbidden();
    app.post(url).acting_as(&manager).json(form).await.assert_redirect();
    app.assert_database_has(
        "farmasi_audit_reviews",
        json!({
            "unit_code":"roxwood","medic_user_id":local_id,"status":"clarified","reviewer_notes":"QA"
        }),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn historical_review_without_local_account_is_scoped_and_readable(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "QA Historical Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "QA Historical Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!(
        r#"INSERT INTO ems2_pharmacy_audit_sales
      (source_id,tx_hash,unit_code,source_medic_id,medic_name,consumer_name,package_name,price,created_at)
      VALUES (920001,'qa-unlinked-a','roxwood',999990,'QA Historical','A','P',100,'2026-02-06 10:00:00'),
             (920002,'qa-unlinked-b','roxwood',999990,'QA Historical','B','P',100,'2026-02-06 10:00:01')"#
    )
    .statement()
    .await?;
    let url = "/dashboard/pharmacy-billing-audit";
    let form = json!({"day":"2026-02-06","medic":-999990,"view":"source","unit":"roxwood",
        "status":"clarified","reviewer_notes":"Historical QA"});
    app.post(url)
        .acting_as(&staff)
        .json(form.clone())
        .await
        .assert_forbidden();
    app.post(url)
        .acting_as(&manager)
        .json(form.clone())
        .await
        .assert_redirect();
    app.assert_database_has(
        "ems2_pharmacy_source_reviews",
        json!({
            "unit_code":"roxwood","source_medic_id":999990,"status":"clarified","reviewer_notes":"Historical QA"
        }),
    )
    .await;
    app.get("/dashboard/pharmacy-billing-audit?range=custom&from=2026-02-06&to=2026-02-06")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("rankings.0.status", "clarified");
    app.get("/dashboard/pharmacy-billing-audit/transactions?view=source&unit=roxwood&from=2026-02-06&to=2026-02-06&day=2026-02-06&medic=-999990")
        .acting_as(&manager).await.assert_ok();
    app.get("/dashboard/pharmacy-billing-audit/transactions?view=local&unit=roxwood&from=2026-02-06&to=2026-02-06&day=2026-02-06&medic=-999990")
        .acting_as(&manager).await.assert_status(422);
    app.post(url)
        .acting_as(&manager)
        .json(json!({"day":"2026-02-06","medic":-999989,
        "view":"source","unit":"roxwood","status":"cleared"}))
        .await
        .assert_status(422);
    app.post("/dashboard/farmasi_billing_audit.php")
        .acting_as(&manager)
        .json(json!({
            "save_farmasi_audit_review":"1","review_date":"2026-02-06","medic_user_id":999990,
            "status":"cleared","reviewer_notes":"Legacy QA"
        }))
        .await
        .assert_redirect();
    app.assert_database_has(
        "ems2_pharmacy_source_reviews",
        json!({
            "unit_code":"roxwood","source_medic_id":999990,"status":"cleared","reviewer_notes":"Legacy QA"
        }),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn legacy_pharmacy_review_detail_returns_json_with_unit_access(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "QA Review Detail Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "QA Review Detail Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!(
        r#"INSERT INTO ems2_pharmacy_audit_sales
        (source_id,tx_hash,unit_code,source_medic_id,medic_name,consumer_name,package_name,price,created_at)
        VALUES (930001,'qa-review-a','roxwood',999980,'QA Medic','A','P',100,'2026-02-06 10:00:00'),
               (930002,'qa-review-b','roxwood',999980,'QA Medic','B','P',100,'2026-02-06 10:00:01')"#
    )
    .statement()
    .await?;
    let legacy = "/dashboard/farmasi_billing_audit.php?ajax=review_detail&from=2026-02-06&to=2026-02-06&focus_date=2026-02-06&focus_medic=999980";
    let detail = "/dashboard/pharmacy-billing-audit/review-detail?from=2026-02-06&to=2026-02-06&focus_date=2026-02-06&focus_medic=999980";
    app.get(legacy).await.assert_redirect_to("/login");
    app.get(legacy).acting_as(&manager).await.assert_redirect_to(
        "/dashboard/pharmacy-billing-audit/review-detail?from=2026-02-06&to=2026-02-06&focus_date=2026-02-06&focus_medic=999980"
    );
    app.get(detail)
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get(&format!("{detail}&unit=alta"))
        .acting_as(&manager)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get(detail)
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_json_path("ok", true)
        .assert_json_path("focus.medic_user_id", 999980)
        .assert_json_path("focus.level_label", "Perlu Verifikasi")
        .assert_json_path("details.0.consumer_name", "B")
        .assert_json_path("details.0.diff_sec", 1)
        .assert_json_path("review.status", "pending");
    app.get(&detail.replace("999980", "999981"))
        .acting_as(&manager)
        .await
        .assert_json_path("ok", false);
    Ok(())
}

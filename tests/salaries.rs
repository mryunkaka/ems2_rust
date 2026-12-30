use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;

#[laravel::test]
async fn roxwood_manager_can_view_only_own_pharmacy_salary(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh { full_name: "Own Pharmacy Salary Manager", password: "qa-pin", is_active: 1, is_verified: 1, role: "Manager", unit_code: None }).await?;
    let other = create!(UserRh { full_name: "Other Pharmacy Salary Medic", password: "qa-pin", is_active: 1, is_verified: 1, role: "Staff", unit_code: "roxwood" }).await?;
    db::query!("INSERT INTO salary (medic_user_id,medic_name,unit_code,period_start,period_end,total_transaksi,total_item,total_rupiah,bonus_40,status) VALUES ({manager.id},{manager.full_name},'roxwood','2026-06-01','2026-06-07',2,3,400,160,'pending'),(NULL,{manager.full_name},'roxwood','2025-01-06','2025-01-12',1,2,500,200,'paid'),({other.id},{other.full_name},'roxwood','2026-06-01','2026-06-07',9,8,900,360,'pending'),(NULL,{other.full_name},'roxwood','2025-01-06','2025-01-12',1,2,300,120,'pending')").statement().await?;
    app.get("/dashboard/salaries?range=custom&from=2026-06-01&to=2026-06-07&own_pharmacy=true").acting_as(&manager).await.assert_ok().assert_inertia().equals("can_view_own_pharmacy_salary", true).has("salaries").equals("salaries.0.name", "Own Pharmacy Salary Manager").equals("salaries.1.name", "Own Pharmacy Salary Manager").equals("salaries.1.status", "paid");
    let staff = UserRh::find_or_fail(other.id).await?;
    app.get("/dashboard/salaries?range=custom&from=2026-06-01&to=2026-06-07").acting_as(&staff).await.assert_ok().assert_inertia().equals("salaries.0.name", "Other Pharmacy Salary Medic").equals("salaries.1.name", "Other Pharmacy Salary Medic");
    app.get("/dashboard/salaries?own_pharmacy=true").acting_as(&staff).await.assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn archive_payment_evidence_is_displayed_without_authorizing_payment(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Archive Salary Manager QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let id: i32 = db::query!(r#"INSERT INTO salary
      (medic_name,unit_code,period_start,period_end,total_transaksi,total_item,total_rupiah,bonus_40,status,paid_by,paid_at)
      VALUES ('Archive Medic QA','roxwood','2026-03-01','2026-03-07',1,25,2000,800,'paid','Historical Manager','2026-03-08 12:00:00')
      RETURNING id"#).select_one().await?.unwrap().try_get("id")?;
    db::query!(
        r#"INSERT INTO ems2_salary_snapshots
      (source_id,medic_name,unit_code,period_start,period_end,total_transaksi,total_item,total_rupiah,bonus_40,status)
      VALUES ({id},'Archive Medic QA','roxwood','2026-03-01','2026-03-07',1,25,2000,800,'pending')"#
    )
    .statement()
    .await?;
    db::query!(r#"INSERT INTO salary_archive_evidence
      (salary_id,source_id,dump_sha256,medic_name,unit_code,period_start,period_end,amount,paid_by,paid_at)
      VALUES ({id},{id},repeat('a',64),'Archive Medic QA','roxwood','2026-03-01','2026-03-07',800,'Historical Manager','2026-03-08 12:00:00')"#)
        .statement().await?;
    app.get("/dashboard/salaries?range=custom&from=2026-03-01&to=2026-03-07")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("salaries.0.status", "review")
        .equals("salaries.0.archive_paid_recorded", true);
    app.post(&format!("/dashboard/salaries/{id}/pay"))
        .acting_as(&manager)
        .json(json!({"method":"direct","source":true}))
        .await
        .assert_status(404);
    Ok(())
}

#[laravel::test]
async fn name_only_salary_with_different_amounts_requires_review(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Salary Amount Review QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!(
        r#"INSERT INTO ems2_salary_snapshots
        (source_id,medic_name,period_start,period_end,total_transaksi,total_item,total_rupiah,bonus_40,status,unit_code)
        VALUES (999993,'Amount Review QA','2026-01-05','2026-01-11',2,50,4000,1600,'pending','roxwood')"#
    )
    .statement()
    .await?;
    let local: i32 = db::query!(
        r#"INSERT INTO salary
        (medic_name,period_start,period_end,total_transaksi,total_item,total_rupiah,bonus_40,status,unit_code)
        VALUES ('Amount Review QA','2026-01-05','2026-01-11',1,25,2000,800,'pending','roxwood') RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap()
    .try_get("id")?;
    app.get("/dashboard/salaries?range=custom&from=2026-01-05&to=2026-01-11&view=local")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("salaries.0.status", "review");
    app.post(&format!("/dashboard/salaries/{local}/pay"))
        .acting_as(&manager)
        .json(json!({"method":"direct"}))
        .await
        .assert_status(422);
    app.post("/dashboard/salaries/999993/pay")
        .acting_as(&manager)
        .json(json!({"method":"direct","source":true}))
        .await
        .assert_status(422);
    Ok(())
}
use support::create;

#[laravel::test]
async fn corroborated_salary_duplicates_use_one_payment_without_deleting_history(
    app: Application,
) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Duplicate Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let medic = create!(UserRh {
        full_name: "Duplicate Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        unit_code: "roxwood"
    })
    .await?;
    db::query!(r#"INSERT INTO salary
      (medic_user_id,medic_name,unit_code,period_start,period_end,total_transaksi,total_item,total_rupiah,bonus_40,status)
      VALUES ({medic.id},'Duplicate Medic',NULL,'2026-04-01','2026-04-07',1,25,2000,800,'pending'),
             ({medic.id},'Duplicate Medic','roxwood','2026-04-01','2026-04-07',1,25,2000,800,'pending')"#)
      .statement().await?;
    db::query!(r#"INSERT INTO ems2_salary_snapshots
      (source_id,medic_user_id,medic_name,period_start,period_end,total_transaksi,total_item,total_rupiah,bonus_40,status,unit_code)
      VALUES (998005,{medic.id},'Duplicate Medic','2026-04-01','2026-04-07',1,25,2000,800,'pending','roxwood')"#)
      .statement().await?;
    let shadow = db::query!("SELECT id FROM salary WHERE medic_user_id={medic.id} AND unit_code IS NULL")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i32>("id")?;
    let canonical = db::query!("SELECT id FROM effective_salary WHERE medic_user_id={medic.id}")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i32>("id")?;
    app.get("/dashboard/salaries?range=custom&from=2026-04-01&to=2026-04-07&view=local")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("summary.bonus", 800)
        .equals("salaries.0.status", "pending");
    app.post(&format!("/dashboard/salaries/{shadow}/pay"))
        .from("/dashboard/salaries")
        .acting_as(&manager)
        .json(json!({"method":"direct"}))
        .await
        .assert_status(422);
    app.post("/dashboard/salaries/998005/pay")
        .acting_as(&manager)
        .json(json!({"method":"direct","source":true}))
        .await
        .assert_redirect();
    app.assert_database_has("salary", json!({"id":canonical,"status":"paid"}))
        .await;
    app.assert_database_has("salary", json!({"id":shadow,"status":"pending"}))
        .await;
    app.post(&format!("/dashboard/salaries/{canonical}/pay"))
        .acting_as(&manager)
        .json(json!({"method":"direct"}))
        .await
        .assert_status(404);
    app.get("/dashboard/salaries?range=custom&from=2026-04-01&to=2026-04-07")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("summary.paid", 800)
        .equals("salaries.0.status", "paid");
    db::query!(r#"INSERT INTO salary
      (medic_user_id,medic_name,unit_code,period_start,period_end,total_transaksi,total_item,total_rupiah,bonus_40,status)
      VALUES ({medic.id},'Duplicate Medic',NULL,'2026-04-08','2026-04-14',1,25,2000,800,'paid'),
             ({medic.id},'Duplicate Medic','roxwood','2026-04-08','2026-04-14',1,25,2000,800,'pending'),
             ({medic.id},'Duplicate Medic',NULL,'2026-04-15','2026-04-21',1,25,2000,800,'paid'),
             ({medic.id},'Duplicate Medic','roxwood','2026-04-15','2026-04-21',1,25,2000,800,'pending')"#)
      .statement().await?;
    db::query!(r#"INSERT INTO ems2_salary_snapshots
      (source_id,medic_user_id,medic_name,period_start,period_end,total_transaksi,total_item,total_rupiah,bonus_40,status,unit_code)
      VALUES (998006,{medic.id},'Duplicate Medic','2026-04-08','2026-04-14',1,25,2000,800,'paid','roxwood'),
             (998007,{medic.id},'Duplicate Medic','2026-04-15','2026-04-21',1,25,2000,800,'pending','roxwood')"#)
      .statement().await?;
    app.get("/dashboard/salaries?range=custom&from=2026-04-08&to=2026-04-14&view=local")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("summary.bonus", 800)
        .equals("salaries.0.status", "paid");
    app.get("/dashboard/salaries?range=custom&from=2026-04-15&to=2026-04-21&view=local")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("summary.bonus", 1600)
        .equals("salaries.0.status", "review");
    Ok(())
}

#[laravel::test]
async fn salary_payments_match_verified_medics_across_name_changes(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Identity Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let medic = create!(UserRh {
        full_name: "Current Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Other Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        unit_code: "roxwood"
    })
    .await?;
    db::query!(
        r#"INSERT INTO salary (medic_user_id,medic_name,unit_code,period_start,period_end,bonus_40,status)
      VALUES ({medic.id},'Old Medic','roxwood','2026-02-01','2026-02-07',800,'pending'),
             ({other.id},'Shared Name','roxwood','2026-02-01','2026-02-07',400,'pending')"#
    )
    .statement()
    .await?;
    db::query!(r#"INSERT INTO ems2_salary_snapshots
      (source_id,source_medic_id,medic_user_id,medic_name,period_start,period_end,total_transaksi,total_item,total_rupiah,bonus_40,status,unit_code)
      VALUES (998001,1,{medic.id},'New Medic','2026-02-01','2026-02-07',1,1,2000,800,'paid','roxwood'),
             (998002,2,{medic.id},'Shared Name','2026-02-08','2026-02-14',1,1,1000,400,'pending','roxwood'),
             (998003,3,NULL,'Shared Name','2026-02-01','2026-02-07',1,1,1000,400,'pending','roxwood')"#)
      .statement().await?;
    app.get("/dashboard/salaries?range=custom&from=2026-02-01&to=2026-02-14")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("salaries.0.status", "pending")
        .equals("salaries.1.status", "paid")
        .equals("salaries.2.status", "review");
    app.post("/dashboard/salaries/998003/pay")
        .from("/dashboard/salaries")
        .acting_as(&manager)
        .json(json!({"method":"direct","source":true}))
        .await
        .assert_status(422);
    let local = db::query!("SELECT id FROM salary WHERE medic_user_id={other.id}")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i32>("id")?;
    app.post(&format!("/dashboard/salaries/{local}/pay"))
        .from("/dashboard/salaries")
        .acting_as(&manager)
        .json(json!({"method":"direct"}))
        .await
        .assert_status(422);
    let renamed = db::query!("SELECT id FROM salary WHERE medic_user_id={medic.id}")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i32>("id")?;
    app.post(&format!("/dashboard/salaries/{renamed}/pay"))
        .acting_as(&manager)
        .json(json!({"method":"direct"}))
        .await
        .assert_status(404);
    db::query!(
        r#"INSERT INTO salary (medic_user_id,medic_name,unit_code,period_start,period_end,bonus_40,status)
      VALUES ({medic.id},'Duplicate',NULL,'2026-03-01','2026-03-07',800,'pending'),
             ({medic.id},'Duplicate','roxwood','2026-03-01','2026-03-07',800,'pending')"#
    )
    .statement()
    .await?;
    db::query!(r#"INSERT INTO ems2_salary_snapshots
      (source_id,medic_user_id,medic_name,period_start,period_end,total_transaksi,total_item,total_rupiah,bonus_40,status,unit_code)
      VALUES (998004,{medic.id},'Duplicate','2026-03-01','2026-03-07',1,1,2000,800,'pending','roxwood')"#)
      .statement().await?;
    for view in ["source", "local"] {
        app.get(&format!(
            "/dashboard/salaries?range=custom&from=2026-03-01&to=2026-03-07&view={view}"
        ))
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("salaries.0.status", "review");
    }
    let duplicate = db::query!(
        "SELECT min(id)::integer AS id FROM salary WHERE medic_user_id={medic.id} AND period_start='2026-03-01'"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i32>("id")?;
    for path in [
        format!("/dashboard/salaries/{duplicate}/pay"),
        "/dashboard/salaries/998004/pay".to_string(),
    ] {
        app.post(&path)
            .from("/dashboard/salaries")
            .acting_as(&manager)
            .json(json!({"method":"direct","source":path.contains("998004")}))
            .await
            .assert_status(422);
    }
    Ok(())
}

#[laravel::test]
async fn unverified_historical_salary_payments_require_review(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Salary Review Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!(
        r#"INSERT INTO ems2_salary_snapshots
        (source_id,medic_name,period_start,period_end,total_transaksi,total_item,total_rupiah,bonus_40,status,unit_code)
        VALUES (991001,'A Review','2026-01-05','2026-01-11',1,1,250,100,'pending','roxwood'),
               (991002,'B Audited','2026-01-05','2026-01-11',1,1,500,200,'pending','roxwood'),
               (991003,'C Source Paid','2026-01-05','2026-01-11',1,1,750,300,'paid','roxwood')"#
    )
    .statement()
    .await?;
    db::query!(
        r#"INSERT INTO salary (medic_name,unit_code,period_start,period_end,total_transaksi,total_item,total_rupiah,bonus_40,status)
        VALUES ('A Review','roxwood','2026-01-05','2026-01-11',1,1,250,100,'paid'),
               ('B Audited','roxwood','2026-01-05','2026-01-11',1,1,500,200,'paid')"#
    )
    .statement()
    .await?;
    db::query!(
        r#"INSERT INTO salary_payment_audits (salary_id,paid_by_user_id,method,amount,paid_at)
        SELECT id,{manager.id},'direct',200,CURRENT_TIMESTAMP FROM salary WHERE medic_name='B Audited'"#
    )
    .statement()
    .await?;
    for path in [
        "/dashboard/salaries?range=custom&from=2026-01-05&to=2026-01-11",
        "/dashboard/salaries?range=custom&from=2026-01-05&to=2026-01-11&view=local",
    ] {
        app.get(path)
            .acting_as(&manager)
            .await
            .assert_ok()
            .assert_inertia()
            .equals("salaries.0.status", "review")
            .equals("salaries.1.status", "paid");
    }
    app.get("/dashboard/salaries?range=custom&from=2026-01-05&to=2026-01-11")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("salaries.2.status", "paid")
        .equals("summary.paid", 500);
    app.post("/dashboard/salaries/991001/pay")
        .acting_as(&manager)
        .json(json!({"method":"direct","source":true}))
        .await
        .assert_status(404);
    Ok(())
}

#[laravel::test]
async fn legacy_salary_ids_resolve_source_without_paying_colliding_local_rows(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Salary Collision Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let rows = db::query!(
        r#"INSERT INTO salary (medic_name, unit_code, period_start, period_end, bonus_40, status)
        VALUES ('Local A', 'roxwood', '2026-02-02', '2026-02-08', 100, 'pending'),
               ('Local B', 'roxwood', '2026-02-02', '2026-02-08', 200, 'pending'),
               ('Local C', 'roxwood', '2026-02-02', '2026-02-08', 300, 'pending') RETURNING id"#
    )
    .select()
    .await?;
    let ids = rows
        .iter()
        .map(|row| row.try_get::<i32>("id"))
        .collect::<laravel::Result<Vec<_>>>()?;
    let (first, second, other_unit) = (ids[0], ids[1], ids[2]);
    db::query!(r#"INSERT INTO ems2_salary_snapshots
        (source_id, source_medic_id, medic_name, period_start, period_end, total_transaksi, total_item, total_rupiah, bonus_40, status, unit_code)
        VALUES ({first}, 991, 'Source A', '2026-03-02', '2026-03-08', 1, 1, 2000, 800, 'pending', 'roxwood'),
               ({second}, 992, 'Source B', '2026-03-02', '2026-03-08', 1, 1, 1000, 400, 'pending', 'roxwood'),
               ({other_unit}, 993, 'Source Alta', '2026-03-02', '2026-03-08', 1, 1, 1000, 400, 'pending', 'alta')"#)
        .statement().await?;
    app.post("/dashboard/gaji_pay_process.php")
        .acting_as(&manager)
        .json(json!({"salary_id":first,"pay_method":"direct"}))
        .await
        .assert_json_path("message", "Gaji berhasil dibayarkan langsung ke Source A");
    app.post("/dashboard/gaji_action.php")
        .acting_as(&manager)
        .form([("id", &second.to_string())])
        .await
        .assert_redirect();
    app.post("/dashboard/gaji_pay_process.php")
        .acting_as(&manager)
        .json(json!({"salary_id":other_unit,"pay_method":"direct"}))
        .await
        .assert_status(404);
    app.assert_database_has("salary", json!({"id":first,"medic_name":"Local A","status":"pending"}))
        .await;
    app.assert_database_has("salary", json!({"id":second,"medic_name":"Local B","status":"pending"}))
        .await;
    app.assert_database_has("salary_payment_audits", json!({"ems2_source_id":first,"amount":800}))
        .await;
    app.assert_database_has("salary_payment_audits", json!({"ems2_source_id":second,"amount":400}))
        .await;
    Ok(())
}

#[laravel::test]
async fn legacy_salary_payments_share_native_guards_and_audit(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Legacy Salary Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Legacy Salary Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let rows = db::query!(
        r#"INSERT INTO salary
        (medic_name,unit_code,period_start,period_end,bonus_40,status)
        VALUES ('QA Legacy Direct','qa-unit','2026-01-05','2026-01-11',800,'pending'),
               ('QA Legacy Action','qa-unit','2026-01-05','2026-01-11',400,'pending')
        RETURNING id, medic_name"#
    )
    .select()
    .await?;
    let mut ids = std::collections::HashMap::new();
    for row in rows {
        ids.insert(row.try_get::<String>("medic_name")?, row.try_get::<i32>("id")?);
    }
    let direct = ids["QA Legacy Direct"];
    let action = ids["QA Legacy Action"];
    app.post("/dashboard/gaji_pay_process.php")
        .json(json!({"salary_id":direct,"pay_method":"direct"}))
        .await
        .assert_status(401);
    app.post("/dashboard/gaji_pay_process.php")
        .acting_as(&staff)
        .json(json!({"salary_id":direct,"pay_method":"direct"}))
        .await
        .assert_forbidden();
    app.post("/dashboard/gaji_pay_process.php")
        .acting_as(&manager)
        .json(json!({"salary_id":direct,"pay_method":"direct"}))
        .await
        .assert_ok();
    app.post("/dashboard/gaji_pay_process.php")
        .acting_as(&manager)
        .json(json!({"salary_id":direct,"pay_method":"direct"}))
        .await
        .assert_status(404);
    app.post("/dashboard/gaji_action.php")
        .acting_as(&manager)
        .form([("id", &action.to_string())])
        .await
        .assert_redirect();
    app.assert_database_has("salary_payment_audits", json!({"salary_id":direct,"amount":800}))
        .await;
    app.assert_database_has("salary_payment_audits", json!({"salary_id":action,"amount":400}))
        .await;
    app.post("/dashboard/gaji_generate_manual.php")
        .acting_as(&manager)
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn legacy_salary_duty_resolves_week_ranges_and_enforces_access(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "QA Salary Duty",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/ajax/gaji_duty_hours.php?range=week3")
        .await
        .assert_redirect_to("/login");
    laravel::db::query!("INSERT INTO system_api_controls (control_key,is_enabled) VALUES ('medical_center',0) ON CONFLICT (control_key) DO UPDATE SET is_enabled=0")
        .statement().await?;
    app.get("/ajax/gaji_duty_hours.php?range=week3")
        .acting_as(&user)
        .await
        .assert_status(502)
        .assert_json(json!({"success":false,"message":"Jam duty sementara tidak tersedia."}));
    app.get("/ajax/gaji_duty_hours.php?range=custom")
        .acting_as(&user)
        .await
        .assert_status(502);
    app.get("/ajax/gaji_duty_hours.php?range=custom&from=2026-01-08&to=2026-01-01")
        .acting_as(&user)
        .await
        .assert_status(422);
    app.get("/ajax/gaji_duty_hours.php?range=week3&unit=alta")
        .acting_as(&user)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn salary_source_history_preserves_local_payment_state(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Programmer Roxwood",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/dashboard/salaries?unit=alta")
        .acting_as(&manager)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    let manager_id = manager.id as i32;
    db::query!("UPDATE user_rh SET can_view_all_units=1 WHERE id={manager_id}")
        .statement()
        .await?;
    app.get("/dashboard/salaries?unit=alta")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit", "alta")
        .equals("can_choose_unit", true);
    db::query!(r#"INSERT INTO ems2_salary_snapshots
        (source_id,source_medic_id,medic_name,period_start,period_end,total_transaksi,total_item,total_rupiah,bonus_40,status,unit_code)
        VALUES (999991,999991,'QA Source','2026-01-05','2026-01-11',1,25,2000,800,'pending','roxwood'),
               (999992,999992,'QA Null Unit','2026-01-05','2026-01-11',1,25,2000,800,'pending',NULL)"#)
        .statement().await?;
    app.get("/dashboard/salaries?range=custom&from=2026-01-05&to=2026-01-11")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("salaries.0.source", true)
        .equals("salaries.0.name", "QA Source")
        .equals("summary.bonus", 800);
    app.post("/dashboard/salaries/999991/pay")
        .acting_as(&manager)
        .json(json!({"method":"direct","source":true}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "salary_payment_audits",
        json!({"ems2_source_id": 999991, "amount": 800}),
    )
    .await;
    app.get("/dashboard/salaries?range=custom&from=2026-01-05&to=2026-01-11")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("salaries.0.status", "paid")
        .equals("summary.paid", 800);
    app.post("/dashboard/salaries/999991/pay")
        .acting_as(&manager)
        .json(json!({"method":"direct","source":true}))
        .await
        .assert_status(404);
    db::query!("INSERT INTO salary (medic_name,unit_code,period_start,period_end,bonus_40) VALUES ('QA Null Unit','roxwood','2026-01-05','2026-01-11',500)")
        .statement().await?;
    db::query!("UPDATE ems2_salary_snapshots SET unit_code='roxwood' WHERE source_id=999992")
        .statement()
        .await?;
    app.post("/dashboard/salaries/999992/pay")
        .from("/dashboard/salaries")
        .acting_as(&manager)
        .json(json!({"method":"direct","source":true}))
        .await
        .assert_status(422);
    db::query!("UPDATE ems2_salary_snapshots SET status='paid', paid_by='Source manager' WHERE source_id=999992")
        .statement()
        .await?;
    let local = db::query!("SELECT id FROM salary WHERE medic_name='QA Null Unit'")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i32>("id")?;
    app.post(&format!("/dashboard/salaries/{local}/pay"))
        .acting_as(&manager)
        .json(json!({"method":"direct"}))
        .await
        .assert_status(422);
    app.get("/dashboard/salaries?range=custom&from=2026-01-05&to=2026-01-11&view=local")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("summary.paid", 800);
    Ok(())
}

#[laravel::test]
async fn weekly_payroll_generates_and_records_payment_once(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Payroll QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit"
    })
    .await?;
    let director = create!(UserRh {
        full_name: "Payroll QA Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "qa-unit"
    })
    .await?;
    let medic = create!(UserRh {
        full_name: "Payroll QA Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let medic_id = medic.id as i32;
    let pkg =
        db::query!("INSERT INTO packages (name, price, unit_code) VALUES ('QA Package', 2000, 'qa-unit') RETURNING id")
            .select_one()
            .await?
            .unwrap();
    let package_id: i32 = pkg.try_get("id")?;
    db::query!(r#"INSERT INTO sales (consumer_name, medic_name, medic_user_id, medic_jabatan, unit_code,
        package_id, package_name, price, original_price, qty_bandage, qty_ifaks, qty_painkiller, tx_hash, created_at)
        VALUES ('QA Consumer','Payroll QA Medic',{medic_id},'Paramedic','qa-unit',{package_id},'QA Package',2000,2000,15,5,5,
          md5(random()::text) || md5(random()::text),
          DATE_TRUNC('week',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - INTERVAL '1 day')"#).statement().await?;
    app.post("/dashboard/salaries/generate")
        .acting_as(&manager)
        .await
        .assert_forbidden();
    app.post("/dashboard/salaries/generate")
        .acting_as(&director)
        .await
        .assert_redirect();
    app.post("/dashboard/salaries/generate")
        .acting_as(&director)
        .await
        .assert_redirect();
    db::query!(r#"INSERT INTO user_farmasi_sessions (user_id, medic_name, session_start, session_end, duration_seconds)
        SELECT {medic_id}, 'Payroll QA Medic', week_start - INTERVAL '1 hour', week_start + INTERVAL '1 hour', 7200
        FROM (SELECT DATE_TRUNC('week', CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - INTERVAL '7 days' AS week_start) w
        UNION ALL
        SELECT {medic_id}, 'Payroll QA Medic', week_start + INTERVAL '6 days 23 hours',
          week_start + INTERVAL '7 days 1 hour', 7200
        FROM (SELECT DATE_TRUNC('week', CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - INTERVAL '7 days' AS week_start) w"#)
        .statement()
        .await?;
    app.get("/dashboard/salaries?range=week3")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Salaries")
        .equals("salaries.0.bonus", 800)
        .equals("salaries.0.source", false)
        .equals("summary.bonus", 800)
        .equals("can_generate", false);
    app.get("/dashboard/salaries?range=week4&view=local")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Salaries")
        .equals("salaries.0.bonus", 800)
        .equals("summary", serde_json::Value::Null)
        .equals("can_pay", false)
        .equals("can_generate", false);
    app.get("/dashboard/salaries/duty?from=2026-01-01&to=2026-01-07&view=local")
        .acting_as(&medic)
        .await
        .assert_ok();
    let row = db::query!("SELECT id FROM salary WHERE medic_user_id = {medic_id}")
        .select_one()
        .await?
        .unwrap();
    let id: i32 = row.try_get("id")?;
    let path = format!("/dashboard/salaries/{id}/pay");
    app.post(&path)
        .acting_as(&medic)
        .json(json!({ "method": "direct" }))
        .await
        .assert_forbidden();
    app.post(&path)
        .acting_as(&manager)
        .json(json!({ "method": "titip" }))
        .await
        .assert_status(422);
    app.post(&path)
        .acting_as(&manager)
        .json(json!({ "method": "titip", "proxy_user_id": medic_id }))
        .await
        .assert_redirect();
    app.post(&path)
        .acting_as(&manager)
        .json(json!({ "method": "direct" }))
        .await
        .assert_status(404);
    app.assert_database_has("salary", json!({ "id": id, "status": "paid", "bonus_40": 800 }))
        .await;
    app.assert_database_has(
        "salary_payment_audits",
        json!({ "salary_id": id, "method": "titip",
        "proxy_user_id": medic_id, "amount": 800 }),
    )
    .await;
    db::query!(
        r#"INSERT INTO sales (consumer_name,medic_name,medic_user_id,medic_jabatan,unit_code,
        package_id,package_name,price,original_price,qty_bandage,qty_ifaks,qty_painkiller,tx_hash,created_at)
        SELECT consumer_name,medic_name,medic_user_id,medic_jabatan,unit_code,package_id,package_name,
          price,original_price,qty_bandage,qty_ifaks,qty_painkiller,md5(random()::text)||md5(random()::text),
          created_at - INTERVAL '14 days' FROM sales WHERE medic_user_id={medic_id} LIMIT 1"#
    )
    .statement()
    .await?;
    app.post("/dashboard/salaries/generate")
        .acting_as(&director)
        .await
        .assert_redirect();
    app.assert_database_has(
        "salary",
        json!({ "medic_user_id": medic_id, "status": "pending", "bonus_40": 800 }),
    )
    .await;
    app.assert_database_has("salary", json!({ "id": id, "status": "paid" }))
        .await;
    let count: i64 = db::query!("SELECT COUNT(*)::bigint AS count FROM salary WHERE medic_user_id={medic_id}")
        .select_one()
        .await?
        .unwrap()
        .try_get("count")?;
    assert_eq!(count, 2);
    Ok(())
}

#[laravel::test]
async fn salary_access_normalizes_legacy_positions(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Salary Legacy Position QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "alta"
    })
    .await?;
    let id = user.id as i32;
    for position in ["Training", "Co. Asst", "Dokter Umum", "Dokter Spesialis"] {
        db::query!("UPDATE user_rh SET position={position},division='Medis',can_view_all_units=0,specialist_degrees='Sp. B' WHERE id={id}")
            .statement()
            .await?;
        let status = if position == "Training" { 403 } else { 200 };
        app.get("/dashboard/salaries")
            .acting_as(&user)
            .header("Accept", "application/json")
            .await
            .assert_status(status);
        app.get("/dashboard/salaries/duty?from=2026-01-01&to=2026-01-07")
            .acting_as(&user)
            .header("Accept", "application/json")
            .await
            .assert_status(status);
        app.post("/dashboard/salaries/generate")
            .acting_as(&user)
            .await
            .assert_forbidden();
    }
    let trainee = create!(UserRh {
        full_name: "Salary Training QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let trainee_id = trainee.id as i32;
    db::query!("UPDATE user_rh SET position='Training',division='Medis' WHERE id={trainee_id}")
        .statement()
        .await?;
    app.get("/dashboard/salaries")
        .acting_as(&trainee)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn salary_ranges_follow_jakarta_calendar_and_ignore_unused_dates(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Salary Range QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let dates = db::query!(r#"SELECT
        ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - 6)::text AS last7_start,
        (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date::text AS today,
        (date_trunc('month', CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'))::date::text AS month_start,
        (date_trunc('month', CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') + INTERVAL '1 month - 1 day')::date::text AS month_end,
        (date_trunc('week', CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - 7)::text AS week_start"#)
        .select_one().await?.unwrap();
    let last7: String = dates.try_get("last7_start")?;
    let today: String = dates.try_get("today")?;
    let month_start: String = dates.try_get("month_start")?;
    let month_end: String = dates.try_get("month_end")?;
    let week_start: String = dates.try_get("week_start")?;
    app.get("/dashboard/salaries?range=last7&from=2001-01-01&to=2001-01-02")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("start", last7)
        .equals("finish", today);
    app.get("/dashboard/salaries?range=month1")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("start", month_start)
        .equals("finish", month_end);
    app.get("/dashboard/salaries?range=week3&from=2001-01-01&to=2001-01-02")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("start", week_start);
    app.get("/dashboard/salaries?range=custom&from=2026-01-08&to=2026-01-01")
        .acting_as(&manager)
        .await
        .assert_redirect();
    Ok(())
}

#[laravel::test]
async fn archived_source_salary_is_hidden_and_cannot_be_paid(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Archived Salary Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!(r#"INSERT INTO ems2_salary_snapshots
        (source_id,medic_name,period_start,period_end,total_transaksi,total_item,total_rupiah,bonus_40,status,unit_code,source_present,source_missing_at)
        VALUES (999990,'Archived QA','2026-01-05','2026-01-11',1,25,2000,800,'pending','roxwood',false,CURRENT_TIMESTAMP)"#)
        .statement().await?;
    app.get("/dashboard/salaries?range=custom&from=2026-01-05&to=2026-01-11")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("summary.bonus", 0);
    app.post("/dashboard/salaries/999990/pay")
        .acting_as(&manager)
        .json(json!({"method":"direct","source":true}))
        .await
        .assert_status(404);
    app.post("/dashboard/gaji_pay_process.php")
        .acting_as(&manager)
        .json(json!({"id":999990}))
        .await
        .assert_status(404);
    app.assert_database_has(
        "ems2_salary_snapshots",
        json!({"source_id":999990,"source_present":false}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn payroll_summary_uses_period_and_unit_without_payment_permissions(app: Application) -> laravel::Result<()> {
    let staff = create!(UserRh {
        full_name: "Payroll Summary QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!(
        r#"INSERT INTO ems2_salary_snapshots
        (source_id,medic_name,unit_code,period_start,period_end,total_transaksi,total_item,total_rupiah,bonus_40,status)
        VALUES (998801,'Summary Medic A','roxwood','2026-03-01','2026-03-07',2,50,4000,1600,'pending'),
               (998802,'Summary Medic B','alta','2026-03-01','2026-03-07',3,75,6000,2400,'pending'),
               (998803,'Summary Medic C','roxwood','2026-03-08','2026-03-14',1,25,2000,800,'pending')"#
    )
    .statement()
    .await?;
    app.get("/dashboard/payroll-summary?range=custom&from=2026-03-01&to=2026-03-07")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("totals.medics", 1)
        .equals("totals.transactions", 2)
        .equals("totals.items", 50)
        .equals("totals.revenue", 4000)
        .equals("totals.bonus", 1600);
    app.get("/dashboard/payroll-summary?unit=alta")
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_status(403);
    app.get("/dashboard/rekap_gaji.php?range=week4")
        .acting_as(&staff)
        .await
        .assert_redirect();
    Ok(())
}

#[laravel::test]
async fn weekly_salary_unifies_history_without_counting_matching_rows_twice(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Unified Payroll Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!(r#"INSERT INTO salary (medic_name,unit_code,period_start,period_end,total_transaksi,total_item,total_rupiah,bonus_40,status)
        VALUES ('A Current','roxwood','2026-01-05','2026-01-11',1,1,250,100,'pending'),
               ('B Both','roxwood','2026-01-05','2026-01-11',1,1,500,200,'pending')"#).statement().await?;
    db::query!(
        r#"INSERT INTO ems2_salary_snapshots
        (source_id,medic_name,unit_code,period_start,period_end,total_transaksi,total_item,total_rupiah,bonus_40,status)
        VALUES (989901,'B Both','roxwood','2026-01-05','2026-01-11',1,1,500,200,'paid'),
               (989902,'C History','roxwood','2026-01-05','2026-01-11',1,1,750,300,'pending'),
               (989903,'D Alta','alta','2026-01-05','2026-01-11',1,1,750,300,'pending')"#
    )
    .statement()
    .await?;
    for suffix in ["", "&view=source", "&view=local"] {
        app.get(&format!(
            "/dashboard/salaries?range=custom&from=2026-01-05&to=2026-01-11{suffix}"
        ))
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("salaries.0.source", false)
        .equals("salaries.1.status", "paid")
        .equals("salaries.2.source", true)
        .equals("summary.transactions", 3)
        .equals("summary.bonus", 600)
        .equals("summary.paid", 200);
    }
    Ok(())
}

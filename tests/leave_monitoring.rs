use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn leave_history_only_shows_confirmers_for_recorded_returns(app: Application) -> laravel::Result<()> {
    let reviewer = create!(UserRh in "Human Resource" {
        full_name: "History Reviewer",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "qa-unit"
    })
    .await?;
    let employee = create!(UserRh {
        full_name: "History Employee",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let reviewer_id = reviewer.id as i32;
    let employee_id = employee.id as i32;
    db::query!("UPDATE user_rh SET division='Human Resource' WHERE id={reviewer_id}")
        .statement()
        .await?;
    db::query!(
        "UPDATE user_rh SET cuti_ended_at=NOW(),cuti_ended_by={reviewer_id},cuti_original_days=5 WHERE id={employee_id}"
    )
    .statement()
    .await?;
    db::query!(r#"INSERT INTO cuti_requests
        (user_id,request_code,start_date,end_date,days_total,status,actual_end_date,actual_days_used,returned_to_work_by,created_at)
        VALUES ({employee_id},'H-PENDING','2099-01-01','2099-01-05',5,'pending',NULL,NULL,NULL,NOW()),
        ({employee_id},'H-LEGACY','2099-02-01','2099-02-03',5,'approved',NULL,NULL,NULL,NOW()),
        ({employee_id},'H-EXPLICIT','2099-03-01','2099-03-05',5,'approved','2099-03-05',5,{reviewer_id},NOW())"#)
        .statement().await?;
    app.get("/dashboard/leave-history")
        .acting_as(&reviewer)
        .await
        .assert_ok()
        .assert_inertia()
        .component("LeaveHistory")
        .equals("history.0.code", "H-EXPLICIT")
        .equals("history.0.early", false)
        .equals("history.0.confirmed_by", "History Reviewer")
        .equals("history.1.code", "H-LEGACY")
        .equals("history.1.early", true)
        .equals("history.1.confirmed_by", "History Reviewer")
        .equals("history.2.code", "H-PENDING")
        .equals("history.2.confirmed_by", serde_json::Value::Null);
    Ok(())
}

#[laravel::test]
async fn legacy_return_to_work_checks_permissions_and_records_days(app: Application) -> laravel::Result<()> {
    let staff = create!(UserRh {
        full_name: "Legacy Return Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Legacy Return Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let id = staff.id as i32;
    db::query!(
        r#"UPDATE user_rh SET cuti_status='active',
      cuti_start_date=(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date-2,
      cuti_end_date=(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date+2,
      cuti_days_total=5 WHERE id={id}"#
    )
    .statement()
    .await?;
    let request: i32 = db::query!(
        r#"INSERT INTO cuti_requests
      (user_id,start_date,end_date,days_total,status)
      SELECT id,cuti_start_date,cuti_end_date,5,'approved' FROM user_rh WHERE id={id} RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap()
    .try_get("id")?;
    let path = "/dashboard/tracking_cuti_resign_action.php";
    let body = json!({"action":"kembali_cuti","user_id":id,"notes":"Kembali bertugas"});
    app.post(path)
        .acting_as(&staff)
        .json(body.clone())
        .await
        .assert_status(403)
        .assert_json_path("message", "Akses ditolak untuk peran, divisi, atau unit Anda.");
    app.post(path)
        .acting_as(&manager)
        .json(body.clone())
        .await
        .assert_ok()
        .assert_json_path("success", true);
    app.assert_database_has(
        "cuti_requests",
        json!({"id":request,"actual_days_used":3,"status_change_reason":"Kembali bertugas"}),
    )
    .await;
    app.assert_database_has(
        "user_rh",
        json!({"id":id,"cuti_status":"inactive","cuti_original_days":5,"cuti_days_total":3}),
    )
    .await;
    app.post(path)
        .acting_as(&manager)
        .json(body)
        .await
        .assert_status(404)
        .assert_json_path("success", false);
    Ok(())
}

#[laravel::test]
async fn correcting_an_unrelated_leave_preserves_the_active_period(app: Application) -> laravel::Result<()> {
    let employee = create!(UserRh {
        full_name: "Leave Correction Employee",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Leave Correction Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit"
    })
    .await?;
    let target = employee.id as i32;
    db::query!("UPDATE user_rh SET cuti_status='active',cuti_start_date='2099-01-01',cuti_end_date='2099-01-03',cuti_days_total=3 WHERE id={target}")
        .statement().await?;
    let row = db::query!(
        r#"INSERT INTO cuti_requests (user_id,start_date,end_date,days_total,status)
        VALUES ({target},'2099-02-01','2099-02-02',2,'pending') RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap();
    let request: i32 = row.try_get("id")?;
    app.post(&format!("/dashboard/leave-history/{request}/status"))
        .acting_as(&manager)
        .json(json!({"status":"rejected","reason":"Koreksi pengajuan lain"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "user_rh",
        json!({"id":target,"cuti_status":"active",
        "cuti_start_date":"2099-01-01","cuti_end_date":"2099-01-03","cuti_days_total":3}),
    )
    .await;
    app.assert_database_has(
        "account_logs",
        json!({"user_id":target,"full_name_after":"Leave Correction Employee"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn leave_monitoring_shows_latest_pending_request_and_approved_count(app: Application) -> laravel::Result<()> {
    let staff = create!(UserRh {
        full_name: "Tracking Applicant QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Tracking Reviewer QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit"
    })
    .await?;
    let id = staff.id as i32;
    db::query!(r#"INSERT INTO cuti_requests (user_id,request_code,start_date,end_date,days_total,status,reason_ic,reason_ooc,created_at)
      VALUES ({id},'CT-QA-OLD','2099-01-01','2099-01-02',2,'approved','Lama','Lama',NOW()-interval '1 day'),
      ({id},'CT-QA-NEW','2099-02-01','2099-02-03',3,'pending','Keluarga','Pribadi',NOW())"#)
      .statement().await?;
    app.get("/dashboard/leave-monitoring")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("LeaveMonitoring")
        .equals("medics.0.status", "Pending")
        .equals("medics.0.latest_code", "CT-QA-NEW")
        .equals("medics.0.approved_count", 1)
        .equals("medics.0.reason_ic", "Keluarga");
    Ok(())
}

#[laravel::test]
async fn leave_monitoring_orders_pending_requests_by_latest_submission(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Ordering Reviewer QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit"
    })
    .await?;
    let mut employees = Vec::new();
    for name in ["A Ordering QA", "Z Ordering QA"] {
        let employee = create!(UserRh {
            full_name: name,
            password: "qa-pin",
            is_active: 1,
            is_verified: 1,
            role: "Staff",
            unit_code: "qa-unit"
        })
        .await?;
        employees.push(employee.id as i32);
    }
    let first = employees[0];
    let last = employees[1];
    db::query!(r#"UPDATE user_rh SET batch=991 WHERE id IN ({first},{last})"#)
        .statement()
        .await?;
    db::query!(
        r#"INSERT INTO cuti_requests (user_id,request_code,start_date,end_date,days_total,status,created_at)
      VALUES ({first},'CT-ORDER-OLD','2099-01-01','2099-01-02',2,'pending',NOW()-interval '1 day'),
      ({last},'CT-ORDER-NEW','2099-02-01','2099-02-02',2,'pending',NOW())"#
    )
    .statement()
    .await?;
    app.get("/dashboard/leave-monitoring?batch=991")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("LeaveMonitoring")
        .equals("medics.0.latest_code", "CT-ORDER-NEW")
        .equals("medics.1.latest_code", "CT-ORDER-OLD");
    Ok(())
}

#[laravel::test]
async fn expired_leaves_are_cleared_once_after_the_last_wib_date(app: Application) -> laravel::Result<()> {
    let mut ids = Vec::new();
    for name in ["QA Expired", "QA Today", "QA Future"] {
        let user = create!(UserRh {
            full_name: name,
            password: "qa-pin",
            is_active: 1,
            is_verified: 1,
            role: "Staff",
            unit_code: "qa-unit"
        })
        .await?;
        ids.push(user.id as i32);
    }
    for (id, offset) in ids.iter().zip([-1_i32, 0, 1]) {
        db::query!(
            r#"UPDATE user_rh SET cuti_status='active',
          cuti_start_date=(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - 3,
          cuti_end_date=(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date + {offset},
          cuti_days_total=4 WHERE id={id}"#
        )
        .statement()
        .await?;
    }
    let expired = ids[0];
    app::http::handlers::leave_monitoring::expire_leaves().await?;
    assert_eq!(app::http::handlers::leave_monitoring::expire_leaves().await?, 0);
    app.assert_database_has(
        "user_rh",
        json!({"id":expired,"cuti_status":"inactive","cuti_end_date":null}),
    )
    .await;
    app.assert_database_has("user_rh", json!({"id":ids[1],"cuti_status":"active"}))
        .await;
    app.assert_database_has("user_rh", json!({"id":ids[2],"cuti_status":"active"}))
        .await;
    app.assert_database_has(
        "account_update_logs",
        json!({"target_user_id":expired,"action_type":"cuti_expired"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn leave_monitoring_records_returns_and_audits_status_changes(app: Application) -> laravel::Result<()> {
    let staff = create!(UserRh {
        full_name: "Monitoring QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Monitoring QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit"
    })
    .await?;
    let manager_id = manager.id as i32;
    db::query!("UPDATE user_rh SET division='Human Resource' WHERE id={manager_id}")
        .statement()
        .await?;
    let id = staff.id as i32;
    db::query!(
        r#"UPDATE user_rh SET cuti_status='active',
      cuti_start_date=(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - 2,
      cuti_end_date=(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date + 2,
      cuti_days_total=5 WHERE id={id}"#
    )
    .statement()
    .await?;
    let row = db::query!(
        r#"INSERT INTO cuti_requests (user_id, start_date, end_date, days_total, status)
        VALUES ({id}, (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - 2,
          (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date + 2, 5, 'approved') RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap();
    let request: i32 = row.try_get("id")?;
    app.get("/dashboard/leave-monitoring")
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get("/dashboard/leave-monitoring")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("LeaveMonitoring");
    app.get("/dashboard/leave-history")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("LeaveHistory")
        .equals("history.0.days", 5);
    app.post(&format!("/dashboard/leave-monitoring/{id}/return"))
        .acting_as(&manager)
        .json(json!({ "notes": "Kembali bertugas" }))
        .await
        .assert_redirect();
    app.assert_database_has("cuti_requests", json!({ "id": request, "actual_days_used": 3 }))
        .await;
    app.post(&format!("/dashboard/leave-history/{request}/status"))
        .acting_as(&manager)
        .json(json!({ "status": "rejected", "reason": "Koreksi sesuai verifikasi manajemen" }))
        .await
        .assert_redirect();
    app.assert_database_has(
        "cuti_requests",
        json!({ "id": request, "status": "rejected",
        "status_change_reason": "Koreksi sesuai verifikasi manajemen" }),
    )
    .await;
    let inactive = create!(UserRh {
        full_name: "Inactive QA",
        password: "qa-pin",
        is_active: 0,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    app.get("/dashboard")
        .acting_as(&inactive)
        .await
        .assert_redirect_to("/login");
    Ok(())
}

#[laravel::test]
async fn monitoring_filters_include_batches_and_resignations_beyond_initial_limit(
    app: Application,
) -> laravel::Result<()> {
    let director = create!(UserRh in "Human Resource" {
        full_name: "Monitoring Filter Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "qa-unit"
    })
    .await?;
    db::query!(
        r#"INSERT INTO user_rh (full_name,pin,is_active,is_verified,role,unit_code,batch)
      SELECT 'A Filter QA ' || n,'qa',1,1,'Staff','qa-unit',1 FROM generate_series(1,501) n"#
    )
    .statement()
    .await?;
    db::query!(
        r#"INSERT INTO user_rh (full_name,pin,is_active,is_verified,role,unit_code,batch)
      VALUES ('Z Active Filter QA','qa',1,1,'Staff','qa-unit',77),
             ('Z Resigned Filter QA','qa',0,1,'Staff','qa-unit',78)"#
    )
    .statement()
    .await?;

    app.get("/dashboard/leave-monitoring?batch=77")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("medics.0.name", "Z Active Filter QA")
        .equals("filters.batch", 77);
    app.get("/dashboard/leave-monitoring?status=resigned&batch=78")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("medics.0.name", "Z Resigned Filter QA")
        .equals("medics.0.status", "Resigned");
    db::query!(
        r#"UPDATE user_rh SET cuti_status='active',
      cuti_start_date=(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - 1,
      cuti_end_date=(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date + 1
      WHERE full_name='Z Active Filter QA'"#
    )
    .statement()
    .await?;
    db::query!(
        r#"INSERT INTO cuti_requests (user_id,start_date,end_date,days_total,status)
      SELECT id,(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date + 2,
      (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date + 3,2,'pending'
      FROM user_rh WHERE full_name='Z Active Filter QA'"#
    )
    .statement()
    .await?;
    app.get("/dashboard/leave-monitoring?status=on_cuti&batch=77")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("medics.0.status", "Pending")
        .equals("medics.0.on_leave", true);
    Ok(())
}

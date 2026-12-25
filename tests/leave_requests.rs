use app::models::UserRh;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn leave_tabs_follow_legacy_navigation_and_review_permissions(app: Application) -> laravel::Result<()> {
    let staff = create!(UserRh {
        full_name: "Leave Tab Staff QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Leave Tab Director QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/dashboard/leave-requests?tab=resign")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("tab", "resign");
    app.get("/dashboard/leave-requests?tab=approval")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("tab", "cuti");
    app.get("/dashboard/leave-requests?tab=approval")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("tab", "approval");
    app.get("/dashboard/leave-requests?tab=unknown")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("tab", "cuti");
    Ok(())
}

#[laravel::test]
async fn legacy_leave_actions_share_native_permissions_and_updates(app: Application) -> laravel::Result<()> {
    let staff = create!(UserRh {
        full_name: "Legacy Leave Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Legacy Leave Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let path = "/dashboard/pengajuan_cuti_resign_action.php";
    app.post(path)
        .acting_as(&staff)
        .json(json!({"action":"submit_cuti","ajax":"1","start_date":"2099-02-30",
        "end_date":"2099-03-01","reason_ic":"IC","reason_ooc":"OOC"}))
        .await
        .assert_status(422)
        .assert_json_path("success", false);
    app.post(path)
        .json(json!({"action":"submit_cuti"}))
        .await
        .assert_status(401);
    app.post(path)
        .acting_as(&staff)
        .json(json!({
            "action":"submit_cuti","ajax":"1","start_date":"2099-02-01","end_date":"2099-02-02",
            "reason_ic":"Keluarga","reason_ooc":"Pribadi"
        }))
        .await
        .assert_ok()
        .assert_json_path("success", true);
    app.post(path)
        .acting_as(&staff)
        .json(json!({
            "action":"submit_resign","ajax":"1","reason_ic":"Pindah","reason_ooc":"Pindah"
        }))
        .await
        .assert_ok()
        .assert_json_path("success", true);
    let target = staff.id as i32;
    let leave: i32 = laravel::db::query!("SELECT id FROM cuti_requests WHERE user_id={target}")
        .select_one()
        .await?
        .unwrap()
        .try_get("id")?;
    let resign: i32 = laravel::db::query!("SELECT id FROM resign_requests WHERE user_id={target}")
        .select_one()
        .await?
        .unwrap()
        .try_get("id")?;
    laravel::db::query!("UPDATE cuti_requests SET request_code='CU-QA-LEAVE' WHERE id={leave}")
        .statement()
        .await?;
    laravel::db::query!("UPDATE resign_requests SET request_code='RE-QA-RESIGN' WHERE id={resign}")
        .statement()
        .await?;
    let approval = json!({"action":"approve_cuti","request_id":leave,
        "manager_approval_reply":"Disetujui sesuai jadwal kerja"});
    app.post(path)
        .acting_as(&manager)
        .json(json!({"action":"approve_cuti","request_id":leave}))
        .await
        .assert_status(422)
        .assert_json_path("success", false);
    app.post(path)
        .acting_as(&staff)
        .json(approval.clone())
        .await
        .assert_forbidden();
    app.post(path)
        .acting_as(&manager)
        .json(approval.clone())
        .await
        .assert_ok()
        .assert_json_path("success", true)
        .assert_json_path("message", "Pengajuan cuti CU-QA-LEAVE berhasil disetujui");
    app.post(path)
        .acting_as(&manager)
        .json(approval)
        .await
        .assert_status(404);
    app.assert_database_has("user_rh", json!({"id":target,"cuti_status":"active"}))
        .await;
    app.post(path)
        .acting_as(&manager)
        .json(json!({"action":"reject_resign","request_id":resign,
        "rejection_reason":"Jadwal belum tersedia"}))
        .await
        .assert_ok()
        .assert_json_path("success", true)
        .assert_json_path("message", "Pengajuan resign RE-QA-RESIGN berhasil ditolak");
    app.post(path)
        .acting_as(&manager)
        .json(json!({"action":"edit_resign_status","request_id":resign,
        "status":"approved","status_change_reason":"Koreksi administrasi"}))
        .await
        .assert_ok()
        .assert_json_path("success", true);
    app.assert_database_has("user_rh", json!({"id":target,"is_active":0}))
        .await;
    app.post(path)
        .acting_as(&manager)
        .json(json!({"action":"edit_cuti_status","request_id":leave,
        "status":"pending","status_change_reason":"Koreksi jadwal"}))
        .await
        .assert_ok()
        .assert_json_path("success", true);
    app.post(path)
        .acting_as(&manager)
        .json(json!({"action":"reject_cuti","request_id":leave,
        "rejection_reason":"Jadwal berubah"}))
        .await
        .assert_ok()
        .assert_json_path("success", true)
        .assert_json_path("message", "Pengajuan cuti CU-QA-LEAVE berhasil ditolak");
    app.post(path)
        .acting_as(&manager)
        .json(json!({"action":"edit_resign_status","request_id":resign,
        "status":"pending","status_change_reason":"Pemeriksaan ulang"}))
        .await
        .assert_ok()
        .assert_json_path("success", true);
    app.post(path)
        .acting_as(&manager)
        .json(json!({"action":"approve_resign","request_id":resign}))
        .await
        .assert_ok()
        .assert_json_path("success", true)
        .assert_json_path(
            "message",
            "Pengajuan resign RE-QA-RESIGN berhasil disetujui. User Legacy Leave Staff telah dinonaktifkan.",
        );
    Ok(())
}

#[laravel::test]
async fn legacy_leave_details_require_ownership_or_review_access(app: Application) -> laravel::Result<()> {
    let owner = create!(UserRh {
        full_name: "Leave Detail Owner",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Leave Detail Other",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let reviewer = create!(UserRh in "Human Resource" {
        full_name: "Leave Detail Reviewer",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    app.post("/dashboard/leave-requests/leave")
        .acting_as(&owner)
        .json(json!({"start_date":"2099-01-01","end_date":"2099-01-02","reason_ic":"IC","reason_ooc":"OOC"}))
        .await
        .assert_redirect();
    app.post("/dashboard/leave-requests/resign")
        .acting_as(&owner)
        .json(json!({"reason_ic":"IC","reason_ooc":"OOC"}))
        .await
        .assert_redirect();
    let owner_id = owner.id as i32;
    let leave_id: i32 = laravel::db::query!("SELECT id FROM cuti_requests WHERE user_id={owner_id}")
        .select_one()
        .await?
        .unwrap()
        .try_get("id")?;
    let resign_id: i32 = laravel::db::query!("SELECT id FROM resign_requests WHERE user_id={owner_id}")
        .select_one()
        .await?
        .unwrap()
        .try_get("id")?;
    for (id, action) in [(leave_id, "get_cuti_detail"), (resign_id, "get_resign_detail")] {
        let path = format!("/dashboard/pengajuan_cuti_resign_action.php?action={action}&request_id={id}");
        app.get(&path).await.assert_redirect_to("/login");
        app.get(&path).acting_as(&other).await.assert_status(404);
        app.get(&path)
            .acting_as(&owner)
            .await
            .assert_ok()
            .assert_json_path("data.full_name", "Leave Detail Owner")
            .assert_json_path("success", true);
        app.get(&path)
            .acting_as(&reviewer)
            .await
            .assert_ok()
            .assert_json_path("data.reason_ic", "IC");
    }
    Ok(())
}

#[laravel::test]
async fn leave_requests_validate_and_require_manager_review(app: Application) -> laravel::Result<()> {
    let staff = create!(UserRh {
        full_name: "Leave QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Leave QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit"
    })
    .await?;
    let outsider = create!(UserRh {
        full_name: "Leave QA Other",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "other-unit"
    })
    .await?;
    let body = json!({ "start_date": "2099-01-01", "end_date": "2099-01-03",
        "reason_ic": "Keperluan keluarga", "reason_ooc": "Keperluan pribadi" });
    app.get("/dashboard/leave-requests").await.assert_redirect_to("/login");
    app.post("/dashboard/leave-requests/leave")
        .acting_as(&staff)
        .json(body.clone())
        .await
        .assert_redirect();
    app.post("/dashboard/leave-requests/leave")
        .acting_as(&staff)
        .json(json!({ "start_date": "2099-01-03", "end_date": "2099-01-01",
            "reason_ic": "Keperluan keluarga", "reason_ooc": "Keperluan pribadi" }))
        .await
        .assert_status(422);
    app.get("/dashboard/leave-requests")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .component("LeaveRequests")
        .equals("requests.0.days", 3);
    app.get("/dashboard/leave-requests")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("LeaveRequests")
        .equals("pending.0.kind", "leave");
    app.get("/dashboard/leave-requests")
        .acting_as(&outsider)
        .await
        .assert_ok()
        .assert_inertia()
        .component("LeaveRequests");
    let staff_id = staff.id as i32;
    let row = laravel::db::query!("SELECT id, request_code FROM cuti_requests WHERE user_id = {staff_id}")
        .select_one()
        .await?
        .unwrap();
    let id: i32 = row.try_get("id")?;
    let code: String = row.try_get("request_code")?;
    let parts: Vec<_> = code.split('-').collect();
    assert_eq!(parts.len(), 3);
    assert_eq!(parts[0], "CU");
    assert_eq!(parts[1].len(), 8);
    assert!(parts[1].bytes().all(|c| c.is_ascii_digit()));
    assert_eq!(parts[2].len(), 4);
    assert!(
        parts[2]
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'A'..=b'F').contains(&c))
    );
    let path = format!("/dashboard/leave-requests/leave/{id}/decision");
    app.post(&path)
        .acting_as(&staff)
        .json(json!({ "status": "approved" }))
        .await
        .assert_forbidden();
    app.post(&path)
        .acting_as(&outsider)
        .json(json!({ "status": "approved" }))
        .await
        .assert_forbidden();
    app.post(&path)
        .acting_as(&manager)
        .json(json!({ "status": "rejected", "reason": "" }))
        .await
        .assert_status(422);
    app.post(&path)
        .acting_as(&manager)
        .json(json!({ "status": "approved", "reason": "Singkat" }))
        .await
        .assert_status(422);
    app.post(&path)
        .acting_as(&manager)
        .json(json!({ "status": "approved", "reason": "Disetujui sesuai pemeriksaan jadwal" }))
        .await
        .assert_redirect();
    app.post(&path)
        .acting_as(&manager)
        .json(json!({ "status": "approved", "reason": "Pemeriksaan ulang jadwal cuti" }))
        .await
        .assert_status(404);
    app.assert_database_has("cuti_requests", json!({ "id": id, "status": "approved" }))
        .await;
    app.assert_database_has("user_rh", json!({ "id": staff_id, "cuti_status": "active" }))
        .await;
    app.post("/dashboard/leave-requests/resign")
        .acting_as(&staff)
        .json(json!({ "reason_ic": "Pindah tugas", "reason_ooc": "Pindah tempat" }))
        .await
        .assert_redirect();
    let row = laravel::db::query!("SELECT id, request_code FROM resign_requests WHERE user_id = {staff_id}")
        .select_one()
        .await?
        .unwrap();
    let resign_id: i32 = row.try_get("id")?;
    let code: String = row.try_get("request_code")?;
    let parts: Vec<_> = code.split('-').collect();
    assert_eq!(parts.len(), 3);
    assert_eq!(parts[0], "RE");
    assert_eq!(parts[1].len(), 8);
    assert!(parts[1].bytes().all(|c| c.is_ascii_digit()));
    assert_eq!(parts[2].len(), 4);
    assert!(
        parts[2]
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'A'..=b'F').contains(&c))
    );
    app.post(&format!("/dashboard/leave-requests/resign/{resign_id}/decision"))
        .acting_as(&manager)
        .json(json!({ "status": "approved" }))
        .await
        .assert_redirect();
    app.assert_database_has("user_rh", json!({ "id": staff_id, "is_active": 0 }))
        .await;
    Ok(())
}

#[laravel::test]
async fn leave_review_matches_source_roles_and_global_queue(app: Application) -> laravel::Result<()> {
    let applicant = create!(UserRh {
        full_name: "Leave Other Unit QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    let reviewer = create!(UserRh in "Human Resource" {
        full_name: "Leave Probation QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Probation Manager",
        unit_code: "roxwood"
    })
    .await?;
    let hr = create!(UserRh {
        full_name: "Leave HR Reader QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let hr_id = hr.id as i32;
    laravel::db::query!("UPDATE user_rh SET division='Human Resource' WHERE id={hr_id}")
        .statement()
        .await?;
    let body = json!({"start_date":"2099-02-01","end_date":"2099-02-02","reason_ic":"QA","reason_ooc":"QA"});
    for _ in 0..2 {
        app.post("/dashboard/leave-requests/leave")
            .acting_as(&applicant)
            .json(body.clone())
            .await
            .assert_redirect();
    }
    app.get("/dashboard/leave-requests")
        .acting_as(&reviewer)
        .await
        .assert_ok()
        .assert_inertia()
        .component("LeaveRequests")
        .equals("can_review", true);
    app.get("/dashboard/leave-monitoring")
        .acting_as(&reviewer)
        .await
        .assert_ok();
    app.get("/dashboard/leave-history")
        .acting_as(&hr)
        .await
        .assert_ok()
        .assert_inertia()
        .component("LeaveHistory")
        .equals("can_edit", false);
    app.get("/dashboard/leave-monitoring")
        .acting_as(&hr)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn resign_status_correction_restores_only_the_matching_resignation(app: Application) -> laravel::Result<()> {
    use laravel::db;
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Resign Correction Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Resign Correction Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let target = staff.id as i32;
    app.post("/dashboard/leave-requests/resign")
        .acting_as(&staff)
        .json(json!({"reason_ic":"Pindah tugas","reason_ooc":"Perubahan jadwal"}))
        .await
        .assert_redirect();
    let id = db::query!("SELECT id FROM resign_requests WHERE user_id={target} ORDER BY id DESC LIMIT 1")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i32>("id")?;
    app.post(&format!("/dashboard/leave-requests/resign/{id}/decision"))
        .acting_as(&manager)
        .json(json!({"status":"approved"}))
        .await
        .assert_redirect();
    let path = format!("/dashboard/resign-history/{id}/status");
    app.post(&path)
        .acting_as(&staff)
        .json(json!({"status":"pending","reason":"QA"}))
        .await
        .assert_forbidden();
    app.post(&path)
        .acting_as(&manager)
        .json(json!({"status":"pending","reason":""}))
        .await
        .assert_status(422);
    app.post(&path)
        .acting_as(&manager)
        .json(json!({"status":"pending","reason":"Perlu pemeriksaan ulang"}))
        .await
        .assert_redirect();
    app.assert_database_has("user_rh", json!({"id":target,"is_active":1}))
        .await;
    app.assert_database_has(
        "resign_requests",
        json!({"id":id,"status":"pending","status_change_reason":"Perlu pemeriksaan ulang"}),
    )
    .await;
    app.post(&path)
        .acting_as(&manager)
        .json(json!({"status":"approved","reason":"Hasil pemeriksaan ulang"}))
        .await
        .assert_redirect();
    app.assert_database_has("user_rh", json!({"id":target,"is_active":0}))
        .await;
    db::query!("UPDATE user_rh SET resign_reason='Penonaktifan terpisah' WHERE id={target}")
        .statement()
        .await?;
    app.post(&path)
        .acting_as(&manager)
        .json(json!({"status":"rejected","reason":"Koreksi keputusan"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "user_rh",
        json!({"id":target,"is_active":0,"resign_reason":"Penonaktifan terpisah"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn legacy_corrections_report_missing_requests_and_overlapping_leave(app: Application) -> laravel::Result<()> {
    let staff = create!(UserRh {
        full_name: "Correction Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Correction Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let target = staff.id as i32;
    laravel::db::query!(
        r#"INSERT INTO cuti_requests
        (user_id,request_code,start_date,end_date,days_total,status)
        VALUES ({target},'QA-APPROVED','2099-04-01','2099-04-05',5,'approved'),
               ({target},'QA-PENDING','2099-04-03','2099-04-07',5,'pending')"#
    )
    .statement()
    .await?;
    let pending: i32 =
        laravel::db::query!("SELECT id FROM cuti_requests WHERE request_code='QA-PENDING' AND user_id={target}")
            .select_one()
            .await?
            .unwrap()
            .try_get("id")?;
    let path = "/dashboard/pengajuan_cuti_resign_action.php";
    for action in ["edit_cuti_status", "edit_resign_status"] {
        app.post(path)
            .acting_as(&manager)
            .json(json!({"action":action,"request_id":2147483647,"status":"pending","status_change_reason":"Koreksi"}))
            .await
            .assert_status(404)
            .assert_json_path("success", false);
    }
    app.post(path).acting_as(&manager)
        .json(json!({"action":"edit_cuti_status","request_id":pending,"status":"approved","status_change_reason":"Koreksi"}))
        .await.assert_status(422).assert_json_path("success", false);
    app.assert_database_has("cuti_requests", json!({"id":pending,"status":"pending"}))
        .await;
    app.post(path)
        .acting_as(&manager)
        .json(json!({"action":"approve_cuti","request_id":pending,
            "manager_approval_reply":"Disetujui sesuai jadwal kerja"}))
        .await
        .assert_status(422)
        .assert_json_path("success", false);
    app.post(&format!("/dashboard/leave-requests/leave/{pending}/decision"))
        .acting_as(&manager)
        .json(json!({"status":"approved","reason":"Disetujui sesuai jadwal kerja"}))
        .await
        .assert_status(422);
    app.assert_database_has("cuti_requests", json!({"id":pending,"status":"pending"}))
        .await;
    laravel::db::query!("UPDATE cuti_requests SET actual_end_date='2099-04-02' WHERE request_code='QA-APPROVED'")
        .statement()
        .await?;
    app.post(path)
        .acting_as(&manager)
        .json(json!({"action":"approve_cuti","request_id":pending,
            "manager_approval_reply":"Disetujui sesuai jadwal kerja"}))
        .await
        .assert_ok()
        .assert_json_path("success", true);
    app.assert_database_has("cuti_requests", json!({"id":pending,"status":"approved"}))
        .await;
    Ok(())
}

#[laravel::test]
async fn resign_decisions_revoke_sessions_even_after_reactivation(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Resign Session Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    for (index, name) in ["Native", "Legacy", "Correction"].into_iter().enumerate() {
        let staff = create!(UserRh {
            full_name: format!("Resign Session {name}"),
            password: "qa-pin",
            is_active: 1,
            is_verified: 1,
            role: "Staff",
            unit_code: "roxwood"
        })
        .await?;
        let target = staff.id as i32;
        let session_id = format!("qa-resign-{target}");
        laravel::db::query!(
            "INSERT INTO sessions (id,user_id,payload,last_activity) VALUES ({session_id},{target},'qa',CURRENT_TIMESTAMP)"
        )
        .statement()
        .await?;
        laravel::db::query!("INSERT INTO login_devices (user_id,token_hash,expires_at) VALUES ({target},'qa',CURRENT_TIMESTAMP+INTERVAL '1 day')")
            .statement().await?;
        laravel::db::query!("INSERT INTO remember_tokens (user_id,token_hash,expired_at) VALUES ({target},'qa',CURRENT_TIMESTAMP+INTERVAL '1 day')")
            .statement().await?;
        let id = laravel::db::query!("INSERT INTO resign_requests (user_id,request_code,reason_ic,reason_ooc,status) VALUES ({target},{session_id},'QA','QA','pending') RETURNING id")
            .select_one().await?.unwrap().try_get::<i32>("id")?;
        match index {
            0 => app
                .post(&format!("/dashboard/leave-requests/resign/{id}/decision"))
                .acting_as(&manager)
                .json(json!({"status":"approved"}))
                .await
                .assert_redirect(),
            1 => app
                .post("/dashboard/pengajuan_cuti_resign_action.php")
                .acting_as(&manager)
                .json(json!({"action":"approve_resign","request_id":id}))
                .await
                .assert_ok(),
            _ => app
                .post(&format!("/dashboard/resign-history/{id}/status"))
                .acting_as(&manager)
                .json(json!({"status":"approved","reason":"Pemeriksaan ulang"}))
                .await
                .assert_redirect(),
        };
        let revoked = laravel::db::query!(
            r#"SELECT
          NOT EXISTS(SELECT 1 FROM sessions WHERE user_id={target})
          AND NOT EXISTS(SELECT 1 FROM remember_tokens WHERE user_id={target})
          AND EXISTS(SELECT 1 FROM login_devices WHERE user_id={target} AND expires_at<=CURRENT_TIMESTAMP) AS revoked"#
        )
        .select_one()
        .await?
        .unwrap()
        .try_get::<bool>("revoked")?;
        assert!(revoked);
        laravel::db::query!("UPDATE user_rh SET is_active=1 WHERE id={target}")
            .statement()
            .await?;
        let device_valid = laravel::db::query!("SELECT EXISTS(SELECT 1 FROM login_devices WHERE user_id={target} AND expires_at>CURRENT_TIMESTAMP) AS valid")
            .select_one().await?.unwrap().try_get::<bool>("valid")?;
        assert!(!device_valid);
    }
    Ok(())
}

#[laravel::test]
async fn legacy_leave_detail_returns_json_errors_for_invalid_queries(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Leave Query QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    for (query, error) in [
        ("", "Action tidak dikenali"),
        ("?action=unknown&request_id=1", "Action tidak dikenali"),
        ("?action=get_cuti_detail", "Request ID tidak valid"),
        ("?action=get_resign_detail&request_id=abc", "Request ID tidak valid"),
        ("?action=get_cuti_detail&request_id=0", "Request ID tidak valid"),
    ] {
        app.get(&format!("/dashboard/pengajuan_cuti_resign_action.php{query}"))
            .acting_as(&user)
            .await
            .assert_status(400)
            .assert_json_path("success", false)
            .assert_json_path("error", error);
    }
    Ok(())
}

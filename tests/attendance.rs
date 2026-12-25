use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn attendance_pages_bind_account_ids_as_postgres_integers(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Attendance Login QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET position='general_practitioner' WHERE id={user.id}")
        .statement()
        .await?;
    db::query!("INSERT INTO system_api_controls (control_key,is_enabled) VALUES ('medical_center',0) ON CONFLICT (control_key) DO UPDATE SET is_enabled=0")
        .statement().await?;
    let login = app
        .post("/login")
        .json(json!({"full_name":"Attendance Login QA","pin":"1234"}))
        .await;
    app.get("/dashboard/web-work-hours")
        .with_cookies_from(&login)
        .await
        .assert_ok();
    app.get("/dashboard/attendance-report")
        .with_cookies_from(&login)
        .await
        .assert_ok();
    app.get("/dashboard/attendance-report/export")
        .with_cookies_from(&login)
        .await
        .assert_status(503);
    Ok(())
}

#[laravel::test]
async fn attendance_report_restricts_the_selected_unit_for_pages_and_exports(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Programmer Roxwood",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    laravel::db::query!(
        "UPDATE user_rh SET can_view_all_units=1,position='general_practitioner' WHERE id={manager.id}"
    )
    .statement()
    .await?;
    let login = app
        .post("/login")
        .json(json!({"full_name":"Programmer Roxwood","pin":"1234"}))
        .await;
    let alta = app.get("/dashboard?unit=alta").with_cookies_from(&login).await;
    alta.assert_ok();
    app.get("/dashboard/attendance-report")
        .with_cookies_from(&login)
        .with_cookies_from(&alta)
        .await
        .assert_forbidden();
    app.get("/dashboard/attendance-report/export")
        .with_cookies_from(&login)
        .with_cookies_from(&alta)
        .await
        .assert_forbidden();
    app.get("/dashboard/laporan_absensi_export.php?type=monthly")
        .with_cookies_from(&login)
        .with_cookies_from(&alta)
        .await
        .assert_forbidden();
    app.get("/dashboard/laporan_absensi_export.php?unit=roxwood&type=custom&start=invalid&end=2026-12-07")
        .with_cookies_from(&login)
        .with_cookies_from(&alta)
        .await
        .assert_status(400);
    Ok(())
}

#[laravel::test]
async fn duty_hours_uses_source_position_aliases_and_remote_role_names(_app: Application) -> laravel::Result<()> {
    use app::integrations::duty_hours;
    use laravel::http::client;

    let mut ids = Vec::new();
    for (name, citizen, position) in [
        ("QA Training", "QA-TRAIN", "training"),
        ("QA GP", "QA-GP", "GP"),
        ("QA Dr Umum", "QA-DR", "Dr Umum"),
        ("QA Nonmedical", "QA-NON", "perawat"),
    ] {
        let user = create!(UserRh {
            full_name: name,
            citizen_id: citizen,
            password: "qa-pin",
            is_active: 1,
            is_verified: 1,
            role: "Staff",
            unit_code: "roxwood"
        })
        .await?;
        db::query!("UPDATE user_rh SET position={position} WHERE id={user.id}")
            .statement()
            .await?;
        ids.push(user.id as i64);
    }
    let _http = client::fake()
        .with(
            "medicalcenterime.my.id/api/duty-hours*",
            json!({
                "success": true, "data": [
                    {"name":"QA Training", "hospital":"roxwood", "citizen_id":"QA-TRAIN", "total_seconds":4},
                    {"name":"QA GP", "hospital":"roxwood", "citizen_id":"QA-GP", "total_seconds":3},
                    {"name":"QA Dr Umum", "hospital":"roxwood", "citizen_id":"QA-DR", "total_seconds":2},
                    {"name":"QA Nonmedical", "hospital":"roxwood", "citizen_id":"QA-NON", "total_seconds":1},
                    {"name":"QA External Nurse", "hospital":"roxwood", "role_name":"perawat", "total_seconds":1},
                    {"name":"QA External Training", "hospital":"roxwood", "role_name":"training", "total_seconds":1}
                ]
            }),
        )
        .prevent_stray_requests();
    let report = duty_hours::fetch_with_key("synthetic-key", "custom_range", "2026-12-01", "2026-12-05").await?;
    assert_eq!(report.rows.len(), 4);
    for (row, id) in report.rows.iter().take(3).zip(ids.iter()) {
        assert_eq!(row.registered_staff.as_ref().unwrap().id, *id);
    }
    assert_eq!(report.rows[3].name.as_deref(), Some("QA External Nurse"));
    Ok(())
}

#[laravel::test]
async fn legacy_attendance_export_restricts_access_and_validates_dates(app: Application) -> laravel::Result<()> {
    let staff = create!(UserRh {
        full_name: "QA Export Roxwood",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood",
    })
    .await?;
    let other = create!(UserRh {
        full_name: "QA Export Other",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta",
    })
    .await?;
    app.get("/dashboard/laporan_absensi_export.php?type=custom&start=invalid&end=2026-12-07")
        .acting_as(&staff)
        .await
        .assert_status(400);
    app.get("/dashboard/laporan_absensi_export.php?type=custom&start=2026-12-08&end=2026-12-07")
        .acting_as(&staff)
        .await
        .assert_status(400);
    app.get("/dashboard/laporan_absensi_export.php?type=monthly")
        .acting_as(&other)
        .await
        .assert_status(403);
    Ok(())
}

#[laravel::test]
async fn completed_sessions_display_recorded_duration_in_both_views(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "QA Duration Roxwood",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood",
    })
    .await?;
    let id = user.id as i32;
    db::query!(
        r#"INSERT INTO user_farmasi_sessions
        (user_id,medic_name,session_start,session_end,duration_seconds)
        SELECT {id},'QA Duration Roxwood', day + INTERVAL '1 hour', day + INTERVAL '2 hours',123
        FROM (SELECT (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date AS day) d"#
    )
    .statement()
    .await?;
    db::query!(
        r#"INSERT INTO ems2_work_session_snapshots
        (source_id,source_user_id,local_user_id,unit_code,medic_name,session_start,session_end,duration_seconds)
        SELECT 900123,{id},{id},'roxwood','QA Duration Roxwood',
          day + INTERVAL '1 hour',day + INTERVAL '2 hours',123
        FROM (SELECT (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date AS day) d"#
    )
    .statement()
    .await?;
    for view in ["local", "source"] {
        app.get(&format!("/dashboard/web-work-hours?view={view}"))
            .acting_as(&user)
            .await
            .assert_ok()
            .assert_inertia()
            .equals("work_summary.today_sessions.0.seconds", 123);
    }
    Ok(())
}

#[laravel::test]
async fn combined_work_history_includes_runtime_sessions_without_repeating_imported_rows(
    app: Application,
) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "QA Source Roxwood",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood",
    })
    .await?;
    let id = user.id as i32;
    db::query!(
        r#"INSERT INTO ems2_work_session_snapshots
        (source_id,source_user_id,local_user_id,unit_code,medic_name,session_start,session_end,duration_seconds)
        VALUES (900001,{id},{id},'roxwood','QA Source Roxwood','2026-11-30 23:00','2026-12-01 01:00',7200),
               (900002,900002,NULL,'alta','QA Other Unit','2026-12-01 01:00','2026-12-01 02:00',3600)"#
    )
    .statement()
    .await?;
    db::query!(
        r#"INSERT INTO user_farmasi_sessions
        (user_id,medic_name,session_start,session_end,duration_seconds,runtime_created)
        VALUES ({id},'QA Source Roxwood','2026-12-01 02:00','2026-12-01 02:30',1800,TRUE),
               ({id},'QA Source Roxwood','2026-12-01 03:00','2026-12-01 03:15',900,FALSE),
               ({id},'QA Source Roxwood','2026-11-30 23:00','2026-12-01 01:00',7200,FALSE)"#
    )
    .statement()
    .await?;
    app.get("/dashboard/web-work-hours?view=source&range=custom&start=2026-11-30&end=2026-12-01")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("source", true)
        .equals("rows.0.id", id)
        .equals("rows.0.seconds", 9900)
        .equals("rows.1.id", -900002)
        .equals("work_summary.period_seconds", 9900)
        .equals("work_summary.needs_review", false);
    db::query!("UPDATE user_farmasi_sessions SET duration_seconds=7000 WHERE user_id={id} AND session_start=TIMESTAMP '2026-11-30 23:00'")
        .statement().await?;
    app.get("/dashboard/web-work-hours?view=source&range=custom&start=2026-11-30&end=2026-12-01")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("work_summary.needs_review", true)
        .equals("work_summary.period_seconds", 9900);
    app.get("/dashboard/web-work-hours?view=local&range=custom&start=2026-11-30&end=2026-12-01")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("source", false);
    Ok(())
}

#[laravel::test]
async fn attendance_leaderboard_uses_session_start_and_recorded_duration(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "QA Attendance Roxwood",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood",
    })
    .await?;
    let other = create!(UserRh {
        full_name: "QA Attendance Alta",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta",
    })
    .await?;
    let id = user.id as i32;
    let other_id = other.id as i32;
    db::query!(
        r#"INSERT INTO user_farmasi_sessions (user_id,medic_name,session_start,session_end,duration_seconds)
        VALUES ({id},'QA Attendance Roxwood','2026-11-30 23:00','2026-12-01 01:00',7200),
               ({other_id},'QA Attendance Alta','2026-12-01 02:00','2026-12-01 03:00',3600)"#
    )
    .statement()
    .await?;
    app.get("/dashboard/web-work-hours?view=local&range=custom&start=2026-12-01&end=2026-12-01")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("start", "2026-12-01")
        .equals("end", "2026-12-01")
        .equals("rows.0.seconds", 3600)
        .equals("rows.0.id", other_id)
        .equals("work_summary.period_seconds", 0);
    app.get("/dashboard/web-work-hours?view=local&range=custom&start=2026-11-30&end=2026-12-06")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("start", "2026-11-30")
        .equals("end", "2026-12-06")
        .equals("rows.0.seconds", 7200);
    app.get("/dashboard/web-work-hours?view=local&range=custom&start=2026-12-01&end=2026-12-31")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("start", "2026-12-01")
        .equals("end", "2026-12-31")
        .equals("rows.0.seconds", 3600);
    app.get("/dashboard/attendance-report")
        .acting_as(&other)
        .await
        .assert_status(403);
    Ok(())
}

#[laravel::test]
async fn duty_hours_matches_medical_staff_and_rejects_conflicting_identities(_app: Application) -> laravel::Result<()> {
    use app::integrations::duty_hours;
    use laravel::http::client;
    let user = create!(UserRh {
        full_name: "QA Duty Doctor",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood",
        citizen_id: "QA123456",
    })
    .await?;
    let id = user.id as i32;
    db::query!("UPDATE user_rh SET position='general_practitioner' WHERE id={id}")
        .statement()
        .await?;
    let alta = create!(UserRh {
        full_name: "QA Alta Duty",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta",
        citizen_id: "ALTATIME",
    })
    .await?;
    db::query!("UPDATE user_rh SET position='paramedic' WHERE id={alta.id}")
        .statement()
        .await?;
    let http = client::fake()
        .with("*duty-hours*page=2*", json!({
            "success": true, "pagination": {"has_next": false},
            "data": [{"name":"Other Unit","hospital":"alta","citizen_id":"QA123456","role_name":"general_practitioner","total_seconds":7200},
                {"name":"QA Alta Duty","hospital":"alta","citizen_id":"OTHER","user_id":alta.id,"role_name":"paramedic","total_seconds":400},
                {"hospital":"Alta","citizen_id":"ALTATIME","total_seconds":120},
                {"hospital":"alta","citizen_id":"ALTATIME","total_seconds":60},
                {"hospital":"roxwood","citizen_id":"ALTATIME","total_seconds":300}]
        }))
        .with("medicalcenterime.my.id/api/duty-hours*", json!({
            "success": true, "period": "custom_range", "date_range": {"from":"2026-12-01 00:00:00","to":"2026-12-05 23:59:59"},
            "pagination": {"has_next": true},
            "data": [{"name":"Remote Doctor","hospital":"roxwood","citizen_id":"QA123456","role":"general_practitioner","total_seconds":3600,"total_sessions":2}]
        })).prevent_stray_requests();
    let report = duty_hours::fetch_with_key("synthetic-key", "custom_range", "2026-12-01", "2026-12-05").await?;
    assert_eq!(report.rows.len(), 1);
    assert_eq!(report.rows[0].registered_staff.as_ref().unwrap().id, user.id as i64);
    assert_eq!(report.rows[0].total_seconds, 3600);
    let allowed = std::collections::HashSet::from([alta.id as i64, user.id as i64]);
    let result = duty_hours::unit_totals_with_key("test", "alta", "2026-12-01", "2026-12-05", &allowed).await?;
    assert_eq!(result["seconds"], json!({(alta.id.to_string()): 180}));
    assert_eq!(result["duty_hours"][alta.id.to_string()], "0 jam 03 menit");
    let other = std::collections::HashSet::from([user.id as i64]);
    let empty = duty_hours::unit_totals_with_key("test", "alta", "2026-12-01", "2026-12-05", &other).await?;
    assert_eq!(empty["seconds"], json!({}));
    http.assert_sent_count(6)
        .assert_sent(|request| request.header("X-API-Key") == Some("synthetic-key"));
    Ok(())
}

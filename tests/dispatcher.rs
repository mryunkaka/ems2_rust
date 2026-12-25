use app::models::UserRh;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn dispatcher_keeps_active_tasks_and_orders_limited_history_by_clear_time(
    app: Application,
) -> laravel::Result<()> {
    use laravel::db;
    let user = create!(UserRh {
        full_name: "Dispatcher History QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let id = user.id as i32;
    db::query!(
        "INSERT INTO dispatcher_assignments
        (assignment_code,status_code,unit_code,status,started_at,cleared_at,created_by)
        SELECT 'QA-HISTORY-' || n,'bantu_igd','roxwood','cleared',
        (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date + n * interval '1 second',
        (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date + (1000-n) * interval '1 second',{id}
        FROM generate_series(1,301) n"
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO dispatcher_assignments
        (assignment_code,status_code,unit_code,status,started_at,created_by)
        VALUES ('QA-ACTIVE','respon_lapangan','roxwood','active',
        (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')-interval '10 days',{id})"
    )
    .statement()
    .await?;
    app.get("/dashboard/dispatcher?range=today")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("active.0.code", "QA-ACTIVE")
        .equals("active.0.status", "Respon Lapangan")
        .equals("history.0.code", "QA-HISTORY-1")
        .equals("history.0.status", "Bantu IGD")
        .equals("history.299.code", "QA-HISTORY-300");
    Ok(())
}

#[laravel::test]
async fn dispatcher_supervisor_controls_roster_and_assignments(app: Application) -> laravel::Result<()> {
    let supervisor = create!(UserRh {
        full_name: "Dispatch QA Supervisor",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let medic = create!(UserRh {
        full_name: "Dispatch QA Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    laravel::db::query!("UPDATE user_rh SET position='paramedic',division='Medis' WHERE id={medic.id}")
        .statement()
        .await?;
    let base = "/dashboard/dispatcher";
    app.get(base).await.assert_redirect_to("/login");
    app.get(base)
        .acting_as(&supervisor)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dispatcher");
    app.post("/dashboard/dispatcher/supervisor")
        .acting_as(&medic)
        .await
        .assert_forbidden();
    app.post("/dashboard/dispatcher/roster")
        .acting_as(&medic)
        .json(json!({"action":"add","medic":medic.id}))
        .await
        .assert_forbidden();
    app.post("/dashboard/dispatcher/supervisor")
        .acting_as(&supervisor)
        .await
        .assert_redirect();
    app.post("/dashboard/dispatcher/roster")
        .acting_as(&supervisor)
        .json(json!({"action":"add","medic":medic.id}))
        .await
        .assert_redirect();
    app.post("/dashboard/dispatcher/assign")
        .acting_as(&supervisor)
        .json(json!({"status":"standby","medic":medic.id}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "dispatcher_assignments",
        json!({"status":"active","status_code":"standby_resepsionis"}),
    )
    .await;
    let row =
        laravel::db::query!("SELECT id,assignment_code FROM dispatcher_assignments WHERE created_by={supervisor.id}")
            .select_one()
            .await?
            .unwrap();
    let id: i32 = row.try_get("id")?;
    let code: String = row.try_get("assignment_code")?;
    assert!(
        regex::Regex::new(r"^DSP-\d{8}-\d{6}-[0-9A-F]{4}$")
            .unwrap()
            .is_match(&code)
    );
    app.assert_database_has(
        "dispatcher_assignment_members",
        json!({"assignment_id":id,"medic_user_id":medic.id,"medic_jabatan_snapshot":"Paramedic"}),
    )
    .await;
    app.assert_database_has(
        "user_inbox",
        json!({"user_id":medic.id,"title":"Tugas Dispatcher","message":"Status dispatcher Anda diubah menjadi \"Standby Resepsionis\""}),
    )
    .await;
    app.post("/dashboard/dispatcher/clear")
        .acting_as(&supervisor)
        .json(json!({"id":id}))
        .await
        .assert_redirect();
    app.assert_database_has("dispatcher_assignments", json!({"id":id,"status":"cleared"}))
        .await;
    app.post("/dashboard/dispatcher/generate")
        .acting_as(&supervisor)
        .await
        .assert_redirect();
    app.get(&format!("/dashboard/dispatcher-monitoring?medic={}", medic.id))
        .acting_as(&supervisor)
        .await
        .assert_ok()
        .assert_inertia()
        .component("DispatcherMonitoring");
    Ok(())
}

#[laravel::test]
async fn dispatcher_assigns_and_clears_a_team_atomically(app: Application) -> laravel::Result<()> {
    let supervisor = create!(UserRh {
        full_name: "Dispatch Team Supervisor",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let first = create!(UserRh {
        full_name: "Dispatch Team First",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let second = create!(UserRh {
        full_name: "Dispatch Team Second",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    laravel::db::query!(
        "UPDATE user_rh SET position='paramedic',division='Medis' WHERE id IN ({first.id},{second.id})"
    )
    .statement()
    .await?;
    let base = "/dashboard/dispatcher";
    app.post(&format!("{base}/supervisor"))
        .acting_as(&supervisor)
        .await
        .assert_redirect();
    for medic in [&first, &second] {
        app.post(&format!("{base}/roster"))
            .acting_as(&supervisor)
            .json(json!({"action":"add","medic":medic.id}))
            .await
            .assert_redirect();
    }
    app.post(&format!("{base}/assign"))
        .acting_as(&supervisor)
        .json(json!({"status":"field","medics":[first.id,second.id],"location":"IGD","coordinate":"100,200"}))
        .await
        .assert_redirect();
    let row = laravel::db::query!("SELECT id FROM dispatcher_assignments WHERE created_by={supervisor.id}")
        .select_one()
        .await?
        .unwrap();
    let id: i32 = row.try_get("id")?;
    for medic in [&first, &second] {
        app.assert_database_has(
            "dispatcher_assignment_members",
            json!({"assignment_id":id,"medic_user_id":medic.id}),
        )
        .await;
    }
    app.post(&format!("{base}/assign"))
        .acting_as(&supervisor)
        .json(json!({"status":"standby","medics":[first.id,second.id]}))
        .await
        .assert_redirect();
    app.assert_database_has("dispatcher_assignments", json!({"id":id,"status":"cleared"}))
        .await;
    let new_id = laravel::db::query!(
        "SELECT id FROM dispatcher_assignments WHERE created_by={supervisor.id} AND status='active'"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i32>("id")?;
    app.post(&format!("{base}/clear"))
        .acting_as(&supervisor)
        .json(json!({"id":new_id}))
        .await
        .assert_redirect();
    app.get(&format!("{base}?range=last7"))
        .acting_as(&supervisor)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dispatcher");
    app.assert_database_has("dispatcher_assignments", json!({"id":id,"status":"cleared"}))
        .await;
    Ok(())
}

#[laravel::test]
async fn dispatcher_generate_rotates_teams_and_preserves_manual_status(app: Application) -> laravel::Result<()> {
    use laravel::db;
    let supervisor = create!(UserRh {
        full_name: "Generate QA Supervisor",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "alta"
    })
    .await?;
    let base = "/dashboard/dispatcher";
    app.post(&format!("{base}/supervisor"))
        .acting_as(&supervisor)
        .await
        .assert_redirect();
    let mut ids = Vec::new();
    for n in 0..8 {
        let name = format!("Generate QA Medic {n}");
        let medic = create!(UserRh {
            full_name: name,
            password: "qa-pin",
            is_active: 1,
            is_verified: 1,
            role: "Staff",
            unit_code: "alta"
        })
        .await?;
        let position = match n {
            0..=3 => "training",
            4 => "Co. Asst",
            5 => "Dokter Umum",
            6 => "Dokter Spesialis",
            _ => "paramedic",
        };
        db::query!("UPDATE user_rh SET position={position},division='Medis' WHERE id={medic.id}")
            .statement()
            .await?;
        app.post(&format!("{base}/roster"))
            .acting_as(&supervisor)
            .json(json!({"action":"add","medic":medic.id}))
            .await
            .assert_redirect();
        ids.push(medic.id as i32);
    }
    app.post(&format!("{base}/assign"))
        .acting_as(&supervisor)
        .json(json!({"status":"off_duty","medic":ids[0]}))
        .await
        .assert_redirect();
    let pharmacy = ids[1];
    db::query!("INSERT INTO user_farmasi_status (user_id,status,last_activity_at) VALUES ({pharmacy},'online',CURRENT_TIMESTAMP)")
        .statement()
        .await?;
    app.post(&format!("{base}/generate"))
        .acting_as(&supervisor)
        .await
        .assert_redirect();
    let rows = db::query!("SELECT status_code,count(*) AS total FROM dispatcher_assignments WHERE unit_code='alta' AND status='active' GROUP BY status_code")
        .select().await?;
    let counts: std::collections::HashMap<String, i64> = rows
        .into_iter()
        .map(|r| -> laravel::Result<_> { Ok((r.try_get("status_code")?, r.try_get("total")?)) })
        .collect::<laravel::Result<_>>()?;
    assert_eq!(counts.get("off_duty"), Some(&1));
    assert_eq!(counts.get("standby_resepsionis"), Some(&1));
    assert_eq!(counts.get("bantu_igd"), Some(&1));
    assert_eq!(counts.get("respon_lapangan"), Some(&4));
    let excluded = db::query!("SELECT m.id FROM dispatcher_assignment_members m JOIN dispatcher_assignments a ON a.id=m.assignment_id WHERE m.medic_user_id={pharmacy} AND a.status='active'")
        .select().await?;
    assert!(excluded.is_empty());
    app.post(&format!("{base}/generate"))
        .acting_as(&supervisor)
        .await
        .assert_redirect();
    app.assert_database_has(
        "dispatcher_assignments",
        json!({"unit_code":"alta","status":"cleared","status_code":"respon_lapangan"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn dispatcher_supervisors_and_unit_scope_follow_account_permissions(app: Application) -> laravel::Result<()> {
    use laravel::db;
    let first = create!(UserRh {
        full_name: "Scoped Dispatcher Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let second = create!(UserRh {
        full_name: "Second Dispatcher Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff Manager",
        unit_code: "roxwood"
    })
    .await?;
    let id = first.id as i32;
    db::query!("UPDATE user_rh SET can_view_all_units=1 WHERE id={id}")
        .statement()
        .await?;
    for manager in [&first, &second] {
        app.post("/dashboard/dispatcher/supervisor")
            .acting_as(manager)
            .await
            .assert_redirect();
    }
    app.get("/dashboard/dispatcher?unit=roxwood")
        .acting_as(&first)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("is_supervisor", true)
        .equals("can_manage", true);
    app.get("/dashboard/dispatcher?unit=alta")
        .acting_as(&first)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit", "alta")
        .equals("can_choose_unit", true)
        .equals("is_supervisor", false);
    app.get("/dashboard/dispatcher?unit=alta")
        .acting_as(&second)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit", "roxwood")
        .equals("can_choose_unit", false)
        .equals("is_supervisor", true);
    app.post("/dashboard/dispatcher/supervisor?unit=alta")
        .acting_as(&first)
        .await
        .assert_redirect();
    app.get("/dashboard/dispatcher-monitoring?unit=alta")
        .acting_as(&first)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unit", "alta");
    app.post("/dashboard/dispatcher/supervisor?unit=roxwood")
        .acting_as(&first)
        .await
        .assert_redirect();
    app.get("/dashboard/dispatcher?unit=roxwood")
        .acting_as(&second)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("is_supervisor", true);
    Ok(())
}

#[laravel::test]
async fn dispatcher_history_deletion_requires_director_and_matching_unit(app: Application) -> laravel::Result<()> {
    use laravel::db;
    let director = create!(UserRh {
        full_name: "Dispatch Delete Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Vice Director",
        unit_code: "alta"
    })
    .await?;
    let manager = create!(UserRh {
        full_name: "Dispatch Delete Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "alta"
    })
    .await?;
    let assignment = db::query!(
        "INSERT INTO dispatcher_assignments
        (assignment_code,status_code,unit_code,status,created_by)
        VALUES ('QA-DELETE','bantu_igd','alta','cleared',{director.id}) RETURNING id"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i32>("id")?;
    let path = format!("/dashboard/dispatcher/{assignment}/delete");
    app.post(&path).acting_as(&manager).await.assert_forbidden();
    app.post(&path).acting_as(&director).await.assert_redirect();
    let found = db::query!("SELECT id FROM dispatcher_assignments WHERE id={assignment}")
        .select()
        .await?;
    assert!(found.is_empty());
    Ok(())
}

#[laravel::test]
async fn dispatcher_generate_clears_previous_assignment_for_unassigned_trainee(
    app: Application,
) -> laravel::Result<()> {
    use laravel::db;
    let supervisor = create!(UserRh {
        full_name: "Dispatcher Solo Supervisor",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let trainee = create!(UserRh {
        full_name: "Dispatcher Solo Trainee",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET position='trainee',division='Medis' WHERE id={trainee.id}")
        .statement()
        .await?;
    let base = "/dashboard/dispatcher";
    app.post(&format!("{base}/supervisor"))
        .acting_as(&supervisor)
        .await
        .assert_redirect();
    app.post(&format!("{base}/roster"))
        .acting_as(&supervisor)
        .json(json!({"action":"add","medic":trainee.id}))
        .await
        .assert_redirect();
    app.post(&format!("{base}/assign"))
        .acting_as(&supervisor)
        .json(json!({"status":"standby","medic":trainee.id}))
        .await
        .assert_redirect();
    app.post(&format!("{base}/generate"))
        .acting_as(&supervisor)
        .await
        .assert_redirect();
    let active = db::query!("SELECT a.id FROM dispatcher_assignments a JOIN dispatcher_assignment_members m ON m.assignment_id=a.id WHERE m.medic_user_id={trainee.id} AND a.status='active'")
        .select().await?;
    assert!(active.is_empty());
    app.assert_database_has(
        "dispatcher_assignments",
        json!({"created_by":supervisor.id,"status":"cleared","status_code":"standby_resepsionis"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn dispatcher_generate_explains_empty_and_excluded_rosters(app: Application) -> laravel::Result<()> {
    use laravel::db;
    let supervisor = create!(UserRh {
        full_name: "Dispatcher Diagnostics Supervisor",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "alta"
    })
    .await?;
    let medic = create!(UserRh {
        full_name: "Dispatcher Diagnostics Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    db::query!("UPDATE user_rh SET position='paramedic',division='Medis' WHERE id={medic.id}")
        .statement()
        .await?;
    let base = "/dashboard/dispatcher";
    app.post(&format!("{base}/supervisor"))
        .acting_as(&supervisor)
        .await
        .assert_redirect();
    app.post(&format!("{base}/generate"))
        .acting_as(&supervisor)
        .json(json!({}))
        .await
        .assert_invalid_messages(&[("status", "Roster masih kosong")]);
    app.post(&format!("{base}/roster"))
        .acting_as(&supervisor)
        .json(json!({"action":"add","medic":medic.id}))
        .await
        .assert_redirect();
    db::query!("INSERT INTO user_farmasi_status (user_id,status,last_activity_at) VALUES ({medic.id},'online',CURRENT_TIMESTAMP)")
        .statement().await?;
    app.post(&format!("{base}/generate"))
        .acting_as(&supervisor)
        .json(json!({}))
        .await
        .assert_invalid_messages(&[("status", "semua sedang jaga farmasi")]);
    Ok(())
}

#[laravel::test]
async fn legacy_dispatcher_actions_preserve_permissions_and_team_workflow(app: Application) -> laravel::Result<()> {
    use laravel::db;
    let manager = create!(UserRh {
        full_name: "Legacy Dispatcher Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let medic = create!(UserRh {
        full_name: "Legacy Dispatcher Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET position='paramedic',division='Medis' WHERE id={medic.id}")
        .statement()
        .await?;
    let route = "/dashboard/dispatcher_action.php";
    app.post(route)
        .acting_as(&medic)
        .form([("action", "toggle_supervisor")])
        .await
        .assert_forbidden();
    app.post(route)
        .acting_as(&manager)
        .form([("action", "toggle_supervisor")])
        .await
        .assert_redirect();
    let medic_id = medic.id.to_string();
    app.post(route)
        .acting_as(&manager)
        .form([("action", "add_roster_member"), ("medic_ids", medic_id.as_str())])
        .await
        .assert_redirect();
    app.post(route)
        .acting_as(&manager)
        .form([
            ("action", "create_assignment"),
            ("medic_ids", medic_id.as_str()),
            ("status_code", "bantu_igd"),
            ("location_name", "IGD"),
            ("koordinasi_note", "QA"),
        ])
        .await
        .assert_redirect();
    let id: i32 =
        db::query!("SELECT id FROM dispatcher_assignments WHERE created_by={manager.id} AND status_code='bantu_igd'")
            .select_one()
            .await?
            .unwrap()
            .try_get("id")?;
    let assignment = id.to_string();
    app.post(route)
        .acting_as(&manager)
        .form([("action", "clear_assignment"), ("assignment_id", assignment.as_str())])
        .await
        .assert_redirect();
    app.assert_database_has("dispatcher_assignments", json!({"id":id,"status":"cleared"}))
        .await;
    app.post(route)
        .acting_as(&manager)
        .form([("action", "remove_roster_member"), ("medic_id", medic_id.as_str())])
        .await
        .assert_redirect();
    app.post(route)
        .acting_as(&manager)
        .form([("action", "delete_assignment"), ("assignment_id", assignment.as_str())])
        .await
        .assert_forbidden();
    Ok(())
}

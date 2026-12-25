use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn dispatcher_monitoring_filters_unit_and_dates(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Dispatcher QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/dashboard/dispatcher-monitoring")
        .await
        .assert_redirect_to("/login");
    app.get("/dashboard/dispatcher-monitoring?range=custom&from=2026-12-01&to=2026-12-17")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("DispatcherMonitoring");
    app.get("/dashboard/dispatcher-monitoring?range=custom&from=2026-12-17&to=2026-12-01")
        .acting_as(&user)
        .await
        .assert_redirect();
    Ok(())
}

#[laravel::test]
async fn dispatcher_contribution_score_counts_only_response_duties_in_the_selected_period(
    app: Application,
) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Dispatcher Score QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id = user.id as i32;
    db::query!("UPDATE user_rh SET division='Medis' WHERE id={id}")
        .statement()
        .await?;
    for (code, status, date) in [
        ("QA-FIELD", "field", "2026-12-10"),
        ("QA-IGD", "bantu_igd", "2026-12-10"),
        ("QA-MEETING", "meeting", "2026-12-10"),
        ("QA-REST", "rest", "2026-12-10"),
        ("QA-OUTSIDE", "standby", "2026-12-11"),
    ] {
        let row = db::query!(
            "INSERT INTO dispatcher_assignments (assignment_code,status_code,unit_code,started_at,cleared_at,status,created_by)
             VALUES ({code},{status},'roxwood',{date}::date + time '10:00', {date}::date + time '11:00','cleared',{id}) RETURNING id"
        )
        .select_one()
        .await?
        .or_abort(500)?;
        let assignment: i32 = row.try_get("id")?;
        db::query!(
            "INSERT INTO dispatcher_assignment_members (assignment_id,medic_user_id) VALUES ({assignment},{id})"
        )
        .statement()
        .await?;
    }
    app.get("/dashboard/dispatcher-monitoring?range=custom&from=2026-12-10&to=2026-12-10")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("rows.0.total", 4)
        .equals("rows.0.contribution_score", 50);
    app.get("/dashboard/dispatcher-monitoring?range=month1")
        .acting_as(&user)
        .await
        .assert_ok();
    Ok(())
}

#[laravel::test]
async fn dispatcher_monitoring_uses_start_date_and_full_duration(app: Application) -> laravel::Result<()> {
    let medic = create!(UserRh {
        full_name: "Monitoring Duration QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    let id = medic.id as i32;
    db::query!("UPDATE user_rh SET division='Medis' WHERE id={id}")
        .statement()
        .await?;
    let assignment = db::query!("INSERT INTO dispatcher_assignments
        (assignment_code,status_code,unit_code,started_at,cleared_at,status,created_by,coordinate,location_name,koordinasi_note,note)
        VALUES ('QA-DURATION','respon_lapangan','alta','2026-12-10 23:00','2026-12-11 02:00','cleared',{id},'123,456','IGD','Koordinasi QA','Catatan QA') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    db::query!("INSERT INTO dispatcher_assignment_members (assignment_id,medic_user_id) VALUES ({assignment},{id})")
        .statement()
        .await?;
    app.get(&format!(
        "/dashboard/dispatcher-monitoring?range=custom&from=2026-12-10&to=2026-12-10&medic={id}"
    ))
    .acting_as(&medic)
    .await
    .assert_ok()
    .assert_inertia()
    .equals("rows.0.total", 1)
    .equals("rows.0.seconds", 10800)
    .equals("history.0.status", "Respon Lapangan")
    .equals("history.0.start", "10 Dec 2026 23:00")
    .equals("history.0.end", "11 Dec 2026 02:00")
    .equals("history.0.coordinate", "123,456")
    .equals("history.0.coordination", "Koordinasi QA");
    app.get("/dashboard/dispatcher-monitoring?range=week1")
        .acting_as(&medic)
        .await
        .assert_ok();
    Ok(())
}

#[laravel::test]
async fn dispatcher_monitoring_counts_only_named_other_statuses(app: Application) -> laravel::Result<()> {
    let medic = create!(UserRh {
        full_name: "Monitoring Other QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id = medic.id as i32;
    db::query!("UPDATE user_rh SET division='Medis' WHERE id={id}")
        .statement()
        .await?;
    for (code, status) in [("QA-CUSTOM", "lainnya"), ("QA-UNKNOWN", "unknown")] {
        let assignment = db::query!(
            "INSERT INTO dispatcher_assignments
            (assignment_code,status_code,status_label_custom,unit_code,started_at,status,created_by)
            VALUES ({code},{status},'Koordinasi','roxwood','2026-12-10 10:00','cleared',{id}) RETURNING id"
        )
        .select_one()
        .await?
        .unwrap()
        .try_get::<i32>("id")?;
        db::query!(
            "INSERT INTO dispatcher_assignment_members (assignment_id,medic_user_id) VALUES ({assignment},{id})"
        )
        .statement()
        .await?;
    }
    app.get(&format!(
        "/dashboard/dispatcher-monitoring?range=custom&from=2026-12-10&to=2026-12-10&medic={id}"
    ))
    .acting_as(&medic)
    .await
    .assert_ok()
    .assert_inertia()
    .equals("rows.0.total", 2)
    .equals("rows.0.other", 1)
    .equals("history.1.status", "Koordinasi");
    Ok(())
}

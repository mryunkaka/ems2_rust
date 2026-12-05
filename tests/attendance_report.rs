use laravel::hash::PasswordHash;
use laravel::testing::prelude::*;

fn user(id: i64, unit: &str, position: &str, all_units: bool) -> app::models::User {
    app::models::User {
        id,
        full_name: format!("Synthetic Attendance User {id}"),
        pin: PasswordHash::from("synthetic-hash"),
        role: "Staff".to_owned(),
        division: Some("Medis".to_owned()),
        unit_code: Some(unit.to_owned()),
        can_view_all_units: Some(all_units),
        position: Some(position.to_owned()),
        is_verified: true,
        is_active: true,
        remember_token: None,
    }
}

#[laravel::test]
async fn attendance_report_requires_login_and_denies_trainee_or_other_units(app: Application) {
    app.get("/medical-center/attendance")
        .await
        .assert_redirect_contains("/login");

    let trainee = user(71, "roxwood", "Trainee", false);
    app.get("/medical-center/attendance")
        .acting_as(&trainee)
        .await
        .assert_forbidden();
    app.get("/api/ui/attendance-report?type=custom&start=2026-12-05&end=2026-12-04")
        .acting_as(&trainee)
        .await
        .assert_status(403);

    let alta = user(72, "alta", "Paramedic", false);
    app.get("/medical-center/attendance")
        .acting_as(&alta)
        .await
        .assert_redirect_to("/dashboard");
    app.get("/api/ui/attendance-report?type=custom&start=2026-12-05&end=2026-12-04")
        .acting_as(&alta)
        .await
        .assert_status(403);

    let roxwood = user(74, "roxwood", "Paramedic", false);
    let dashboard = app
        .get("/api/ui/dashboard")
        .acting_as(&roxwood)
        .await
        .assert_ok()
        .json();
    assert_eq!(dashboard["canViewAttendanceReport"], true);
    let trainee_dashboard = app
        .get("/api/ui/dashboard")
        .acting_as(&trainee)
        .await
        .assert_ok()
        .json();
    assert_eq!(trainee_dashboard["canViewAttendanceReport"], false);
    let alta_dashboard = app.get("/api/ui/dashboard").acting_as(&alta).await.assert_ok().json();
    assert_eq!(alta_dashboard["canViewAttendanceReport"], false);
}

#[laravel::test]
async fn attendance_report_rejects_inverted_range_on_clean_and_legacy_routes(app: Application) {
    let medic = user(73, "roxwood", "Paramedic", false);
    app.get("/api/ui/attendance-report?type=custom&start=2026-12-05&end=2026-12-04")
        .acting_as(&medic)
        .await
        .assert_status(400);
    app.get("/dashboard/laporan_absensi_export.php?type=custom&start=2026-12-05&end=2026-12-04")
        .acting_as(&medic)
        .await
        .assert_status(400);
    app.get("/medical-center/attendance.xlsx?type=custom&start=2026-12-01&end=2026-12-05")
        .await
        .assert_redirect_contains("/login");
}

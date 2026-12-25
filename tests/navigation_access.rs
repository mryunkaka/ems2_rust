use app::models::UserRh;
use laravel::db;
mod support;

#[laravel::test]
async fn forensic_navigation_follows_granular_grants_and_revocation(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Navigation QA Forensic Grant",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Medis',position='doctor' WHERE id={user.id}")
        .statement()
        .await?;
    db::query!("INSERT INTO forensic_private_access_grants (medic_user_id,can_view_private_patients,can_view_visum_results,can_view_archive) VALUES ({user.id},1,1,1)")
        .statement()
        .await?;
    app.get("/dashboard")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .satisfies::<Vec<String>>("navigation_access.hidden", |hidden| {
            [
                "forensic-medical",
                "forensic-patients",
                "forensic-visum",
                "forensic-archive",
                "forensic-medics",
            ]
            .iter()
            .all(|id| hidden.iter().any(|item| item == id))
        });
    db::query!("UPDATE forensic_private_access_grants SET patients_create=1,visum_view_own=1,archive_delete=1,can_view_forensic_medics=1,can_view_own=1 WHERE medic_user_id={user.id}")
        .statement()
        .await?;
    app.get("/dashboard")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .satisfies::<Vec<String>>("navigation_access.hidden", |hidden| {
            [
                "forensic-medical",
                "forensic-patients",
                "forensic-visum",
                "forensic-archive",
                "forensic-medics",
            ]
            .iter()
            .all(|id| !hidden.iter().any(|item| item == id))
        });
    db::query!("DELETE FROM forensic_private_access_grants WHERE medic_user_id={user.id}")
        .statement()
        .await?;
    app.get("/dashboard")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .contains("navigation_access.hidden", "forensic-patients")
        .contains("navigation_access.hidden", "forensic-visum")
        .contains("navigation_access.hidden", "forensic-archive");
    Ok(())
}

#[laravel::test]
async fn medical_navigation_tracks_remaining_disciplinary_points(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Navigation QA Points",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Medis',position='doctor' WHERE id={user.id}")
        .statement()
        .await?;
    app.get("/dashboard")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .contains("navigation_access.hidden", "reduction-requests");
    db::query!("INSERT INTO disciplinary_cases (case_code,subject_user_id,case_name,case_date,total_points,created_by) VALUES ('QA-NAV-POINTS',{user.id},'QA points',CURRENT_DATE,5,{user.id})")
        .statement()
        .await?;
    app.get("/dashboard")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .satisfies::<Vec<String>>("navigation_access.hidden", |hidden| {
            !hidden.iter().any(|id| id == "reduction-requests")
        });
    db::query!("INSERT INTO disciplinary_point_reductions (subject_user_id,reduction_type,reduction_points,activity_date,created_by) VALUES ({user.id},'QA',5,CURRENT_DATE,{user.id})")
        .statement()
        .await?;
    app.get("/dashboard")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .contains("navigation_access.hidden", "reduction-requests");
    Ok(())
}

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn legacy_trainees_without_division_use_medical_navigation(app: Application) -> laravel::Result<()> {
    for (index, position) in ["trainee", "training"].into_iter().enumerate() {
        let name = format!("Navigation Legacy Trainee QA {index}");
        let user = create!(UserRh {
            full_name: name,
            password: "qa-pin",
            is_active: 1,
            is_verified: 1,
            role: "Staff",
            unit_code: "roxwood"
        })
        .await?;
        db::query!("UPDATE user_rh SET division=NULL,position={position} WHERE id={user.id}")
            .statement()
            .await?;
        let case_code = format!("QA-NAV-TRAINEE-{index}");
        db::query!("INSERT INTO disciplinary_cases (case_code,subject_user_id,case_name,case_date,total_points,created_by) VALUES ({case_code},{user.id},'QA points',CURRENT_DATE,5,{user.id})")
            .statement()
            .await?;
        app.get("/dashboard")
            .acting_as(&user)
            .await
            .assert_ok()
            .assert_inertia()
            .satisfies::<Vec<String>>("navigation_access.hidden", |hidden| {
                !hidden.iter().any(|id| id == "reduction-requests") && hidden.iter().any(|id| id == "pharmacy-summary")
            });
        db::query!("UPDATE user_rh SET division='General Affair' WHERE id={user.id}")
            .statement()
            .await?;
        app.get("/dashboard")
            .acting_as(&user)
            .await
            .assert_ok()
            .assert_inertia()
            .contains("navigation_access.hidden", "reduction-requests");
    }
    Ok(())
}

#[laravel::test]
async fn navigation_uses_current_unit_and_cross_unit_permission(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Navigation QA Unit",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Medis',position='doctor',unit_code='Rumah Sakit Alta',can_view_all_units=0 WHERE id={user.id}")
        .statement()
        .await?;
    app.get("/dashboard")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .contains("navigation_access.hidden", "medical-records");
    db::query!("UPDATE user_rh SET can_view_all_units=1 WHERE id={user.id}")
        .statement()
        .await?;
    app.get("/dashboard")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .satisfies::<Vec<String>>("navigation_access.hidden", |hidden| {
            !hidden.iter().any(|id| id == "medical-records")
        });
    Ok(())
}

#[laravel::test]
async fn event_navigation_tracks_active_events(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Navigation QA Event",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Medis',position='doctor' WHERE id={user.id}")
        .statement()
        .await?;
    db::query!("INSERT INTO events (nama_event,tanggal_event,is_active) VALUES ('Navigation QA Event',CURRENT_DATE,1)")
        .statement()
        .await?;
    app.get("/dashboard")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .satisfies::<Vec<String>>("navigation_access.hidden", |hidden| {
            !hidden.iter().any(|id| id == "event-registration")
        });
    db::query!("UPDATE events SET is_active=0 WHERE nama_event='Navigation QA Event'")
        .statement()
        .await?;
    app.get("/dashboard")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .contains("navigation_access.hidden", "event-registration");
    Ok(())
}

#[laravel::test]
async fn alta_navigation_preserves_compact_and_restored_menus(app: Application) -> laravel::Result<()> {
    for (name, role, division, position) in [
        ("Alta Navigation Medical", "Staff", "Medis", "doctor"),
        ("Alta Navigation Executive", "Staff", "Executive", "doctor"),
        ("Alta Navigation Manager", "Head Manager", "General Affair", "trainee"),
    ] {
        let user = create!(UserRh {
            full_name: name,
            password: "qa-pin",
            is_active: 1,
            is_verified: 1,
            role: role,
            unit_code: "alta"
        })
        .await?;
        db::query!("UPDATE user_rh SET division={division},position={position} WHERE id={user.id}")
            .statement()
            .await?;
        app.get("/dashboard")
            .acting_as(&user)
            .await
            .assert_ok()
            .assert_inertia()
            .satisfies::<Vec<String>>("navigation_access.hidden", |hidden| {
                let has = |id: &str| hidden.iter().any(|item| item == id);
                !has("letter-registry")
                    && !has("secretary-files")
                    && has("cooperation-settings")
                    && has("disciplinary-cases")
                    && (role == "Staff") == has("pharmacy-billing-audit")
                    && has("user-management")
                    && (position == "trainee" || (role == "Staff" && division == "Medis")) == has("salaries")
            });
    }
    Ok(())
}

#[laravel::test]
async fn navigation_respects_division_trainee_and_programmer(app: Application) -> laravel::Result<()> {
    let staff = create!(UserRh {
        full_name: "Navigation QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Medis',position='trainee' WHERE id={staff.id}")
        .statement()
        .await?;
    app.get("/dashboard")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .contains("navigation_access.hidden", "pharmacy-summary")
        .contains("navigation_access.hidden", "medical-documents")
        .contains("navigation_access.hidden", "document-management")
        .contains("navigation_access.hidden", "announcements")
        .contains("navigation_access.hidden", "database-tools")
        .contains("navigation_access.hidden", "specialist-medics");
    app.get("/dashboard/documents")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .satisfies::<bool>("can_manage", |value| !value);
    app.get("/dashboard/document-management")
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    let programmer = create!(UserRh {
        full_name: "Programmer Roxwood",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Executive',position='doctor' WHERE id={programmer.id}")
        .statement()
        .await?;
    app.get("/dashboard")
        .acting_as(&programmer)
        .await
        .assert_ok()
        .assert_inertia()
        .contains("navigation_access.hidden", "reduction-requests");
    let director = create!(UserRh {
        full_name: "Navigation QA Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/dashboard/ai-settings")
        .acting_as(&director)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get("/dashboard/database-tools")
        .acting_as(&director)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get("/dashboard/api-controls")
        .acting_as(&director)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn navigation_normalizes_legacy_manager_roles(app: Application) -> laravel::Result<()> {
    for (name, role) in [
        ("Navigation QA Manager", "Manager"),
        ("Navigation QA Staff Manager", "Staff Manager"),
    ] {
        let user = create!(UserRh {
            full_name: name,
            password: "qa-pin",
            is_active: 1,
            is_verified: 1,
            role: role,
            unit_code: "roxwood"
        })
        .await?;
        db::query!("UPDATE user_rh SET division='Forensic' WHERE id={user.id}")
            .statement()
            .await?;
        app.get("/dashboard")
            .acting_as(&user)
            .await
            .assert_ok()
            .assert_inertia()
            .satisfies::<Vec<String>>("navigation_access.hidden", |hidden| {
                !hidden.iter().any(|id| id == "medical-regulations")
                    && (role != "Manager" || !hidden.iter().any(|id| id == "forensic-access"))
            });
        app.get("/dashboard/documents")
            .acting_as(&user)
            .await
            .assert_ok()
            .assert_inertia()
            .satisfies::<bool>("can_manage", |value| value);
    }
    Ok(())
}

use app::models::UserRh;
use laravel::{db, testing::prelude::*};
mod support;
use support::create;

#[laravel::test]
async fn medis_manager_cannot_cross_divisions_through_links_exports_or_writes(app: Application) -> laravel::Result<()> {
    let actor = create!(UserRh {
        full_name: "Medis Division Manager",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Head Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Divisi Medis', position='paramedic' WHERE id={actor.id}")
        .statement()
        .await?;
    for path in [
        "/dashboard/user-management",
        "/dashboard/manage_users.php",
        "/dashboard/manage_users_export.php",
        "/dashboard/user-management/export",
        "/dashboard/user-validations",
        "/dashboard/candidates",
        "/dashboard/disciplinary-cases",
        "/dashboard/leave-monitoring",
        "/dashboard/promotion-reviews",
        "/dashboard/specialist-medics",
        "/dashboard/restaurant-settings",
        "/dashboard/letter-monitoring",
    ] {
        app.get(path).acting_as(&actor).await.assert_redirect_to("/dashboard");
    }
    for path in [
        "/dashboard/user-management",
        "/dashboard/manage_users_action.php",
        "/dashboard/user-validations/1",
        "/dashboard/disciplinary_committee_action.php",
        "/dashboard/promotion-requests/1/decision",
        "/dashboard/candidate-interviews/1/finish",
        "/dashboard/restaurant_settings_action.php",
    ] {
        app.post(path).acting_as(&actor).await.assert_forbidden();
    }
    app.get("/dashboard/setting_akun.php")
        .acting_as(&actor)
        .await
        .assert_redirect_to("/dashboard/account-settings");
    Ok(())
}

#[laravel::test]
async fn division_change_rechecks_current_manager_without_a_new_login(app: Application) -> laravel::Result<()> {
    let actor = create!(UserRh {
        full_name: "Rotating Division Manager",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Probation Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Human Capital',position='paramedic' WHERE id={actor.id}")
        .statement()
        .await?;
    let login = app
        .post("/login")
        .json(json!({"full_name":"Rotating Division Manager","pin":"1234"}))
        .await;
    app.get("/dashboard/manage_users.php")
        .with_cookies_from(&login)
        .await
        .assert_redirect_to("/dashboard/user-management");
    app.get("/dashboard/disciplinary_cases.php")
        .with_cookies_from(&login)
        .await
        .assert_redirect_to("/dashboard/disciplinary-cases");
    db::query!("UPDATE user_rh SET division='Medical Affair' WHERE id={actor.id}")
        .statement()
        .await?;
    app.get("/dashboard/manage_users.php")
        .with_cookies_from(&login)
        .await
        .assert_redirect_to("/dashboard");
    app.get("/dashboard/disciplinary_cases.php")
        .with_cookies_from(&login)
        .await
        .assert_redirect_to("/dashboard");
    app.get("/dashboard/review_pengajuan_jabatan.php")
        .with_cookies_from(&login)
        .await
        .assert_redirect_to("/dashboard/promotion-reviews");
    Ok(())
}

#[laravel::test]
async fn interviewer_only_sees_medical_recruitment_in_the_hr_menu(app: Application) -> laravel::Result<()> {
    let actor = create!(UserRh {
        full_name: "Division Interviewer",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Interviewer & Trainer",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Human Resource',position='paramedic' WHERE id={actor.id}")
        .statement()
        .await?;
    app.get("/dashboard")
        .acting_as(&actor)
        .await
        .assert_ok()
        .assert_inertia()
        .satisfies::<Vec<String>>("navigation_access.hidden", |hidden| {
            !hidden.iter().any(|page| page == "recruitment-candidates")
                && [
                    "assistant-manager-candidates",
                    "user-validations",
                    "user-management",
                    "leave-history",
                ]
                .iter()
                .all(|page| hidden.iter().any(|item| item == page))
        });
    app.get("/dashboard/assistant-manager-candidates")
        .acting_as(&actor)
        .await
        .assert_redirect_to("/dashboard");
    app.post("/dashboard/candidate-interviews/1/decision")
        .acting_as(&actor)
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn alta_user_management_requires_hr_access(app: Application) -> laravel::Result<()> {
    let actor = create!(UserRh {
        full_name: "Alta Role Scope QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Head Manager",
        unit_code: "alta"
    })
    .await?;
    for division in [
        "Human Resource",
        "Medical Affair",
        "General Affair",
        "Medis",
        "Unknown",
        "",
    ] {
        db::query!("UPDATE user_rh SET division={division},position='doctor',can_view_all_units=0 WHERE id={actor.id}")
            .statement()
            .await?;
        for path in ["/dashboard/user-management", "/dashboard/user-validations"] {
            let response = app.get(path).acting_as(&actor).await;
            if division == "Human Resource" {
                response.assert_ok().assert_inertia().equals("unit", "alta");
            } else {
                response.assert_redirect_to("/dashboard");
            }
        }
        let leave = app.get("/dashboard/leave-monitoring").acting_as(&actor).await;
        if division == "Human Resource" {
            leave.assert_ok();
        } else {
            leave.assert_redirect_to("/dashboard");
        }
    }
    Ok(())
}

#[laravel::test]
async fn committee_access_follows_division_even_for_non_managers(app: Application) -> laravel::Result<()> {
    let staff = create!(UserRh in "Disciplinary Committee" {
        full_name: "QA Committee Access",
        password: "1234",
        role: "Staff",
        is_active: 1,
        is_verified: 1,
        unit_code: "roxwood"
    })
    .await?;
    let pages = [
        "/dashboard/disciplinary-cases",
        "/dashboard/disciplinary-indications",
        "/dashboard/warning-letters",
    ];
    for page in pages {
        app.get(page).acting_as(&staff).await.assert_ok();
    }
    db::query!("UPDATE user_rh SET division='Medis' WHERE id={staff.id}")
        .statement()
        .await?;
    for page in pages {
        app.get(page).acting_as(&staff).await.assert_redirect_to("/dashboard");
        app.post(page).acting_as(&staff).await.assert_forbidden();
    }
    Ok(())
}

#[laravel::test]
async fn trainer_permissions_follow_unit_and_division(app: Application) -> laravel::Result<()> {
    let actor = create!(UserRh in "General Affair" {
        full_name: "QA Trainer Access",
        password: "1234",
        role: "Interviewer & Trainer",
        is_active: 1,
        is_verified: 1,
        unit_code: "roxwood"
    })
    .await?;
    for page in ["consumer-blacklist", "events", "restaurant-settings"] {
        app.get(&format!("/dashboard/{page}"))
            .acting_as(&actor)
            .await
            .assert_ok();
    }
    for path in [
        "/dashboard/user-management",
        "/dashboard/manage_users.php",
        "/dashboard/user-management/export",
        "/dashboard/manage_users_export.php",
        "/dashboard/user-validations",
    ] {
        app.get(path).acting_as(&actor).await.assert_redirect_to("/dashboard");
    }
    app.post("/dashboard/manage_users_action.php")
        .acting_as(&actor)
        .await
        .assert_forbidden();
    let actor = create!(UserRh in "Human Capital" {
        full_name: "QA Alta Trainer Access",
        password: "1234",
        role: "Interviewer & Trainer",
        is_active: 1,
        is_verified: 1,
        unit_code: "alta"
    })
    .await?;
    for division in ["Human Capital", "Human Resource", "Medis", "Unknown"] {
        db::query!("UPDATE user_rh SET division={division},position='doctor',can_view_all_units=0 WHERE id={actor.id}")
            .statement()
            .await?;
        for path in ["/dashboard/user-management", "/dashboard/user-validations"] {
            let response = app.get(path).acting_as(&actor).await;
            if division == "Human Capital" {
                response.assert_ok().assert_inertia().equals("unit", "alta");
            } else {
                response.assert_redirect_to("/dashboard");
            }
        }
    }
    Ok(())
}

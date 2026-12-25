use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn legacy_forensic_access_forms_require_permission_and_audit_changes(app: Application) -> laravel::Result<()> {
    let director = create!(UserRh {
        full_name: "Legacy Forensic Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Legacy Forensic Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let path = "/dashboard/forensic_private_access_action.php";
    let id = staff.id.to_string();
    app.post(path)
        .acting_as(&staff)
        .form([("action", "save"), ("medic_user_id", &id), ("patients_view_own", "1")])
        .await
        .assert_forbidden();
    app.post(path)
        .acting_as(&director)
        .form([("action", "save"), ("medic_user_id", &id)])
        .await
        .assert_redirect();
    app.post(path)
        .acting_as(&director)
        .form([
            ("action", "save"),
            ("medic_user_id", &id),
            ("patients_view_own", "1"),
            ("can_view_forensic_medics", "1"),
        ])
        .await
        .assert_redirect();
    app.assert_database_has(
        "forensic_private_access_grants",
        json!({"medic_user_id":staff.id,"patients_view_own":1,"can_view_forensic_medics":1}),
    )
    .await;
    app.post(path)
        .acting_as(&director)
        .form([("action", "revoke"), ("medic_user_id", &id)])
        .await
        .assert_redirect();
    app.assert_database_has(
        "forensic_access_audits",
        json!({"target_user_id":staff.id,"action":"revoke"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn forensic_permissions_are_administered_and_audited(app: Application) -> laravel::Result<()> {
    let director = create!(UserRh {
        full_name: "Forensic QA Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Forensic QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Executive' WHERE id={director.id}")
        .statement()
        .await?;
    app.get("/dashboard/forensic-access")
        .acting_as(&staff)
        .await
        .assert_forbidden();
    app.get("/dashboard/forensic-access")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .component("ForensicAccess");
    app.post("/dashboard/forensic-access")
        .acting_as(&director)
        .json(json!({"user_id":staff.id,"permissions":{"can_view_private_patients":true,"patients_view_own":true}}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "forensic_private_access_grants",
        json!({"medic_user_id":staff.id,"patients_view_own":1}),
    )
    .await;
    app.get("/dashboard/forensic-access")
        .acting_as(&director)
        .await
        .assert_ok();
    app.post(&format!("/dashboard/forensic-access/{}/delete", staff.id))
        .acting_as(&director)
        .await
        .assert_redirect();
    app.assert_database_has(
        "forensic_access_audits",
        json!({"target_user_id":staff.id,"action":"revoke"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn forensic_access_management_matches_source_roles(app: Application) -> laravel::Result<()> {
    for (name, role, division, allowed) in [
        ("Forensic QA Head", "Manager", "Forensic", true),
        ("Forensic QA Vice", "Vice Director", "Medis", true),
        ("Forensic QA Executive", "Staff", "Executive", true),
        ("Forensic QA Member", "Staff", "Forensic", false),
        ("Forensic QA Other", "Head Manager", "Medical Affair", false),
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
        db::query!("UPDATE user_rh SET division={division} WHERE id={user.id}")
            .statement()
            .await?;
        let response = app.get("/dashboard/forensic-access").acting_as(&user).await;
        if allowed {
            response.assert_ok();
        } else {
            response.assert_forbidden();
        }
    }
    Ok(())
}

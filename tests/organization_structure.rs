use app::models::UserRh;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn organization_structure_requires_login_and_produces_pdf(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Organization QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let id = user.id as i32;
    laravel::db::query!("UPDATE user_rh SET division='General Affair' WHERE id={id}")
        .statement()
        .await?;
    for (name, division, role) in [
        ("Director QA", "Executive", "Director"),
        ("Deputy QA", "Executive", "Vice Director"),
        ("Secretary QA", "Secretary", "Manager"),
        ("Capital QA", "Human Capital", "Manager"),
        ("Resource QA", "Human Resource", "Manager"),
        ("Committee QA", "Disciplinary Committee", "Manager"),
        ("Medical QA", "Medical Affair", "Manager"),
        ("Forensic QA", "Forensic", "Manager"),
    ] {
        let person = create!(UserRh {
            full_name: name,
            password: "qa-pin",
            is_active: 1,
            is_verified: 1,
            role: role,
            unit_code: "roxwood"
        })
        .await?;
        let person_id = person.id as i32;
        laravel::db::query!("UPDATE user_rh SET division={division} WHERE id={person_id}")
            .statement()
            .await?;
    }
    let path = "/dashboard/organization-structure";
    app.get(path).await.assert_redirect_to("/login");
    app.get(path)
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("OrganizationStructure");
    let landscape = app
        .get(&format!("{path}/pdf?orientation=landscape"))
        .acting_as(&user)
        .await;
    assert!(landscape.text().contains("/Count 1"));
    let poster = landscape.text();
    for name in ["Director QA", "Deputy QA", "Resource QA", "Committee QA", "Forensic QA"] {
        assert!(poster.contains(name), "Missing poster member {name}");
    }
    for heading in [
        "ORGANIZATIONAL STRUCTURE",
        "CHIEF EXECUTIVE OFFICER",
        "DIRECTOR",
        "DEPUTY DIRECTOR",
        "SECRETARY",
        "HUMAN CAPITAL",
        "HUMAN RESOURCE",
        "DISCIPLINARY COMMITTEE",
        "GENERAL AFFAIR",
        "MEDICAL AFFAIR",
        "FORENSIC",
    ] {
        assert!(poster.contains(heading), "Missing poster heading {heading}");
    }
    landscape.assert_download("struktur-organisasi.pdf");
    app.get(&format!("{path}/pdf?orientation=landscape&preview=1"))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_header("content-disposition", "inline; filename=\"struktur-organisasi.pdf\"")
        .assert_header_contains("content-type", "application/pdf");
    let portrait = app
        .get(&format!("{path}/pdf?orientation=portrait"))
        .acting_as(&user)
        .await;
    assert!(portrait.text().contains("/Count 2"));
    portrait.assert_download("struktur-organisasi.pdf");
    Ok(())
}

#[laravel::test]
async fn organization_structure_normalizes_legacy_specialist_authority(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Legacy Authority QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let id = user.id as i32;
    laravel::db::query!(
        "UPDATE user_rh SET division='Divisi Specialist Medical Authority', position='general_practitioner' WHERE id={id}"
    )
    .statement()
    .await?;
    let response = app.get("/dashboard/organization-structure").acting_as(&user).await;
    response.assert_ok();
    let body = response.text();
    assert!(body.contains("Legacy Authority QA"));
    assert!(body.contains("Medical Affair"));
    assert!(body.contains("Dokter Umum"));
    Ok(())
}

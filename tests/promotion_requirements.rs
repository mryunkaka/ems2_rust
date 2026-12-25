use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn legacy_promotion_requirements_save_nested_form_and_enforce_role(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "Medical Affair" {
        full_name: "Legacy Requirements Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Legacy Requirements Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let fields = [
        ("req[paramedic:co_asst][min_days_since_join]", "14"),
        ("req[paramedic:co_asst][min_operations_minor]", "3"),
        ("req[paramedic:co_asst][dpjp_minor]", "on"),
        (
            "req[paramedic:co_asst][required_documents][]",
            "sertifikat_medical_class",
        ),
        ("req[paramedic:co_asst][notes]", "QA legacy"),
    ];
    app.post("/dashboard/persyaratan_jabatan_action.php")
        .acting_as(&staff)
        .form(fields)
        .await
        .assert_forbidden();
    app.post("/dashboard/persyaratan_jabatan_action.php")
        .acting_as(&manager)
        .form(fields)
        .await
        .assert_redirect_to("/dashboard/promotion-requirements");
    app.assert_database_has(
        "position_promotion_requirements",
        json!({
            "from_position":"paramedic", "to_position":"co_asst", "min_days_since_join":14,
            "min_operations_minor":3, "dpjp_minor":1, "required_documents":"sertifikat_medical_class",
            "notes":"QA legacy", "is_active":1
        }),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn promotion_requirements_validate_and_update_all_transitions(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "Medical Affair" {
        full_name: "Promotion QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Promotion QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let requirements = [
        ("trainee", "paramedic"),
        ("paramedic", "co_asst"),
        ("co_asst", "general_practitioner"),
        ("general_practitioner", "specialist"),
    ]
    .map(|(from, to)| {
        json!({ "from_position": from, "to_position": to,
        "min_days_since_join": 7, "min_operations": 5, "operation_type": "minor", "operation_role": "assistant", "min_operations_minor": 3, "min_operations_major": 2,
        "dpjp_minor": true, "dpjp_major": false,
        "required_documents": ["sertifikat_medical_class"], "notes": "QA" })
    });
    db::query!(
        r#"INSERT INTO position_promotion_requirements (from_position,to_position,is_active)
        VALUES ('trainee','paramedic',0) ON CONFLICT (from_position,to_position) DO UPDATE SET is_active=0"#
    )
    .statement()
    .await?;
    app.get("/dashboard/promotion-requirements")
        .header("Accept", "application/json")
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get("/dashboard/promotion-requirements")
        .await
        .assert_redirect_to("/login");
    app.post("/dashboard/promotion-requirements")
        .acting_as(&staff)
        .json(json!({ "requirements": requirements }))
        .await
        .assert_forbidden();
    app.post("/dashboard/promotion-requirements")
        .acting_as(&manager)
        .json(json!({ "requirements": requirements }))
        .await
        .assert_redirect();
    app.assert_database_has(
        "position_promotion_requirements",
        json!({
            "from_position": "trainee", "to_position": "paramedic", "min_days_since_join": 7,
            "min_operations": 5, "operation_type": "minor", "operation_role": "assistant", "is_active": 1, "min_operations_minor": 3, "dpjp_minor": 1, "required_documents": "sertifikat_medical_class"
        }),
    )
    .await;
    app.get("/dashboard/promotion-requirements")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("PromotionRequirements")
        .equals("requirements.0.dpjp_minor", true);
    let reviewer = create!(UserRh in "Medical Affair" {
        full_name: "Requirements QA Reviewer",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Interviewer & Trainer",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/dashboard/promotion-requirements")
        .acting_as(&reviewer)
        .await
        .assert_ok();
    let mut invalid = requirements;
    invalid[1] = invalid[0].clone();
    app.post("/dashboard/promotion-requirements")
        .acting_as(&manager)
        .json(json!({ "requirements": invalid }))
        .await
        .assert_status(422);
    Ok(())
}

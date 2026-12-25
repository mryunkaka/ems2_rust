use app::models::UserRh;
mod support;

use laravel::prelude::OrAbort;
use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn reduction_settings_control_manual_point_values(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Settings QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Settings QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    laravel::db::query!("UPDATE user_rh SET division='Disciplinary Committee' WHERE id={manager.id}")
        .statement()
        .await?;
    let form =
        json!({ "social_service": 3, "assistant_minor": 2, "assistant_major": 4, "dpjp_minor": 6, "dpjp_major": 8 });
    app.post("/dashboard/reduction-settings")
        .acting_as(&staff)
        .json(form.clone())
        .await
        .assert_forbidden();
    app.post("/dashboard/reduction-settings")
        .acting_as(&manager)
        .json(form)
        .await
        .assert_redirect();
    app.get("/dashboard/reduction-settings")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("ReductionSettings");
    let subject = staff.id as i32;
    app.post("/dashboard/disciplinary-reductions").acting_as(&manager)
        .json(json!({ "subject_id": subject, "kind": "social_service", "date": "2026-12-17", "case_id": null, "notes": "QA" }))
        .await.assert_redirect();
    app.assert_database_has(
        "disciplinary_point_reductions",
        json!({ "subject_user_id": subject, "reduction_points": 3 }),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn legacy_medical_settings_audit_only_changed_values_and_restrict_division(
    app: Application,
) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Disciplinary Settings Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Head Manager",
        unit_code: "roxwood"
    })
    .await?;
    let outsider = create!(UserRh {
        full_name: "Other Settings Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Head Manager",
        unit_code: "roxwood"
    })
    .await?;
    laravel::db::query!("UPDATE user_rh SET division='Disciplinary Committee' WHERE id={manager.id}")
        .statement()
        .await?;
    let route = "/dashboard/disciplinary_medical_reduction_settings_action.php";
    let fields = [
        ("points[social_service]", "3"),
        ("points[assistant_minor]", "2"),
        ("points[assistant_major]", "4"),
        ("points[dpjp_minor]", "6"),
        ("points[dpjp_major]", "8"),
    ];
    app.post(route)
        .acting_as(&outsider)
        .form(fields)
        .await
        .assert_forbidden();
    app.post(route).acting_as(&manager).form(fields).await.assert_redirect();
    app.assert_database_has(
        "disciplinary_medical_reduction_settings",
        json!({"reduction_type":"social_service","reduction_points":3,"updated_by":manager.id}),
    )
    .await;
    app.assert_database_has(
        "disciplinary_medical_reduction_settings_audit",
        json!({"reduction_type":"social_service","old_points":2,"new_points":3,"changed_by":manager.id}),
    )
    .await;
    app.post(route).acting_as(&manager).form(fields).await.assert_redirect();
    let count: i64 =
        laravel::db::query!("SELECT COUNT(*)::bigint AS count FROM disciplinary_medical_reduction_settings_audit")
            .select_one()
            .await?
            .or_abort(500)?
            .try_get("count")?;
    assert_eq!(count, 1);
    Ok(())
}

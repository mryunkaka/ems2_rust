use app::models::UserRh;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn disciplinary_categories_require_management_and_preserve_updates(app: Application) -> laravel::Result<()> {
    let staff = create!(UserRh {
        full_name: "Category QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let manager = create!(UserRh in "Disciplinary Committee" {
        full_name: "Category QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit"
    })
    .await?;
    let data =
        json!({ "name": "QA Category", "points": 10, "tolerance": "tolerable", "description": "QA", "active": true });
    app.post("/dashboard/disciplinary-indications")
        .acting_as(&staff)
        .json(data.clone())
        .await
        .assert_forbidden();
    app.post("/dashboard/disciplinary-indications")
        .acting_as(&manager)
        .json(data.clone())
        .await
        .assert_redirect();
    app.assert_database_has(
        "disciplinary_indications",
        json!({ "code": "qa_category", "default_points": 10 }),
    )
    .await;
    app.post("/dashboard/disciplinary-indications")
        .acting_as(&manager)
        .json(data)
        .await
        .assert_status(422);
    app.get("/dashboard/disciplinary-indications")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("DisciplinaryIndications");
    Ok(())
}

use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn warning_letters_track_case_status_and_permissions(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "Disciplinary Committee" {
        full_name: "Letter QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Letter QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let subject = staff.id as i32;
    let row = db::query!(
        r#"INSERT INTO disciplinary_cases
        (case_code,subject_user_id,case_name,case_date,total_points,created_by,recommended_action)
        VALUES ('QA-LETTER',{subject},'QA Case',CURRENT_DATE,50,{subject},'written_warning_1') RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap();
    let case: i64 = row.try_get("id")?;
    let form = json!({ "case_id": case, "kind": "written_warning_1", "issued": "2026-12-17",
        "effective": null, "title": "QA Letter", "notes": "QA" });
    app.post("/dashboard/warning-letters")
        .acting_as(&staff)
        .json(form.clone())
        .await
        .assert_forbidden();
    app.post("/dashboard/warning-letters")
        .acting_as(&manager)
        .json(form)
        .await
        .assert_redirect();
    app.assert_database_has("disciplinary_cases", json!({ "id": case, "letter_status": "issued" }))
        .await;
    let row = db::query!("SELECT id FROM disciplinary_warning_letters WHERE case_id = {case}")
        .select_one()
        .await?
        .unwrap();
    let id: i64 = row.try_get("id")?;
    app.get("/dashboard/warning-letters")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("WarningLetters");
    app.post(&format!("/dashboard/warning-letters/{id}/delete"))
        .acting_as(&manager)
        .await
        .assert_redirect();
    app.assert_database_has("disciplinary_cases", json!({ "id": case, "letter_status": "pending" }))
        .await;
    Ok(())
}

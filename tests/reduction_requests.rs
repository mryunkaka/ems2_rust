use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn medical_reduction_request_requires_active_points_and_own_case(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Reduction QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id = user.id as i32;
    let path = "/dashboard/reduction-requests";
    app.get(path).acting_as(&user).await.assert_forbidden();
    db::query!("UPDATE user_rh SET division='Medis' WHERE id={id}")
        .statement()
        .await?;
    app.get(path)
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("ReductionRequests");
    let form = json!({"kind":"social_service","date":"2026-12-17","case_id":null,"notes":"QA activity"});
    app.post(path)
        .acting_as(&user)
        .json(form.clone())
        .await
        .assert_status(422);
    let case = db::query!("INSERT INTO disciplinary_cases (case_code,subject_user_id,case_name,case_date,total_points,created_by) VALUES ('QA-REDUCE',{id},'QA','2026-12-17',20,{id}) RETURNING id").select_one().await?.or_abort(500)?.try_get::<i64>("id")?;
    app.post(path)
        .acting_as(&user)
        .json(json!({"kind":"social_service","date":"2026-12-17","case_id":case,"notes":"QA activity"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "disciplinary_point_reduction_requests",
        json!({"subject_user_id":id,"related_case_id":case,"reduction_points":2,"status":"pending"}),
    )
    .await;
    app.post(path)
        .acting_as(&user)
        .json(json!({"kind":"social_service","date":"2026-12-17","case_id":-1}))
        .await
        .assert_status(422);
    Ok(())
}

#[laravel::test]
async fn reduction_options_keep_source_defaults_and_order_when_settings_are_missing(
    app: Application,
) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Reduction Defaults QA",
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
    db::query!("DELETE FROM disciplinary_medical_reduction_settings WHERE reduction_type='social_service'")
        .statement()
        .await?;
    db::query!(
        "UPDATE disciplinary_medical_reduction_settings SET reduction_points=9 WHERE reduction_type='dpjp_major'"
    )
    .statement()
    .await?;
    db::query!("INSERT INTO disciplinary_cases (case_code,subject_user_id,case_name,case_date,total_points,created_by) VALUES ('QA-DEFAULTS',{id},'QA',CURRENT_DATE,20,{id})").statement().await?;
    app.get("/dashboard/reduction-requests")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("options.0.kind", "social_service")
        .equals("options.0.points", 2)
        .equals("options.4.kind", "dpjp_major")
        .equals("options.4.points", 9);
    app.post("/dashboard/reduction-requests")
        .acting_as(&user)
        .json(json!({"kind":"social_service","date":"2026-12-20","notes":"QA"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "disciplinary_point_reduction_requests",
        json!({"subject_user_id":id,"reduction_type":"social_service","reduction_points":2}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn legacy_reduction_actions_submit_and_review_with_audit(app: Application) -> laravel::Result<()> {
    let medical = create!(UserRh {
        full_name: "Legacy Medical QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let reviewer = create!(UserRh {
        full_name: "Legacy Committee QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit"
    })
    .await?;
    let subject = medical.id as i32;
    let reviewer_id = reviewer.id as i32;
    db::query!("UPDATE user_rh SET division='Medis' WHERE id={subject}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET division='Disciplinary Committee' WHERE id={reviewer_id}")
        .statement()
        .await?;
    let case_id = db::query!("INSERT INTO disciplinary_cases (case_code,subject_user_id,case_name,case_date,total_points,created_by) VALUES ('QA-LEGACY-REDUCE',{subject},'QA','2026-12-17',20,{reviewer_id}) RETURNING id")
        .select_one().await?.or_abort(500)?.try_get::<i64>("id")?;
    let route = "/dashboard/disciplinary_point_reduction_request_action.php";
    let case = case_id.to_string();
    let fields = [
        ("action", "submit_request"),
        ("reduction_type", "social_service"),
        ("activity_date", "2026-12-17"),
        ("related_case_id", case.as_str()),
        ("notes", "QA"),
    ];
    app.post(route)
        .acting_as(&reviewer)
        .form(fields)
        .await
        .assert_forbidden();
    app.post(route).acting_as(&medical).form(fields).await.assert_redirect();
    let id: i64 = db::query!("SELECT id FROM disciplinary_point_reduction_requests WHERE subject_user_id={subject}")
        .select_one()
        .await?
        .or_abort(500)?
        .try_get("id")?;
    let request_id = id.to_string();
    let decision = [
        ("action", "approve_request"),
        ("request_id", request_id.as_str()),
        ("review_notes", "QA approved"),
    ];
    app.post(route)
        .acting_as(&medical)
        .form(decision)
        .await
        .assert_forbidden();
    app.post(route)
        .acting_as(&reviewer)
        .form([
            ("action", "approve_request"),
            ("request_id", request_id.as_str()),
            ("review_notes", "QA approved"),
            ("redirect_to", "disciplinary_point_reduction_validation.php"),
        ])
        .await
        .assert_redirect_to("/dashboard/reduction-reviews");
    app.assert_database_has(
        "disciplinary_point_reduction_requests",
        json!({"id":id,"status":"approved","reviewed_by":reviewer_id,"review_notes":"QA approved"}),
    )
    .await;
    app.assert_database_has(
        "disciplinary_point_reductions",
        json!({"subject_user_id":subject,"related_case_id":case_id,"reduction_points":2}),
    )
    .await;
    app.assert_database_has(
        "user_inbox",
        json!({"user_id":subject,"type":"disciplinary_reduction_request"}),
    )
    .await;
    let reject_id = db::query!("INSERT INTO disciplinary_point_reduction_requests (subject_user_id,reduction_type,reduction_points,activity_date,submitted_by) VALUES ({subject},'dpjp_minor',6,CURRENT_DATE,{subject}) RETURNING id")
        .select_one().await?.or_abort(500)?.try_get::<i64>("id")?.to_string();
    app.post(route)
        .acting_as(&reviewer)
        .form([("action", "reject_request"), ("request_id", reject_id.as_str())])
        .await
        .assert_redirect_to("/dashboard/reduction-requests");
    Ok(())
}

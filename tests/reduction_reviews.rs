use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn reduction_reviews_follow_division_access_for_executive_and_human_capital(
    app: Application,
) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Reduction Access QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let id = user.id as i32;
    for division in ["Executive", "Human Capital", "Secretary"] {
        db::query!("UPDATE user_rh SET division={division} WHERE id={id}::bigint")
            .statement()
            .await?;
        app.get("/dashboard/reduction-reviews")
            .acting_as(&user)
            .await
            .assert_ok();
    }
    db::query!("UPDATE user_rh SET division='General Affair' WHERE id={id}::bigint")
        .statement()
        .await?;
    app.get("/dashboard/reduction-reviews")
        .acting_as(&user)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn reduction_approval_is_scoped_and_applied_once(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Review QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Review QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let manager_id = manager.id as i32;
    db::query!("UPDATE user_rh SET division='Disciplinary Committee' WHERE id={manager_id}")
        .statement()
        .await?;
    let subject = staff.id as i32;
    let row = db::query!(
        r#"INSERT INTO disciplinary_point_reduction_requests
        (subject_user_id,reduction_type,reduction_points,activity_date,submitted_by)
        VALUES ({subject},'dpjp_minor',4,CURRENT_DATE,{subject}) RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap();
    let id: i64 = row.try_get("id")?;
    let path = format!("/dashboard/reduction-reviews/{id}/decision");
    app.get("/dashboard/reduction-reviews")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("ReductionReviews");
    app.post(&path)
        .acting_as(&staff)
        .json(json!({ "status": "approved", "notes": "" }))
        .await
        .assert_forbidden();
    app.post(&path)
        .acting_as(&manager)
        .json(json!({ "status": "approved", "notes": "QA" }))
        .await
        .assert_redirect();
    app.post(&path)
        .acting_as(&manager)
        .json(json!({ "status": "approved", "notes": "QA" }))
        .await
        .assert_status(422);
    app.assert_database_has(
        "disciplinary_point_reduction_requests",
        json!({ "id": id, "status": "approved" }),
    )
    .await;
    app.assert_database_has(
        "disciplinary_point_reductions",
        json!({ "subject_user_id": subject, "reduction_points": 4 }),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn review_queue_shows_oldest_pending_and_submitter_within_unit(app: Application) -> laravel::Result<()> {
    let reviewer = create!(UserRh {
        full_name: "Queue Reviewer QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit"
    })
    .await?;
    let subject = create!(UserRh {
        full_name: "Queue Subject QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let submitter = create!(UserRh {
        full_name: "Queue Submitter QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Other Queue QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "other-unit"
    })
    .await?;
    let reviewer_id = reviewer.id as i32;
    let subject_id = subject.id as i32;
    let submitter_id = submitter.id as i32;
    let other_id = other.id as i32;
    db::query!("UPDATE user_rh SET division='Disciplinary Committee' WHERE id={reviewer_id}")
        .statement()
        .await?;
    db::query!("INSERT INTO disciplinary_point_reduction_requests (subject_user_id,submitted_by,reduction_type,reduction_points,activity_date,status,created_at) VALUES ({subject_id},{submitter_id},'social_service',2,CURRENT_DATE,'pending','2026-01-01'),({subject_id},{submitter_id},'dpjp_minor',6,CURRENT_DATE,'pending','2026-02-01'),({other_id},{other_id},'dpjp_major',8,CURRENT_DATE,'pending','2025-01-01')").statement().await?;
    app.get("/dashboard/reduction-reviews")
        .acting_as(&reviewer)
        .await
        .assert_ok()
        .assert_inertia()
        .has_count("reviews", 2)
        .equals("reviews.0.kind", "social_service")
        .equals("reviews.0.submitter", "Queue Submitter QA")
        .equals("reviews.1.kind", "dpjp_minor");
    Ok(())
}

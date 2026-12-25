use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn specialist_authority_history_includes_source_snapshots_for_the_current_unit(
    app: Application,
) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Snapshot Reviewer",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let id = manager.id as i32;
    db::query!("UPDATE user_rh SET division='Medical Affair' WHERE id={id}")
        .statement()
        .await?;
    let medic = create!(UserRh {
        full_name: "Source Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let medic_id = medic.id as i32;
    db::query!("UPDATE user_rh SET citizen_id='QA-SOURCE-ID' WHERE id={medic_id}")
        .statement()
        .await?;
    db::query!(r#"INSERT INTO specialist_assessment_source_snapshots
        (assessment_code,source_id,unit_code,request_id,user_name,citizen_id,from_position,to_position,assessor,
         clinical,training,readiness,total,recommendation,assessed_at)
        VALUES ('SPA-SOURCE',1,'roxwood',42,'Source Medic','QA-SOURCE-ID','GP','Specialist','Source Reviewer',90,80,85,255,'recommended',NOW()),
               ('SPA-OTHER',2,'alta',43,'Other Medic','OTHER-ID','GP','Specialist','Source Reviewer',70,70,70,210,'recommended',NOW())"#)
        .statement().await?;
    db::query!(
        r#"INSERT INTO specialist_authorization_source_snapshots
        (authorization_code,source_id,unit_code,user_name,specialty,scope,effective,status,assessment_code)
        VALUES ('SAU-SOURCE',1,'roxwood','Source Medic','Surgery','Scope','2026-01-01','active','SPA-SOURCE'),
               ('SAU-OTHER',2,'alta','Other Medic','Surgery','Scope','2026-01-01','active','SPA-OTHER')"#
    )
    .statement()
    .await?;
    app.get("/dashboard/specialist-assessments")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("SpecialistAuthorities")
        .equals("assessments.0.code", "SPA-SOURCE")
        .equals("assessments.0.total", 255);
    app.get("/dashboard/specialist-authorizations")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("SpecialistAuthorities")
        .equals("authorizations.0.code", "SAU-SOURCE")
        .equals("authorizations.0.assessment_code", "SPA-SOURCE");
    app.post("/dashboard/specialist-authorizations")
        .acting_as(&manager)
        .json(
            json!({"user_id":medic_id,"assessment_id":-1,"specialty":"Surgery","scope":"Scope",
            "effective":"2026-01-01","status":"active"}),
        )
        .await
        .assert_redirect();
    app.assert_database_has(
        "specialist_authorizations",
        json!({"user_id":medic_id,"source_assessment_code":"SPA-SOURCE"}),
    )
    .await;
    app.post("/dashboard/specialist-authorizations")
        .acting_as(&manager)
        .json(
            json!({"user_id":id,"assessment_id":-1,"specialty":"Surgery","scope":"Scope",
            "effective":"2026-01-01","status":"active"}),
        )
        .await
        .assert_status(422);
    Ok(())
}

#[laravel::test]
async fn legacy_medical_affair_forms_save_training_assessment_and_authorization(
    app: Application,
) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Legacy Authority Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let medic = create!(UserRh {
        full_name: "Legacy Authority Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Medical Affair' WHERE id={manager.id}")
        .statement()
        .await?;
    let request = db::query!("INSERT INTO position_promotion_requests (user_id,from_position,to_position,status) VALUES ({medic.id},'general_practitioner','specialist','pending') RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?.to_string();
    let medic_id = medic.id.to_string();
    let path = "/dashboard/specialist_medical_authority_action.php";
    app.post(path)
        .acting_as(&medic)
        .form([
            ("action", "save_training"),
            ("user_id", medic_id.as_str()),
            ("training_name", "QA Training"),
            ("category", "Clinical"),
            ("start_date", "2026-12-01"),
            ("status", "completed"),
        ])
        .await
        .assert_forbidden();
    app.post(path)
        .acting_as(&manager)
        .form([
            ("action", "save_training"),
            ("user_id", medic_id.as_str()),
            ("training_name", "QA Training"),
            ("category", "Clinical"),
            ("start_date", "2026-12-01"),
            ("status", "completed"),
        ])
        .await
        .assert_redirect();
    app.post(path)
        .acting_as(&manager)
        .form([
            ("action", "save_assessment"),
            ("promotion_request_id", request.as_str()),
            ("clinical_score", "90"),
            ("training_score", "80"),
            ("readiness_score", "85"),
            ("recommendation", "recommended"),
        ])
        .await
        .assert_redirect();
    let assessment = db::query!("SELECT id FROM specialist_promotion_assessments WHERE assessed_user_id={medic.id}")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i64>("id")?
        .to_string();
    app.post(path)
        .acting_as(&manager)
        .form([
            ("action", "save_authorization"),
            ("user_id", medic_id.as_str()),
            ("assessment_id", assessment.as_str()),
            ("specialty_name", "QA Specialty"),
            ("privilege_scope", "QA Scope"),
            ("effective_date", "2026-12-01"),
            ("status", "active"),
        ])
        .await
        .assert_redirect();
    app.assert_database_has(
        "specialist_training_records",
        json!({"user_id":medic.id,"training_name":"QA Training"}),
    )
    .await;
    app.assert_database_has(
        "specialist_promotion_assessments",
        json!({"assessed_user_id":medic.id,"total_score":255}),
    )
    .await;
    app.assert_database_has(
        "specialist_authorizations",
        json!({"user_id":medic.id,"specialty_name":"QA Specialty"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn specialist_assessments_and_authorizations_are_scoped(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Authority QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit"
    })
    .await?;
    let medic = create!(UserRh {
        full_name: "Authority QA Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let manager_id = manager.id as i32;
    db::query!("UPDATE user_rh SET division='Medical Affair' WHERE id={manager_id}")
        .statement()
        .await?;
    let id = medic.id as i32;
    db::query!("UPDATE user_rh SET position = 'specialist', specialist_degrees = 'Sp. B' WHERE id = {id}")
        .statement()
        .await?;
    let row = db::query!(
        r#"INSERT INTO position_promotion_requests (user_id, from_position, to_position, status)
        VALUES ({id}, 'general_practitioner', 'specialist', 'pending') RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap();
    let request: i64 = row.try_get("id")?;
    app.get("/dashboard/specialist-assessments")
        .acting_as(&medic)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get("/dashboard/specialist-assessments")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("SpecialistAuthorities");
    app.post("/dashboard/specialist-assessments")
        .acting_as(&manager)
        .json(
            json!({ "request_id": request, "clinical": 90, "training": 80, "readiness": 85,
            "recommendation": "recommended", "notes": "QA" }),
        )
        .await
        .assert_redirect();
    let row = db::query!("SELECT id FROM specialist_promotion_assessments WHERE promotion_request_id = {request}")
        .select_one()
        .await?
        .unwrap();
    let assessment: i64 = row.try_get("id")?;
    app.assert_database_has(
        "specialist_promotion_assessments",
        json!({ "promotion_request_id": request, "total_score": 255 }),
    )
    .await;
    app.post("/dashboard/specialist-assessments")
        .acting_as(&manager)
        .json(
            json!({ "request_id": request, "clinical": 95, "training": 80, "readiness": 85,
            "recommendation": "follow_up_required", "notes": "Revisi QA" }),
        )
        .await
        .assert_redirect();
    app.assert_database_has(
        "specialist_promotion_assessments",
        json!({ "id": assessment, "total_score": 260, "notes": "Revisi QA" }),
    )
    .await;
    let invalid = json!({ "user_id": id, "assessment_id": assessment, "specialty": "QA Specialty",
        "scope": "QA scope", "effective": "2026-02-30", "expiry": null, "status": "active", "notes": "" });
    app.post("/dashboard/specialist-authorizations")
        .acting_as(&manager)
        .json(invalid)
        .await
        .assert_status(422);
    app.post("/dashboard/specialist-authorizations")
        .acting_as(&manager)
        .json(
            json!({ "user_id": id, "assessment_id": assessment, "specialty": "QA Specialty",
        "scope": "QA scope", "effective": "2026-02-28", "expiry": null, "status": "active", "notes": "" }),
        )
        .await
        .assert_redirect();
    app.assert_database_has(
        "specialist_authorizations",
        json!({ "user_id": id, "assessment_id": assessment }),
    )
    .await;
    app.get("/dashboard/specialist-assessments")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("assessments.0.total", 260);
    app.get("/dashboard/specialist-authorizations")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("SpecialistAuthorities")
        .equals("authorizations.0.specialty", "QA Specialty");
    Ok(())
}

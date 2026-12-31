use app::models::UserRh;
use laravel::db;
use laravel::http::client::Attachment;
use laravel::storage;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn legacy_committee_actions_preserve_indications_and_snapshots(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "Disciplinary Committee" {
        full_name: "Committee Manager QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit"
    })
    .await?;
    let medic = create!(UserRh {
        full_name: "Committee Medic QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    db::query!("UPDATE user_rh SET position='paramedic' WHERE id={medic.id}")
        .statement()
        .await?;
    let path = "/dashboard/disciplinary_committee_action.php";
    app.post(path)
        .acting_as(&manager)
        .form([
            ("action", "save_indication"),
            ("name", "QA Indication"),
            ("default_points", "40"),
            ("tolerance_type", "tolerable"),
            ("is_active", "1"),
        ])
        .await
        .assert_redirect();
    let row = db::query!("SELECT id FROM disciplinary_indications WHERE name='QA Indication'")
        .select_one()
        .await?
        .unwrap();
    let indication: i64 = row.try_get("id")?;
    let second: i64 = db::query!("INSERT INTO disciplinary_indications (code,name,default_points,tolerance_type) VALUES ('qa-extra','QA Extra',20,'tolerable') RETURNING id")
        .select_one().await?.unwrap().try_get("id")?;
    let second_text = second.to_string();
    let subject = medic.id.to_string();
    let indication_text = indication.to_string();
    app.post(path)
        .acting_as(&manager)
        .form([
            ("action", "create_case"),
            ("subject_user_id", subject.as_str()),
            ("case_name", "QA case"),
            ("case_date", "2026-12-19"),
            ("indication_id[]", second_text.as_str()),
            ("indication_id[]", indication_text.as_str()),
            ("item_notes[]", "   "),
            ("item_notes[]", "Catatan QA"),
        ])
        .await
        .assert_redirect();
    let row = db::query!("SELECT c.id,i.notes FROM disciplinary_cases c JOIN disciplinary_case_items i ON i.case_id=c.id WHERE c.subject_user_id={medic.id} AND i.indication_id={indication}")
        .select_one().await?.unwrap();
    let case_id: i64 = row.try_get("id")?;
    assert_eq!(row.try_get::<String>("notes")?, "Catatan QA");
    app.assert_database_has("disciplinary_case_items", json!({"case_id":case_id,"indication_id":second,"notes":null})).await;
    app.post(path)
        .acting_as(&manager)
        .json(json!({"action":"delete_indication","id":indication}))
        .await
        .assert_status(422);
    app.post(path)
        .acting_as(&manager)
        .json(json!({"action":"delete_case","id":case_id}))
        .await
        .assert_redirect();
    app.post(path)
        .acting_as(&manager)
        .json(json!({"action":"delete_indication","id":indication}))
        .await
        .assert_redirect();
    Ok(())
}

#[laravel::test]
async fn validation_case_decision_is_scoped_and_can_only_be_assigned_once(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "Disciplinary Committee" {
        full_name: "Decision Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit"
    })
    .await?;
    let outsider = create!(UserRh in "Disciplinary Committee" {
        full_name: "Decision Outsider",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "other"
    })
    .await?;
    let medic = create!(UserRh {
        full_name: "Decision Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let row = db::query!(r#"INSERT INTO disciplinary_cases (case_code,subject_user_id,case_name,case_date,total_points,
      tolerance_summary,letter_status,status,created_by) VALUES ('QA-DECISION',{medic.id},'Validation',CURRENT_DATE,0,'tolerable','not_needed','open',{manager.id}) RETURNING id"#)
      .select_one().await?.unwrap();
    let id: i64 = row.try_get("id")?;
    let path = "/dashboard/disciplinary_committee_action.php";
    let form = json!({"action":"assign_validation_case_decision","case_id":id,"manual_points":40,
        "manual_tolerance":"non_tolerable","decision_notes":"Diperiksa"});
    app.post(path)
        .acting_as(&outsider)
        .json(form.clone())
        .await
        .assert_status(422);
    app.post(path)
        .acting_as(&manager)
        .json(form.clone())
        .await
        .assert_redirect();
    app.assert_database_has(
        "disciplinary_cases",
        json!({"id":id,"total_points":40,"status":"reviewed",
        "recommended_action":"written_warning_1","letter_status":"pending"}),
    )
    .await;
    app.post(path).acting_as(&manager).json(form).await.assert_status(422);
    app.post(path)
        .acting_as(&manager)
        .json(json!({"action":"update_case_status","case_id":id,"status":"closed"}))
        .await
        .assert_redirect();
    app.assert_database_has("disciplinary_cases", json!({"id":id,"status":"closed"}))
        .await;
    Ok(())
}

#[laravel::test]
async fn disciplinary_cases_snapshot_points_and_restrict_access(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "Disciplinary Committee" {
        full_name: "Case QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Case QA Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let subject = staff.id as i32;
    db::query!("UPDATE user_rh SET position = 'paramedic' WHERE id = {subject}")
        .statement()
        .await?;
    let row = db::query!(
        r#"INSERT INTO disciplinary_indications (code,name,default_points,tolerance_type)
        VALUES ('qa-case','QA Indication',40,'tolerable') RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap();
    let indication: i64 = row.try_get("id")?;
    let form = json!({ "subject_id": subject, "name": "QA Case", "date": "2026-12-17",
        "summary": "QA", "indications": [indication], "item_notes": [""] });
    app.post("/dashboard/disciplinary-cases")
        .acting_as(&staff)
        .json(form.clone())
        .await
        .assert_forbidden();
    let mut too_long = form;
    too_long["item_notes"] = json!(["x".repeat(5001)]);
    app.post("/dashboard/disciplinary-cases")
        .acting_as(&manager)
        .json(too_long)
        .await
        .assert_status(422);
    let _disk = storage::fake("local")?;
    app.post("/dashboard/disciplinary-cases")
        .acting_as(&manager)
        .form([
            ("subject_id", subject.to_string().as_str()),
            ("name", "QA Case"),
            ("date", "2026-12-17"),
            ("indications[0]", indication.to_string().as_str()),
            ("item_notes[0]", ""),
        ])
        .attach("attachments[0]", Attachment::fake_image("image.png", 32, 32))
        .await
        .assert_redirect();
    app.assert_database_has(
        "disciplinary_cases",
        json!({ "subject_user_id": subject, "total_points": 40,
        "recommended_action": "written_warning_1" }),
    )
    .await;
    let row = db::query!("SELECT id FROM disciplinary_cases WHERE subject_user_id = {subject}")
        .select_one()
        .await?
        .unwrap();
    let case: i64 = row.try_get("id")?;
    app.assert_database_has("disciplinary_case_items", json!({"case_id":case,"notes":null})).await;
    app.assert_database_has("disciplinary_case_attachments", json!({"case_id":case,"file_name":"image.png"})).await;
    app.get("/dashboard/disciplinary-cases")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("DisciplinaryCases");
    app.post(&format!("/dashboard/disciplinary-cases/{case}/delete"))
        .acting_as(&manager)
        .await
        .assert_redirect();
    Ok(())
}

#[laravel::test]
async fn disciplinary_recommendations_follow_point_thresholds(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "Disciplinary Committee" {
        full_name: "Threshold Manager QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit"
    })
    .await?;
    let medic = create!(UserRh {
        full_name: "Threshold Medic QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    db::query!("UPDATE user_rh SET position='paramedic' WHERE id={medic.id}")
        .statement()
        .await?;
    let row = db::query!(
        "INSERT INTO disciplinary_indications (code,name,default_points,tolerance_type)
         VALUES ('qa-threshold','QA threshold',10,'non_tolerable') RETURNING id"
    )
    .select_one()
    .await?
    .or_abort(500)?;
    let indication: i64 = row.try_get("id")?;
    app.post("/dashboard/disciplinary-cases")
        .acting_as(&manager)
        .json(json!({"subject_id":medic.id,"name":"QA","date":"2026-12-17","indications":[indication]}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "disciplinary_cases",
        json!({"subject_user_id":medic.id,"recommended_action":"coaching"}),
    )
    .await;
    let id = medic.id as i32;
    for (points, label) in [
        (19, "Pembinaan"),
        (20, "Teguran Lisan"),
        (40, "SP 1 - Peringatan Pertama"),
        (70, "SP 2 - Peringatan Keras"),
        (100, "SP 3 - Kritis"),
    ] {
        db::query!("UPDATE disciplinary_cases SET total_points={points} WHERE subject_user_id={id}")
            .statement()
            .await?;
        app.get("/dashboard/disciplinary-monitor")
            .acting_as(&medic)
            .await
            .assert_ok()
            .assert_inertia()
            .equals("recommendation", label);
    }
    Ok(())
}

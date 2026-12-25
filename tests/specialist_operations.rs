use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn specialist_operations_source_is_scoped_and_read_only(app: Application) -> laravel::Result<()> {
    let medic = create!(UserRh {
        full_name: "Snapshot Operations QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Medical Affair' WHERE id={medic.id}")
        .statement()
        .await?;
    db::query!(
        r#"INSERT INTO specialist_operation_snapshots (unit_code,summary_rows,detail_rows)
        VALUES ('qa-unit','[["1","Medic QA","Paramedic","1","0","0","1","1","1","2","2"]]'::jsonb,
        '[["1","2026-12-01","MR-QA","Medic QA","Paramedic","DPJP","Mayor","Patient QA"]]'::jsonb),
        ('other-unit','[["1","Other Medic","Paramedic","1","0","0","0","1","0","1","1"]]'::jsonb,'[]'::jsonb)"#
    )
    .statement()
    .await?;
    db::query!("UPDATE specialist_operation_snapshots SET summary_ids='[42]'::jsonb,detail_user_ids='[42]'::jsonb,local_record_ids='[null]'::jsonb WHERE unit_code='qa-unit'")
        .statement().await?;
    app.get("/dashboard/specialist-operations?view=source")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .component("SpecialistOperations")
        .equals("source", true)
        .equals("medics.0.name", "Medic QA")
        .equals("medics.0.assistant_minor", 1)
        .equals("source_details.0.2", "MR-QA");
    app.get("/dashboard/specialist-operations/export?view=source")
        .acting_as(&medic)
        .await
        .assert_ok();
    app.get("/dashboard/specialist_operation_recap_export.php?search=Patient")
        .acting_as(&medic)
        .await
        .assert_ok();
    app.get("/dashboard/specialist_operation_recap_export.php?search=missing")
        .acting_as(&medic)
        .await
        .assert_ok();
    app.get("/dashboard/specialist-operations?search=Patient")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("medics.0.id", 42)
        .equals("medics.0.dpjp_major", 1)
        .equals("source_detail_user_ids.0", 42);
    app.get("/dashboard/specialist-operations?search=missing")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("records", 0);
    app.get("/dashboard/specialist_operation_records.php?user_id=42&search=Patient%20QA")
        .acting_as(&medic)
        .await
        .assert_redirect_to("/dashboard/specialist-operations/source-medics/42?search=Patient+QA");
    app.get("/dashboard/specialist-operations/source-medics/42?search=Patient")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .component("SpecialistOperationRecords")
        .equals("source", true)
        .equals("rows.0.code", "MR-QA");
    app.get("/dashboard/specialist-operations/source-medics/999")
        .acting_as(&medic)
        .await
        .assert_status(404);
    Ok(())
}

#[laravel::test]
async fn specialist_operations_counts_roles_and_excludes_private_records(app: Application) -> laravel::Result<()> {
    let medic = create!(UserRh {
        full_name: "Operations QA Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let medic_id = medic.id as i32;
    db::query!("UPDATE user_rh SET position='paramedic',division='Medical Affair' WHERE id={medic_id}")
        .statement()
        .await?;
    let record = db::query!(
        r#"INSERT INTO medical_records
        (patient_name, patient_gender, medical_result_html, operasi_type, visibility_scope, doctor_id)
        VALUES ('Pasien QA', 'Perempuan', '<p>QA</p>', 'major', 'standard', {medic_id}) RETURNING id"#
    )
    .select_one()
    .await?
    .expect("record inserted");
    let record_id: i32 = record.try_get("id")?;
    db::query!(
        r#"INSERT INTO medical_record_assistants (medical_record_id, assistant_user_id)
        VALUES ({record_id}, {medic_id})"#
    )
    .statement()
    .await?;
    db::query!(
        r#"INSERT INTO medical_records
        (patient_name, medical_result_html, operasi_type, visibility_scope, doctor_id)
        VALUES ('Privat QA', '<p>QA</p>', 'minor', 'forensic_private', {medic_id})"#
    )
    .statement()
    .await?;
    app.get("/dashboard/specialist-operations?view=local")
        .await
        .assert_redirect_to("/login");
    app.get("/dashboard/specialist_operation_recap_export.php")
        .await
        .assert_redirect_to("/login");
    app.get("/dashboard/specialist-operations?view=local")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .component("SpecialistOperations")
        .equals("records", 1)
        .equals("medics.0.dpjp_major", 1)
        .equals("medics.0.assistant_major", 1)
        .equals("medics.0.dpjp_minor", 0);
    app.get("/dashboard/specialist-operations/export?view=local")
        .acting_as(&medic)
        .await
        .assert_ok();
    app.get(&format!(
        "/dashboard/specialist-operations/medics/{medic_id}?search=Pasien"
    ))
    .acting_as(&medic)
    .await
    .assert_ok()
    .assert_inertia()
    .component("SpecialistOperationRecords")
    .equals("rows.0.role", "DPJP, Asisten")
    .equals("rows.0.title", "Operasi Mayor")
    .equals("rows.0.gender", "Perempuan")
    .equals("rows.0.doctor_position", "paramedic")
    .equals("rows.0.patient", "Pasien QA");
    db::query!(
        r#"INSERT INTO medical_records (patient_name,medical_result_html,operasi_type,visibility_scope,assistant_id)
        VALUES ('Pasien Lama QA','<p>QA</p>','minor','standard',{medic_id})"#
    )
    .statement()
    .await?;
    app.get("/dashboard/specialist-operations?view=local")
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("medics.0.assistant_minor", 1);
    app.get(&format!(
        "/dashboard/specialist-operations/medics/{medic_id}?search=Pasien%20Lama"
    ))
    .acting_as(&medic)
    .await
    .assert_ok()
    .assert_inertia()
    .equals("rows.0.role", "Asisten")
    .equals("rows.0.assistants", "Operations QA Medic");
    Ok(())
}

#[laravel::test]
async fn finding_report_creates_one_review_without_penalty(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Finding QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Medical Affair' WHERE id={manager.id}")
        .statement()
        .await?;
    let medic = create!(UserRh {
        full_name: "Finding QA Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let row=db::query!("INSERT INTO medical_records (patient_name,medical_result_html,operasi_type) VALUES ('QA Patient','QA','minor') RETURNING id").select_one().await?.unwrap();
    let record: i32 = row.try_get("id")?;
    let row=db::query!("INSERT INTO medical_record_validation_findings (medical_record_id,subject_user_id,rule_key,finding) VALUES ({record},{medic.id},'qa_rule','QA finding') RETURNING id").select_one().await?.unwrap();
    let id: i64 = row.try_get("id")?;
    app.post(&format!("/dashboard/specialist-operations/findings/{id}/report"))
        .acting_as(&medic)
        .json(json!({"reason":"QA review"}))
        .await
        .assert_forbidden();
    app.post(&format!("/dashboard/specialist-operations/findings/{id}/report"))
        .acting_as(&manager)
        .json(json!({"reason":"QA review"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "medical_record_validation_findings",
        json!({"id":id,"status":"reported"}),
    )
    .await;
    app.assert_database_has(
        "disciplinary_cases",
        json!({"subject_user_id":medic.id,"total_points":0,"status":"open"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn offline_validation_compares_citizen_ids_across_units_without_writing_other_units(
    app: Application,
) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Cross Unit Validation Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit-a"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Cross Unit Validation Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit-b"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Medical Affair' WHERE id IN ({manager.id},{other.id})")
        .statement()
        .await?;
    let first = db::query!("INSERT INTO medical_records (patient_name,patient_citizen_id,medical_result_html,operasi_type,visibility_scope,doctor_id,created_by) VALUES ('QA Alpha','CROSS12345','QA','minor','standard',{manager.id},{manager.id}) RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let second = db::query!("INSERT INTO medical_records (patient_name,patient_citizen_id,medical_result_html,operasi_type,visibility_scope,doctor_id,created_by) VALUES ('QA Beta','CROSS12345','QA','minor','standard',{other.id},{other.id}) RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    app.get("/dashboard/specialist-operations")
        .acting_as(&manager)
        .await
        .assert_ok();
    app.assert_database_has(
        "medical_record_validation_findings",
        json!({"medical_record_id":first,"rule_key":"citizen_id_duplicate","status":"pending"}),
    )
    .await;
    let count: i64 =
        db::query!("SELECT count(*) AS count FROM medical_record_validation_findings WHERE medical_record_id={second}")
            .select_one()
            .await?
            .unwrap()
            .try_get("count")?;
    assert_eq!(count, 0);
    app.get("/dashboard/specialist-operations")
        .acting_as(&other)
        .await
        .assert_ok();
    app.assert_database_has(
        "medical_record_validation_findings",
        json!({"medical_record_id":second,"rule_key":"citizen_id_duplicate","status":"pending"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn offline_validation_tracks_missing_fields_and_conflicting_ids(app: Application) -> laravel::Result<()> {
    let medic = create!(UserRh {
        full_name: "Validation QA Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Medical Affair' WHERE id={medic.id}")
        .statement()
        .await?;
    let medic_id = medic.id as i32;
    let first = db::query!(
        r#"INSERT INTO medical_records
        (patient_name, patient_citizen_id, medical_result_html, operasi_type, visibility_scope, doctor_id, created_by)
        VALUES ('QA Alpha','ABC12345','QA','minor','standard',{medic_id},{medic_id}) RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap();
    let first_id: i32 = first.try_get("id")?;
    db::query!(
        r#"INSERT INTO medical_records
        (patient_name, patient_citizen_id, medical_result_html, operasi_type, visibility_scope, doctor_id, created_by)
        VALUES ('QA Beta','ABC12345','QA','minor','standard',{medic_id},{medic_id})"#
    )
    .statement()
    .await?;
    app.get("/dashboard/specialist-operations")
        .acting_as(&medic)
        .await
        .assert_ok();
    app.assert_database_has(
        "medical_record_validation_findings",
        json!({
            "medical_record_id": first_id, "rule_key": "citizen_id_duplicate", "status": "pending"
        }),
    )
    .await;
    app.assert_database_has(
        "medical_record_validation_findings",
        json!({
            "medical_record_id": first_id, "rule_key": "field_missing_assistant_id", "status": "pending"
        }),
    )
    .await;
    db::query!("UPDATE medical_records SET patient_citizen_id='DIFFERENT99' WHERE id={first_id}")
        .statement()
        .await?;
    app.get("/dashboard/specialist-operations")
        .acting_as(&medic)
        .await
        .assert_ok();
    app.assert_database_has(
        "medical_record_validation_findings",
        json!({
            "medical_record_id": first_id, "rule_key": "citizen_id_duplicate", "status": "resolved"
        }),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn legacy_finding_actions_preserve_review_and_notice(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Legacy Finding Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit"
    })
    .await?;
    let medic = create!(UserRh {
        full_name: "Legacy Finding Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Other Finding Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "other-unit"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Medical Affair' WHERE id IN ({manager.id},{other.id})")
        .statement()
        .await?;
    let record = db::query!("INSERT INTO medical_records (patient_name,medical_result_html,operasi_type,doctor_id) VALUES ('QA Patient','QA','minor',{medic.id}) RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let mut ids = Vec::new();
    for key in ["qa_notice", "qa_ignore", "qa_report"] {
        let id = db::query!("INSERT INTO medical_record_validation_findings (medical_record_id,subject_user_id,rule_key,finding,recommendation) VALUES ({record},{medic.id},{key},'QA finding','QA recommendation') RETURNING id")
            .select_one().await?.unwrap().try_get::<i64>("id")?;
        ids.push(id);
    }
    let route = "/dashboard/specialist_operation_validation_action.php";
    app.post(route)
        .json(json!({"finding_id":ids[0],"action":"notice"}))
        .await
        .assert_status(401);
    app.post(route)
        .acting_as(&medic)
        .json(json!({"finding_id":ids[0],"action":"notice"}))
        .await
        .assert_forbidden();
    app.post(route)
        .acting_as(&other)
        .json(json!({"finding_id":ids[0],"action":"notice"}))
        .await
        .assert_status(404);
    app.post(route)
        .acting_as(&manager)
        .json(json!({"finding_id":ids[0],"action":"notice"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "medical_record_validation_findings",
        json!({"id":ids[0],"status":"notice_sent"}),
    )
    .await;
    app.assert_database_has(
        "user_inbox",
        json!({"user_id":medic.id,"type":"medical_record_validation"}),
    )
    .await;
    app.post(route)
        .acting_as(&manager)
        .json(json!({"finding_id":ids[1],"action":"ignore"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "medical_record_validation_findings",
        json!({"id":ids[1],"status":"ignored"}),
    )
    .await;
    app.post(route)
        .acting_as(&manager)
        .json(json!({"finding_id":ids[2],"action":"report","reporter_reason":"  "}))
        .await
        .assert_status(422);
    app.assert_database_has(
        "medical_record_validation_findings",
        json!({"id":ids[2],"status":"pending"}),
    )
    .await;
    app.post(route)
        .acting_as(&manager)
        .json(json!({"finding_id":ids[2],"action":"report","reporter_reason":"QA reason"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "medical_record_validation_findings",
        json!({"id":ids[2],"status":"reported"}),
    )
    .await;
    app.assert_database_has("disciplinary_cases", json!({"subject_user_id":medic.id,"total_points":0,"letter_status":"not_needed","case_name":format!("Tinjauan rekam medis #{record}")})).await;
    app.post(route)
        .acting_as(&manager)
        .json(json!({"finding_id":ids[2],"action":"report","reporter_reason":"QA reason"}))
        .await
        .assert_status(422);
    Ok(())
}

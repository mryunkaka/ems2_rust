use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn unconfigured_certificate_list_uses_legacy_paramedic_certificate(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Promotion Certificate QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id = user.id as i32;
    db::query!("UPDATE user_rh SET position='Paramedic',sertifikat_class_paramedic=NULL WHERE id={id}")
        .statement()
        .await?;
    db::query!(
        r#"INSERT INTO position_promotion_requirements
        (from_position,to_position,required_documents,is_active) VALUES ('paramedic','co_asst',NULL,1)
        ON CONFLICT (from_position,to_position) DO UPDATE SET required_documents=NULL,is_active=1"#
    )
    .statement()
    .await?;
    app.get("/dashboard/promotion-requests")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("eligibility.certificates.0.available", false);
    let input = json!({"to_position":"co_asst","operations":[]});
    app.post("/dashboard/promotion-requests")
        .acting_as(&user)
        .json(input.clone())
        .await
        .assert_status(422);
    db::query!("UPDATE user_rh SET sertifikat_class_paramedic='qa/certificate.jpg' WHERE id={id}")
        .statement()
        .await?;
    app.post("/dashboard/promotion-requests")
        .acting_as(&user)
        .json(input)
        .await
        .assert_redirect();
    app.assert_database_has(
        "position_promotion_requests",
        json!({"user_id":id,"from_position":"paramedic","to_position":"co_asst","status":"pending"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn trainee_application_checks_tenure_and_duplicates(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Promotion Trainee QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id = user.id as i32;
    db::query!("UPDATE user_rh SET position='Training',tanggal_masuk=(CURRENT_DATE-10) WHERE id={id}")
        .statement()
        .await?;
    db::query!(
        r#"INSERT INTO position_promotion_requirements
        (from_position,to_position,min_days_since_join,is_active) VALUES ('trainee','paramedic',7,1)
        ON CONFLICT (from_position,to_position) DO UPDATE SET min_days_since_join=7,is_active=1"#
    )
    .statement()
    .await?;
    let input = json!({"to_position":"paramedic","operations":[],"case_title":"","case_subject":""});
    app.post("/dashboard/promotion-requests")
        .acting_as(&user)
        .json(input.clone())
        .await
        .assert_redirect();
    app.assert_database_has(
        "position_promotion_requests",
        json!({"user_id":id,"from_position":"trainee","to_position":"paramedic","status":"pending"}),
    )
    .await;
    app.post("/dashboard/promotion-requests")
        .acting_as(&user)
        .json(input)
        .await
        .assert_status(422);
    Ok(())
}

#[laravel::test]
async fn co_assistant_application_requires_verified_operations_and_case_report(
    app: Application,
) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Promotion Co Assistant QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let doctor = create!(UserRh {
        full_name: "Promotion Doctor QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id = user.id as i32;
    let doctor_id = doctor.id as i32;
    db::query!(
        r#"UPDATE user_rh SET position='Co. Asst',sertifikat_class_co_asst='qa',
        sertifikat_operasi_kecil='qa',sertifikat_operasi_plastik='qa' WHERE id={id}"#
    )
    .statement()
    .await?;
    db::query!(r#"INSERT INTO position_promotion_requirements
        (from_position,to_position,min_operations_minor,min_operations_major,dpjp_minor,dpjp_major,required_documents,is_active)
        VALUES ('co_asst','general_practitioner',1,1,1,0,'sertifikat_medical_class,sertifikat_operasi_minor,sertifikat_operasi_plastik_basic',1)
        ON CONFLICT (from_position,to_position) DO UPDATE SET min_operations_minor=1,min_operations_major=1,
          dpjp_minor=1,dpjp_major=0,required_documents=EXCLUDED.required_documents,is_active=1"#).statement().await?;
    let minor = db::query!(
        r#"INSERT INTO medical_records (patient_name,medical_result_html,doctor_id,operasi_type,jenis_operasi)
        VALUES ('QA Patient Minor','QA',{id},'minor','QA Minor') RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i32>("id")?;
    let major = db::query!(
        r#"INSERT INTO medical_records (patient_name,medical_result_html,doctor_id,operasi_type,jenis_operasi)
        VALUES ('QA Patient Major','QA',{doctor_id},'major','QA Major') RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i32>("id")?;
    db::query!("INSERT INTO medical_record_assistants (medical_record_id,assistant_user_id) VALUES ({major},{id})")
        .statement()
        .await?;
    db::query!("UPDATE medical_records SET ktp_file_path='qa/ktp.jpg',mri_file_path='qa/mri.jpg' WHERE id={major}")
        .statement()
        .await?;
    app.get("/dashboard/promotion-requests")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("eligibility.operations.0.has_ktp", true)
        .equals("eligibility.operations.0.has_mri", true);
    let input = json!({"to_position":"general_practitioner","operations":[format!("{minor}:dpjp"),format!("{major}:assistant")],
        "case_title":"QA Case","case_subject":"QA case discussion"});
    let mut invalid = input.clone();
    invalid["operations"] = json!(["999999:dpjp"]);
    app.post("/dashboard/promotion-requests")
        .acting_as(&user)
        .json(invalid)
        .await
        .assert_status(422);
    let mut invalid = input.clone();
    invalid["case_title"] = json!("");
    app.post("/dashboard/promotion-requests")
        .acting_as(&user)
        .json(invalid)
        .await
        .assert_status(422);
    app.post("/dashboard/pengajuan_jabatan_action.php")
        .acting_as(&user)
        .form([
            ("to_position", "general_practitioner"),
            ("ops_medical_record_id[]", &minor.to_string()),
            ("ops_medical_record_id[]", &major.to_string()),
            ("ops_role[]", "dpjp"),
            ("ops_role[]", "assistant"),
            ("ops_level[]", "minor"),
            ("ops_level[]", "major"),
            ("case_title", "QA Case"),
            ("case_subject", "QA case discussion"),
        ])
        .await
        .assert_redirect();
    app.assert_database_has(
        "position_promotion_request_operations",
        json!({"medical_record_id":minor,"operation_role":"dpjp","procedure_name":"Operasi Minor"}),
    )
    .await;
    app.assert_database_has(
        "position_promotion_request_operations",
        json!({"medical_record_id":major,"operation_role":"assistant","procedure_name":"Operasi Mayor"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn approved_operations_are_not_reused_across_promotion_paths(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "QA Promotion Reuse",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id = user.id as i32;
    db::query!("UPDATE user_rh SET position='Co. Asst' WHERE id={id}")
        .statement()
        .await?;
    db::query!(
        r#"INSERT INTO position_promotion_requirements
        (from_position,to_position,min_operations_minor,min_operations_major,is_active)
        VALUES ('co_asst','general_practitioner',1,0,1)
        ON CONFLICT (from_position,to_position) DO UPDATE SET min_operations_minor=1,min_operations_major=0,
          dpjp_minor=1,dpjp_major=0,required_documents=NULL,is_active=1"#
    )
    .statement()
    .await?;
    let request = db::query!(
        r#"INSERT INTO position_promotion_requests
        (user_id,from_position,to_position,status,submitted_at)
        VALUES ({id},'paramedic','co_asst','approved',CURRENT_TIMESTAMP) RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i64>("id")?;
    let used = db::query!(
        r#"INSERT INTO medical_records
        (patient_name,medical_result_html,doctor_id,operasi_type)
        VALUES ('QA Used','QA',{id},'minor') RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i32>("id")?;
    let legacy = db::query!(
        r#"INSERT INTO medical_records
        (patient_name,medical_result_html,doctor_id,operasi_type)
        VALUES ('QA Legacy','QA',{id},'minor') RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i32>("id")?;
    let available = db::query!(
        r#"INSERT INTO medical_records
        (patient_name,medical_result_html,doctor_id,operasi_type)
        VALUES ('QA Available','QA',{id},'minor') RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i32>("id")?;
    db::query!(
        r#"INSERT INTO position_promotion_request_operations
        (request_id,patient_name,procedure_name,dpjp,operation_role,operation_level,medical_record_id)
        VALUES ({request},'QA Used','QA','QA','assistant','minor',{used}),
               ({request},'QA Legacy','QA','QA','dpjp','major',NULL)"#
    )
    .statement()
    .await?;
    assert_ne!(legacy, available);
    app.get("/dashboard/promotion-requests")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("PromotionRequests")
        .equals("eligibility.dpjp_minor", 1)
        .equals("eligibility.operations.0.id", available);
    Ok(())
}

#[laravel::test]
async fn promotion_candidates_respect_medical_record_unit_access(app: Application) -> laravel::Result<()> {
    let applicant = create!(UserRh {
        full_name: "Promotion Unit Applicant",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Promotion Other Unit Doctor",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "other"
    })
    .await?;
    let own = create!(UserRh {
        full_name: "Promotion Own Unit Doctor",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!(
        "UPDATE user_rh SET position='paramedic',sertifikat_class_paramedic='qa/cert.jpg' WHERE id={applicant.id}"
    )
    .statement()
    .await?;
    db::query!("INSERT INTO position_promotion_requirements (from_position,to_position,is_active) VALUES ('paramedic','co_asst',1) ON CONFLICT (from_position,to_position) DO UPDATE SET is_active=1")
        .statement().await?;
    let local = db::query!("INSERT INTO medical_records (patient_name,medical_result_html,doctor_id,operasi_type,jenis_operasi) VALUES ('QA Local','QA',{own.id},'minor','QA Procedure') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let foreign = db::query!("INSERT INTO medical_records (patient_name,medical_result_html,doctor_id,operasi_type) VALUES ('QA Other','QA',{other.id},'minor') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    db::query!("INSERT INTO medical_record_assistants (medical_record_id,assistant_user_id) VALUES ({local},{applicant.id}),({foreign},{applicant.id})")
        .statement().await?;
    app.get("/dashboard/promotion-requests")
        .acting_as(&applicant)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("eligibility.operations.0.id", local)
        .equals("eligibility.operations.0.procedure", "QA Procedure")
        .equals("eligibility.minor", 1);
    app.post("/dashboard/promotion-requests")
        .acting_as(&applicant)
        .json(json!({"to_position":"co_asst","operations":[format!("{foreign}:assistant")]}))
        .await
        .assert_status(422);
    Ok(())
}

#[laravel::test]
async fn configured_operation_thresholds_use_verified_records(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Promotion Threshold QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let doctor = create!(UserRh {
        full_name: "Promotion Threshold Doctor",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id = user.id as i32;
    db::query!("UPDATE user_rh SET position='paramedic',sertifikat_class_paramedic='qa' WHERE id={id}")
        .statement()
        .await?;
    db::query!("INSERT INTO position_promotion_requirements (from_position,to_position,min_operations_minor,min_operations_major,dpjp_minor,dpjp_major,required_documents,is_active) VALUES ('paramedic','co_asst',1,0,0,0,'sertifikat_medical_class',1) ON CONFLICT (from_position,to_position) DO UPDATE SET min_operations_minor=1,min_operations_major=0,dpjp_minor=0,dpjp_major=0,required_documents=EXCLUDED.required_documents,is_active=1")
        .statement().await?;
    let input = json!({"to_position":"co_asst","operations":[]});
    app.post("/dashboard/promotion-requests")
        .acting_as(&user)
        .json(input.clone())
        .await
        .assert_status(422);
    let record = db::query!("INSERT INTO medical_records (patient_name,medical_result_html,doctor_id,operasi_type) VALUES ('QA Threshold','QA',{doctor.id},'minor') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    db::query!("INSERT INTO medical_record_assistants (medical_record_id,assistant_user_id) VALUES ({record},{id})")
        .statement()
        .await?;
    app.post("/dashboard/promotion-requests")
        .acting_as(&user)
        .json(input)
        .await
        .assert_redirect();
    app.assert_database_has("position_promotion_requests", json!({"user_id":id,"status":"pending"}))
        .await;
    Ok(())
}

#[laravel::test]
async fn promotion_distinguishes_display_totals_from_legacy_minor_validation(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Promotion Mixed Role QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id = user.id as i32;
    db::query!("UPDATE user_rh SET position='co_asst',sertifikat_class_paramedic='qa' WHERE id={id}")
        .statement()
        .await?;
    db::query!(
        r#"INSERT INTO position_promotion_requirements
        (from_position,to_position,min_operations_minor,min_operations_major,dpjp_minor,dpjp_major,is_active)
        VALUES ('co_asst','general_practitioner',1,0,0,0,1)
        ON CONFLICT (from_position,to_position) DO UPDATE SET min_operations_minor=1,
          min_operations_major=0,dpjp_minor=0,dpjp_major=0,is_active=1"#
    )
    .statement()
    .await?;
    let record = db::query!(
        r#"INSERT INTO medical_records
        (patient_name,medical_result_html,doctor_id,operasi_type,jenis_operasi)
        VALUES ('QA Mixed Role','QA',{id},'minor','QA Minor') RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i32>("id")?;
    app.get("/dashboard/promotion-requests")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("eligibility.dpjp_minor", 1);
    let input = json!({"to_position":"general_practitioner","operations":[format!("{record}:dpjp")],
        "case_title":"QA Case","case_subject":"QA discussion"});
    app.post("/dashboard/promotion-requests")
        .acting_as(&user)
        .json(input.clone())
        .await
        .assert_status(422);
    let assistant_record = db::query!(
        r#"INSERT INTO medical_records
        (patient_name,medical_result_html,operasi_type)
        VALUES ('QA Assistant Minor','QA','minor') RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i32>("id")?;
    db::query!(
        "INSERT INTO medical_record_assistants (medical_record_id,assistant_user_id) VALUES ({assistant_record},{id})"
    )
    .statement()
    .await?;
    app.post("/dashboard/promotion-requests")
        .acting_as(&user)
        .json(input)
        .await
        .assert_redirect();
    app.assert_database_has(
        "position_promotion_request_operations",
        json!({"medical_record_id":record,"operation_role":"dpjp","operation_level":"minor"}),
    )
    .await;
    Ok(())
}

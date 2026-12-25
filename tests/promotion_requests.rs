use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn promotion_review_position_filter_uses_current_position(app: Application) -> laravel::Result<()> {
    let reviewer = create!(UserRh in "Executive" {
        full_name: "Promotion Filter Reviewer",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let applicant = create!(UserRh {
        full_name: "Promotion Filter Applicant",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let subject = applicant.id as i64;
    db::query!("UPDATE user_rh SET position='Paramedic' WHERE id={subject}")
        .statement()
        .await?;
    let id = db::query!("INSERT INTO position_promotion_requests (user_id,from_position,to_position,status,submitted_at) VALUES ({subject},'trainee','paramedic','approved',CURRENT_TIMESTAMP) RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    app.get("/dashboard/promotion-reviews?status=approved&position=paramedic")
        .acting_as(&reviewer)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("requests.0.id", id);
    app.get("/dashboard/promotion-reviews?status=approved&position=trainee")
        .acting_as(&reviewer)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("requests", json!([]));
    Ok(())
}

#[laravel::test]
async fn promotion_requests_are_scoped_to_owner_and_reviews_require_management(
    app: Application,
) -> laravel::Result<()> {
    let staff = create!(UserRh {
        full_name: "Promotion Request QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let manager = create!(UserRh in "Executive" {
        full_name: "Promotion Request QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let reviewer = create!(UserRh in "Medical Affair" {
        full_name: "Promotion QA Reviewer",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Interviewer & Trainer",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/dashboard/promotion-reviews")
        .acting_as(&reviewer)
        .await
        .assert_ok();
    let staff_id = staff.id as i64;
    db::query!("UPDATE user_rh SET position='Training', full_name='QA Person' WHERE id={staff_id}")
        .statement()
        .await?;
    let row = db::query!(
        r#"INSERT INTO position_promotion_requests
        (user_id, from_position, to_position, status, submitted_at)
        VALUES ({staff_id}, 'trainee', 'paramedic', 'pending', CURRENT_TIMESTAMP) RETURNING id"#
    )
    .select_one()
    .await?
    .expect("request inserted");
    let id: i64 = row.try_get("id")?;
    app.get("/dashboard/promotion-reviews")
        .header("Accept", "application/json")
        .acting_as(&staff)
        .await
        .assert_forbidden();
    app.get("/dashboard/promotion-requests")
        .acting_as(&staff)
        .await
        .assert_ok()
        .assert_inertia()
        .component("PromotionRequests")
        .equals("requests.0.id", id);
    app.get("/dashboard/promotion-reviews?status=pending&position=trainee")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("PromotionRequests")
        .equals("requests.0.id", id);
    app.get(&format!("/dashboard/promotion-requests/{id}"))
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("PromotionRequestDetail");
    app.get(&format!("/dashboard/promotion-requests/{id}"))
        .acting_as(&manager)
        .await
        .assert_ok();
    let decision = format!("/dashboard/promotion-requests/{id}/decision");
    app.post(&decision)
        .acting_as(&staff)
        .json(json!({"status":"approved","note":"QA review"}))
        .await
        .assert_forbidden();
    app.post("/dashboard/review_pengajuan_jabatan_action.php")
        .acting_as(&manager)
        .form([
            ("request_id", id.to_string().as_str()),
            ("action", "approve"),
            ("reviewer_note", "QA review"),
        ])
        .await
        .assert_redirect();
    app.assert_database_has(
        "position_promotion_requests",
        json!({"id":id,"status":"approved","reviewer_note":"QA review"}),
    )
    .await;
    app.assert_database_has(
        "user_rh",
        json!({ "id": staff_id, "position": "paramedic", "full_name": "QA Person, A. Md Kep" }),
    )
    .await;
    app.post(&decision)
        .acting_as(&manager)
        .json(json!({"status":"rejected","note":"Duplicate review"}))
        .await
        .assert_status(422);
    let delete = format!("/dashboard/promotion-requests/{id}/delete");
    app.post(&delete).acting_as(&staff).await.assert_forbidden();
    app.post(&delete).acting_as(&manager).await.assert_forbidden();
    let manager_id = manager.id as i32;
    db::query!("UPDATE user_rh SET division='Medical Affair' WHERE id={manager_id}")
        .statement()
        .await?;
    app.post("/dashboard/review_pengajuan_jabatan_action.php")
        .acting_as(&manager)
        .form([("request_id", id.to_string().as_str()), ("action", "delete")])
        .await
        .assert_redirect();
    Ok(())
}

#[laravel::test]
async fn promotion_review_accepts_an_empty_note_and_preserves_rejected_position(
    app: Application,
) -> laravel::Result<()> {
    let reviewer = create!(UserRh in "Executive" {
        full_name: "Promotion Optional Reviewer",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let applicant = create!(UserRh {
        full_name: "Promotion Optional Applicant",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let applicant_id = applicant.id as i64;
    db::query!("UPDATE user_rh SET position='paramedic' WHERE id={applicant_id}")
        .statement()
        .await?;
    let id = db::query!(
        "INSERT INTO position_promotion_requests (user_id,from_position,to_position,status,submitted_at)
        VALUES ({applicant_id},'paramedic','co_asst','pending',CURRENT_TIMESTAMP) RETURNING id"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i64>("id")?;
    app.post("/dashboard/review_pengajuan_jabatan_action.php")
        .acting_as(&reviewer)
        .form([
            ("request_id", id.to_string().as_str()),
            ("action", "reject"),
            ("reviewer_note", "  "),
        ])
        .await
        .assert_redirect();
    app.assert_database_has(
        "position_promotion_requests",
        json!({"id":id,"status":"rejected","reviewer_note":null}),
    )
    .await;
    app.assert_database_has("user_rh", json!({"id":applicant_id,"position":"paramedic"}))
        .await;
    Ok(())
}

#[laravel::test]
async fn promotion_detail_links_standard_records_and_names_reviewer(app: Application) -> laravel::Result<()> {
    let reviewer = create!(UserRh in "Executive" {
        full_name: "Promotion Document Reviewer",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let applicant = create!(UserRh {
        full_name: "Promotion Document Applicant",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let request_id = db::query!("INSERT INTO position_promotion_requests (user_id,from_position,to_position,status,reviewed_by,submitted_at) VALUES ({applicant.id},'paramedic','co_asst','approved',{reviewer.id},CURRENT_TIMESTAMP) RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    let record_id = db::query!("INSERT INTO medical_records (patient_name,medical_result_html,operasi_type,visibility_scope,created_by,record_code) VALUES ('QA Patient','QA','minor','standard',{reviewer.id},'QA-PROMOTION-RECORD') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    db::query!("INSERT INTO position_promotion_request_operations (request_id,patient_name,procedure_name,dpjp,operation_role,operation_level,medical_record_id) VALUES ({request_id},'QA Patient','QA Procedure','QA Doctor','assistant','minor',{record_id})")
        .statement().await?;
    app.get(&format!("/dashboard/promotion-requests/{request_id}"))
        .acting_as(&reviewer)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("request.reviewed_by_name", "Promotion Document Reviewer")
        .equals("operations.0.medical_record_id", record_id)
        .equals("operations.0.record_code", "QA-PROMOTION-RECORD");
    Ok(())
}

#[laravel::test]
async fn promotion_review_formats_names_and_scopes_document_links(app: Application) -> laravel::Result<()> {
    let reviewer = create!(UserRh in "Executive" {
        full_name: "Promotion Document Reviewer",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let applicant = create!(UserRh {
        full_name: "dr. QA Person, S. Ked specialist",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Other Unit Doctor",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    let subject = applicant.id as i64;
    db::query!("UPDATE user_rh SET position='paramedic' WHERE id={subject}")
        .statement()
        .await?;
    let request = db::query!("INSERT INTO position_promotion_requests (user_id,from_position,to_position,status,submitted_at) VALUES ({subject},'paramedic','co_asst','pending',CURRENT_TIMESTAMP) RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    let local = db::query!("INSERT INTO medical_records (patient_name,medical_result_html,doctor_id,operasi_type,ktp_file_path,mri_file_path) VALUES ('QA Local','QA',{subject},'minor','medical_records/ktp/qa.jpg','medical_records/mri/qa.jpg') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let foreign = db::query!("INSERT INTO medical_records (patient_name,medical_result_html,doctor_id,operasi_type,ktp_file_path) VALUES ('QA Foreign','QA',{other.id},'minor','medical_records/ktp/other.jpg') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    db::query!("INSERT INTO position_promotion_request_operations (request_id,patient_name,medical_record_id,sort_order,procedure_name,dpjp) VALUES ({request},'QA Local',{local},1,'QA Procedure','QA Doctor'),({request},'QA Foreign',{foreign},2,'QA Procedure','QA Doctor')")
        .statement().await?;
    app.get(&format!("/dashboard/promotion-requests/{request}"))
        .acting_as(&reviewer)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("operations.0.medical_record_id", local)
        .equals("operations.0.has_ktp", true)
        .equals("operations.0.has_mri", true)
        .equals("operations.1.medical_record_id", json!(null))
        .equals("operations.1.has_ktp", false);
    app.post(&format!("/dashboard/promotion-requests/{request}/decision"))
        .acting_as(&reviewer)
        .json(json!({"status":"approved"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "user_rh",
        json!({"id":subject,"position":"co_asst","full_name":"QA Person, S. Ked"}),
    )
    .await;
    Ok(())
}

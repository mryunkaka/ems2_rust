use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn candidate_export_handles_recomputed_answers_and_interview_lock(app: Application) -> laravel::Result<()> {
    let director = create!(UserRh in "Human Resource" {
        full_name: "Export QA Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let candidate = db::query!(
        r#"INSERT INTO medical_applicants
        (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status)
        VALUES ('Export QA Candidate',25,'123','ya','ya','medical_candidate','interview') RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i32>("id")?;
    let answers = r#"{"1":"ya","2":"tidak"}"#;
    db::query!(
        r#"INSERT INTO ai_test_results (applicant_id,answers_json,duration_seconds,score_total,decision)
        VALUES ({candidate},{answers},120,12,'consider')"#
    )
    .statement()
    .await?;
    db::query!(
        r#"INSERT INTO applicant_interview_results
        (applicant_id,total_hr,average_score,final_grade,ml_confidence,is_locked)
        VALUES ({candidate},1,80,'baik',90,0)"#
    )
    .statement()
    .await?;
    app.get("/dashboard/candidates/export?range=all")
        .acting_as(&director)
        .await
        .assert_ok();
    app.get("/dashboard/candidates_export.php")
        .acting_as(&director)
        .await
        .assert_ok();
    db::query!("UPDATE applicant_interview_results SET is_locked=1 WHERE applicant_id={candidate}")
        .statement()
        .await?;
    app.get("/dashboard/candidates/export?range=all")
        .acting_as(&director)
        .await
        .assert_ok();
    Ok(())
}

#[laravel::test]
async fn recruitment_candidates_enforce_permissions_and_transitions(app: Application) -> laravel::Result<()> {
    let director = create!(UserRh in "Human Resource" {
        full_name: "Recruitment QA Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Recruitment QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let row=db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('QA Candidate',25,'123','ya','ya','assistant_manager','ai_completed') RETURNING id")
        .select_one().await?.unwrap();
    let id: i32 = row.try_get("id")?;
    app.get("/dashboard/candidates").await.assert_redirect_to("/login");
    app.get("/dashboard/candidates")
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get("/dashboard/candidates/export?range=4")
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get("/dashboard/candidates_export.php")
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get("/dashboard/candidates/export?range=4")
        .acting_as(&director)
        .await
        .assert_ok();
    app.get("/dashboard/assistant-manager-candidates/export?range=all")
        .acting_as(&director)
        .await
        .assert_ok();
    app.get("/dashboard/candidates")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .component("RecruitmentCandidates");
    app.get("/dashboard/assistant-manager-candidates")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .component("RecruitmentCandidates");
    let url = format!("/dashboard/assistant-manager-candidates/{id}/decision");
    app.post(&url)
        .acting_as(&director)
        .json(json!({"action":"proceed"}))
        .await
        .assert_redirect();
    app.assert_database_has("medical_applicants", json!({"id":id,"status":"interview"}))
        .await;
    app.post(&url)
        .acting_as(&director)
        .json(json!({"action":"finish"}))
        .await
        .assert_status(422);
    Ok(())
}

#[laravel::test]
async fn source_export_is_invalidated_when_candidate_changes(_app: Application) -> laravel::Result<()> {
    let id = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Export QA',25,'123','ya','ya','medical_candidate','interview') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    db::query!("INSERT INTO candidate_source_exports (applicant_id,status_label,ai_decision_label,outcome_and_interviewer) VALUES ({id},'Interview','Consider','Consider')")
        .statement().await?;
    db::query!("UPDATE medical_applicants SET status='final_review' WHERE id={id}")
        .statement()
        .await?;
    let current = db::query!("SELECT is_current FROM candidate_source_exports WHERE applicant_id={id}")
        .select_one()
        .await?
        .unwrap()
        .try_get::<bool>("is_current")?;
    assert!(!current);
    db::query!("UPDATE candidate_source_exports SET is_current=true WHERE applicant_id={id}")
        .statement()
        .await?;
    let answers = "{}";
    db::query!("INSERT INTO ai_test_results (applicant_id,answers_json,score_total) VALUES ({id},{answers},75.25)")
        .statement()
        .await?;
    let current = db::query!("SELECT is_current FROM candidate_source_exports WHERE applicant_id={id}")
        .select_one()
        .await?
        .unwrap()
        .try_get::<bool>("is_current")?;
    assert!(!current);
    Ok(())
}

#[laravel::test]
async fn legacy_candidate_actions_finish_and_record_ai_rejection(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Candidate Actions QA Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Candidate Actions QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Candidate Actions QA',25,'123','ya','ya','medical_candidate','ai_completed') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let path = "/dashboard/candidates.php";
    app.post(path).await.assert_redirect_to("/login");
    app.post(path)
        .acting_as(&staff)
        .json(json!({"applicant_id":id,"ai_decision":"reject"}))
        .await
        .assert_forbidden();
    app.post(path)
        .acting_as(&manager)
        .json(json!({"applicant_id":id,"ai_decision":"proceed"}))
        .await
        .assert_redirect();
    app.post(path)
        .acting_as(&manager)
        .json(json!({"applicant_id":id,"finish_interview":"1"}))
        .await
        .assert_status(422);
    let criterion = db::query!("INSERT INTO interview_criteria (code,label,weight,is_active,recruitment_type) VALUES ('legacy_actions_qa','QA',1,1,'medical_candidate') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    for reviewer in [manager.id, staff.id] {
        db::query!("INSERT INTO applicant_interview_scores (applicant_id,hr_id,criteria_id,score) VALUES ({id},{reviewer},{criterion},4)").statement().await?;
    }
    app.post(path)
        .acting_as(&manager)
        .json(json!({"applicant_id":id,"finish_interview":"1"}))
        .await
        .assert_redirect();
    app.assert_database_has("medical_applicants", json!({"id":id,"status":"final_review"}))
        .await;
    app.assert_database_has(
        "applicant_interview_results",
        json!({"applicant_id":id,"is_locked":1,"total_hr":2}),
    )
    .await;
    let native = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Native Finish QA',25,'123','ya','ya','medical_candidate','interview') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let assistant = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Assistant Finish QA',25,'123','ya','ya','assistant_manager','interview') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let finish = json!({"action":"finish"});
    let native_path = format!("/dashboard/candidates/{native}/decision");
    app.post(&native_path)
        .acting_as(&staff)
        .json(finish.clone())
        .await
        .assert_forbidden();
    app.post(&native_path)
        .acting_as(&manager)
        .json(finish.clone())
        .await
        .assert_status(422);
    app.post(format!("/dashboard/candidates/{assistant}/decision"))
        .acting_as(&manager)
        .json(finish.clone())
        .await
        .assert_status(404);
    for reviewer in [manager.id, staff.id] {
        db::query!("INSERT INTO applicant_interview_scores (applicant_id,hr_id,criteria_id,score) VALUES ({native},{reviewer},{criterion},4)").statement().await?;
    }
    app.post(&native_path)
        .acting_as(&manager)
        .json(finish)
        .await
        .assert_redirect_to("/dashboard/candidates");
    app.assert_database_has("medical_applicants", json!({"id":native,"status":"final_review"}))
        .await;
    app.assert_database_has(
        "applicant_interview_results",
        json!({"applicant_id":native,"is_locked":1,"total_hr":2}),
    )
    .await;
    let rejected = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Rejected Actions QA',25,'123','ya','ya','medical_candidate','ai_completed') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    app.post(path)
        .acting_as(&manager)
        .json(json!({"applicant_id":rejected,"ai_decision":"reject"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "applicant_final_decisions",
        json!({"applicant_id":rejected,"system_result":"tidak_lolos","final_result":"tidak_lolos"}),
    )
    .await;
    app.post(path)
        .acting_as(&manager)
        .json(json!({"applicant_id":rejected,"ai_decision":"reject"}))
        .await
        .assert_status(422);
    Ok(())
}

#[laravel::test]
async fn legacy_recruitment_portal_preserves_batch_and_checks_division(app: Application) -> laravel::Result<()> {
    let hr = create!(UserRh in "Human Resource" {
        full_name: "Portal QA HR",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Head Manager",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh in "Human Resource" {
        full_name: "Portal QA Other",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Human Resource' WHERE id={hr.id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET division='Medis' WHERE id={other.id}")
        .statement()
        .await?;
    db::query!("INSERT INTO recruitment_portal_settings (id,track,is_open,current_batch) VALUES (1,'medical_candidate',1,7) ON CONFLICT (track) DO UPDATE SET current_batch=7").statement().await?;
    let input =
        json!({"save_recruitment_portal_settings":"1","portal_status":"close","closed_message":"  Tutup sementara  "});
    app.post("/dashboard/candidates.php")
        .acting_as(&other)
        .json(input.clone())
        .await
        .assert_forbidden();
    app.post("/dashboard/candidates.php")
        .acting_as(&hr)
        .json(input)
        .await
        .assert_redirect();
    app.assert_database_has("recruitment_portal_settings", json!({"track":"medical_candidate","is_open":0,"closed_message":"Tutup sementara","current_batch":7,"updated_by_user_id":hr.id})).await;
    app.post("/dashboard/candidates.php")
        .acting_as(&hr)
        .json(json!({"save_recruitment_portal_settings":"1","portal_status":"invalid"}))
        .await
        .assert_status(422);
    app.post("/dashboard/candidates.php")
        .acting_as(&hr)
        .json(json!({"save_recruitment_portal_settings":"1","portal_status":"open","closed_message":"  "}))
        .await
        .assert_redirect();
    app.assert_database_has("recruitment_portal_settings", json!({"track":"medical_candidate","is_open":1,"current_batch":7,"closed_message":"Pendaftaran Medis Roxwood saat ini belum dibuka. Silakan menunggu informasi selanjutnya."})).await;
    Ok(())
}

#[laravel::test]
async fn legacy_candidate_override_and_delete_protect_linked_records(app: Application) -> laravel::Result<()> {
    let hr = create!(UserRh in "Human Resource" {
        full_name: "Decision QA HR",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Head Manager",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Decision QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Human Resource' WHERE id={hr.id}")
        .statement()
        .await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,citizen_id,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Decision QA Candidate','QADECISION',25,'123','ya','ya','medical_candidate','rejected') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    db::query!("INSERT INTO applicant_final_decisions (applicant_id,system_result,final_result,decided_by) VALUES ({id},'tidak_lolos','tidak_lolos','QA')").statement().await?;
    let path = "/dashboard/candidates.php";
    let approval = json!({"override_rejected_candidate":"1","applicant_id":id,"target_final_result":"lolos","override_reason":"Review ulang","recommended_position":"paramedic","recommended_batch":3});
    app.post(path)
        .acting_as(&staff)
        .json(approval.clone())
        .await
        .assert_forbidden();
    app.post(path).acting_as(&hr).json(approval).await.assert_redirect();
    let account = db::query!("SELECT linked_user_id FROM applicant_final_decisions WHERE applicant_id={id}")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i32>("linked_user_id")?;
    db::query!(
        "INSERT INTO user_farmasi_sessions (user_id,medic_name,session_start) VALUES ({account},'QA',CURRENT_TIMESTAMP)"
    )
    .statement()
    .await?;
    let rejection = json!({"override_rejected_candidate":"1","applicant_id":id,"target_final_result":"tidak_lolos","override_reason":"Review ulang"});
    app.post(path)
        .acting_as(&hr)
        .json(rejection.clone())
        .await
        .assert_status(422);
    app.post(path)
        .acting_as(&hr)
        .json(json!({"delete_candidate_permanently":"1","applicant_id":id}))
        .await
        .assert_status(422);
    db::query!("DELETE FROM user_farmasi_sessions WHERE user_id={account}")
        .statement()
        .await?;
    app.post(path).acting_as(&hr).json(rejection).await.assert_redirect();
    let account_count = db::query!("SELECT count(*) AS n FROM user_rh WHERE id={account}")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i64>("n")?;
    assert_eq!(account_count, 0);
    app.assert_database_has(
        "applicant_final_decisions",
        json!({"applicant_id":id,"final_result":"tidak_lolos","linked_user_id":null}),
    )
    .await;
    app.post(path)
        .acting_as(&hr)
        .json(json!({"delete_candidate_permanently":"1","applicant_id":id}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "candidate_action_audits",
        json!({"applicant_id":id,"action":"delete_candidate"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn candidate_list_filters_before_pagination_and_preserves_old_records(app: Application) -> laravel::Result<()> {
    use laravel::db;
    let user = create!(UserRh in "Human Resource" {
        full_name: "Filter QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status,created_at) SELECT 'Filter QA ' || n,25,'filter-' || n,'ya','ya','medical_candidate','ai_completed',CURRENT_TIMESTAMP FROM generate_series(1,30) n")
        .statement().await?;
    db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status,created_at) VALUES ('Filter QA old',25,'filter-old','ya','ya','medical_candidate','rejected','2020-01-03 12:00:00+07')")
        .statement().await?;
    app.get("/dashboard/candidates?range=4&per_page=25&search=Filter%20QA")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("total", 30)
        .has_count("candidates", 25)
        .equals("filters.page", 1);
    app.get("/dashboard/candidates?range=4&per_page=25&search=Filter%20QA&page=2")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("total", 30)
        .has_count("candidates", 5);
    app.get("/dashboard/candidates?range=custom&from=2020-01-01&to=2020-01-31&status=rejected&search=Filter%20QA")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("total", 1)
        .equals("candidates.0.name", "Filter QA old");
    app.get("/dashboard/candidates?range=all&search=Filter%20QA")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("total", 31);
    Ok(())
}

#[laravel::test]
async fn assistant_candidates_keep_latest_citizen_before_batch_filtering(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh in "Human Resource" {
        full_name: "Assistant List QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("INSERT INTO recruitment_portal_settings (id,track,is_open,current_batch) VALUES (2,'assistant_manager',1,6) ON CONFLICT (track) DO UPDATE SET current_batch=6")
        .statement().await?;
    db::query!("INSERT INTO medical_applicants (ic_name,citizen_id,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status,ga_batch,created_at) VALUES ('List QA old','QACITIZEN',25,'123','ya','ya','assistant_manager','submitted',3,CURRENT_TIMESTAMP),('List QA new','QACITIZEN',25,'123','ya','ya','assistant_manager','submitted',4,CURRENT_TIMESTAMP),('List QA other','QAOTHER',25,'123','ya','ya','assistant_manager','submitted',2,CURRENT_TIMESTAMP)")
        .statement().await?;
    app.get("/dashboard/assistant-manager-candidates?batch=0&search=List%20QA")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("total", 2)
        .equals("available_batches", json!([6, 4, 2]))
        .equals("candidates.0.name", "List QA new")
        .equals("candidates.1.name", "List QA other");
    app.get("/dashboard/assistant-manager-candidates?batch=3&search=List%20QA")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("total", 0);
    Ok(())
}

#[laravel::test]
async fn assistant_list_shows_locked_combined_score_and_ai_decision(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh in "Human Resource" {
        full_name: "Assistant Score QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status,ga_batch) VALUES ('Score List QA',25,'123','ya','ya','assistant_manager','final_review',1) RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let answers = "{}";
    db::query!("INSERT INTO ai_test_results (applicant_id,answers_json,duration_seconds,score_total,decision) VALUES ({id},{answers},120,70,'recommended')")
        .statement()
        .await?;
    db::query!("INSERT INTO applicant_interview_results (applicant_id,total_hr,average_score,final_grade,ml_confidence,is_locked) VALUES ({id},2,80,'baik',90,1)").statement().await?;
    app.get("/dashboard/assistant-manager-candidates?batch=1&search=Score%20List%20QA")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("candidates.0.combined_score", 78.0)
        .equals("candidates.0.result", "recommended")
        .equals("candidates.0.batch", 1);
    db::query!("UPDATE applicant_interview_results SET is_locked=0 WHERE applicant_id={id}")
        .statement()
        .await?;
    app.get("/dashboard/assistant-manager-candidates?batch=1&search=Score%20List%20QA")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("candidates.0.combined_score", serde_json::Value::Null);
    Ok(())
}

#[laravel::test]
async fn medical_candidate_list_shows_interview_preview_until_locked(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh in "Human Resource" {
        full_name: "Medical Preview QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Medical Preview Candidate',25,'123','ya','ya','medical_candidate','interview') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let answers = "{}";
    db::query!("INSERT INTO ai_test_results (applicant_id,answers_json,duration_seconds,score_total,decision) VALUES ({id},{answers},120,70,'recommended')").statement().await?;
    db::query!("INSERT INTO applicant_interview_results (applicant_id,total_hr,average_score,final_grade,ml_confidence,is_locked) VALUES ({id},1,80,'baik',90,0)").statement().await?;
    app.get("/dashboard/candidates?range=all&search=Medical%20Preview%20Candidate")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("candidates.0.combined_score", serde_json::Value::Null)
        .equals("candidates.0.combined_preview", false);
    let criterion = db::query!("INSERT INTO interview_criteria (code,label,weight,is_active,recruitment_type) VALUES ('qa_list_preview','QA',1,1,'medical_candidate') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    db::query!("INSERT INTO applicant_interview_scores (applicant_id,hr_id,criteria_id,score) VALUES ({id},{user.id},{criterion},4)")
        .statement()
        .await?;
    app.get("/dashboard/candidates?range=all&search=Medical%20Preview%20Candidate")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("candidates.0.combined_score", 78.0)
        .equals("candidates.0.combined_preview", true);
    db::query!("UPDATE applicant_interview_results SET is_locked=1 WHERE applicant_id={id}")
        .statement()
        .await?;
    app.get("/dashboard/candidates?range=all&search=Medical%20Preview%20Candidate")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("candidates.0.combined_score", 78.0)
        .equals("candidates.0.combined_preview", false);
    Ok(())
}

#[laravel::test]
async fn portal_updates_use_track_when_ids_are_swapped(app: Application) -> laravel::Result<()> {
    let hr = create!(UserRh in "Human Resource" {
        full_name: "Portal Swapped QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Head Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Human Resource' WHERE id={hr.id}")
        .statement()
        .await?;
    db::query!("INSERT INTO recruitment_portal_settings (id,track,is_open,current_batch) VALUES (1,'assistant_manager',1,6),(7,'medical_candidate',1,9)")
        .statement().await?;
    app.post("/dashboard/candidates.php")
        .acting_as(&hr)
        .json(json!({"save_recruitment_portal_settings":"1","portal_status":"close","closed_message":"Ditutup"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "recruitment_portal_settings",
        json!({"id":7,"track":"medical_candidate","is_open":0,"current_batch":9}),
    )
    .await;
    app.post("/dashboard/assistant_manager_candidates.php").acting_as(&hr)
        .json(json!({"save_ga_recruitment_portal_settings":"1","portal_status":"close","closed_message":"Ditutup GA","current_batch":8}))
        .await.assert_redirect();
    app.assert_database_has(
        "recruitment_portal_settings",
        json!({"id":1,"track":"assistant_manager","is_open":0,"current_batch":8}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn portal_creation_uses_an_available_id(app: Application) -> laravel::Result<()> {
    let hr = create!(UserRh in "Human Resource" {
        full_name: "Portal Available QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Head Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Human Resource' WHERE id={hr.id}")
        .statement()
        .await?;
    db::query!(
        "INSERT INTO recruitment_portal_settings (id,track,is_open,current_batch) VALUES (1,'assistant_manager',1,6)"
    )
    .statement()
    .await?;
    app.post("/dashboard/candidates.php")
        .acting_as(&hr)
        .json(json!({"save_recruitment_portal_settings":"1","portal_status":"open"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "recruitment_portal_settings",
        json!({"id":1,"track":"assistant_manager","current_batch":6}),
    )
    .await;
    app.assert_database_has(
        "recruitment_portal_settings",
        json!({"id":2,"track":"medical_candidate","current_batch":1}),
    )
    .await;
    Ok(())
}

use app::jobs::interview_questions::PrepareInterview;
use app::models::UserRh;
use laravel::db;
mod support;

use laravel::queue;
use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn candidate_source_interviews_are_read_only_and_identity_bound(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Interview History Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood",
        citizen_id: "REVIEW-QA"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Interview History Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,citizen_id,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status)
      VALUES ('History QA','CANDIDATE-QA',25,'123','ya','ya','medical_candidate','accepted') RETURNING id")
      .select_one().await?.unwrap().try_get::<i32>("id")?;
    let data =
        json!({"questions":[{"question_key":"qa","question_text":"Question QA","score":4}],"scores":[]}).to_string();
    db::query!(r#"INSERT INTO ems2_interview_history_snapshots
      (applicant_id,reviewer_id,applicant_fingerprint,reviewer_fingerprint,source_data)
      SELECT a.id,u.id,
        md5(concat_ws(chr(31),coalesce(a.ic_name::text,''),coalesce(a.citizen_id::text,''),coalesce(a.recruitment_type::text,''),
          coalesce(a.target_role::text,''),coalesce(a.ga_batch::text,''),coalesce(a.motivation::text,''),
          coalesce(a.work_principle::text,''),coalesce(a.ic_phone::text,''))),
        md5(concat_ws(chr(31),coalesce(u.full_name::text,''),coalesce(u.citizen_id::text,''),coalesce(u.unit_code::text,''))),
        {data}::jsonb
      FROM medical_applicants a CROSS JOIN user_rh u WHERE a.id={id} AND u.id={manager.id}"#)
      .statement().await?;
    let path = format!("/dashboard/candidate-details/{id}");
    app.get(&path)
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_status(403);
    app.get(&path)
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("source_interviews.0.data.questions.0.question_text", "Question QA");
    db::query!("UPDATE medical_applicants SET citizen_id='CHANGED-QA' WHERE id={id}")
        .statement()
        .await?;
    app.get(&path)
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("source_interviews", json!([]));
    Ok(())
}

async fn decision_assessment(id: i32, assistant: bool) -> laravel::Result<()> {
    let fixture: serde_json::Value = serde_json::from_str(if assistant {
        include_str!("fixtures/candidate-decision-assistant.json")
    } else {
        include_str!("fixtures/candidate-decision-medical.json")
    })?;
    let answers = fixture["answers"].to_string();
    let duration = fixture["duration"].as_i64().unwrap() as i32;
    db::query!(
        "INSERT INTO ai_test_results (applicant_id,answers_json,duration_seconds,score_total,decision)
      VALUES ({id},{answers},{duration},1,'not_recommended')"
    )
    .statement()
    .await?;
    Ok(())
}

#[laravel::test]
async fn legacy_candidate_detail_audit_works_after_interview_and_preserves_flags(
    app: Application,
) -> laravel::Result<()> {
    let _http = laravel::http::client::fake().with("generativelanguage.googleapis.com/*",
        json!({"candidates":[{"content":{"parts":[{"text":"{\"realistic\":true,\"penalty\":4,\"note\":\"Ditinjau\"}"}]}}]}));
    let queue = queue::fake();
    let manager = create!(UserRh in "Human Resource" {
        full_name: "QA Detail Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Interviewer & Trainer",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "QA Detail Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('QA Detail',25,'123','ya','ya','medical_candidate','accepted') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let flags = json!({"bias":["qa"],"ai_audit":{"realistic":false,"penalty":8,"note":"Lama"}}).to_string();
    let answers = json!({"1":"ya"}).to_string();
    db::query!("INSERT INTO ai_test_results (applicant_id,answers_json,score_total,risk_flags) VALUES ({id},{answers},80,{flags})").statement().await?;
    db::query!("INSERT INTO system_ai_settings (provider,is_enabled,gemini_api_key) VALUES ('gemini',1,'qa-key')")
        .statement()
        .await?;
    let path = format!("/dashboard/candidate_detail.php?id={id}");
    let fields = [("regenerate_ai_audit", "1")];
    app.post(&path).acting_as(&staff).form(fields).await.assert_status(403);
    app.post(&path)
        .acting_as(&manager)
        .form(fields)
        .await
        .assert_redirect_to(&format!("/dashboard/candidate-details/{id}"));
    queue.assert_pushed_times::<PrepareInterview>(1);
    let request_id = db::query!("SELECT id FROM system_ai_request_queue WHERE requester_id={manager.id} AND job_type='candidate_interview_prepare'")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    PrepareInterview {
        request_id,
        applicant_id: id,
        interviewer_id: manager.id as i32,
    }
    .handle()
    .await?;
    let raw: String = db::query!("SELECT risk_flags FROM ai_test_results WHERE applicant_id={id}")
        .select_one()
        .await?
        .unwrap()
        .try_get("risk_flags")?;
    let saved: serde_json::Value = serde_json::from_str(&raw)?;
    assert_eq!(saved["bias"], json!(["qa"]));
    assert_eq!(saved["ai_audit"]["penalty"], 4);
    Ok(())
}

#[laravel::test]
async fn candidate_detail_is_read_only_and_legacy_links_resolve(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Detail QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Detail QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Detail QA Candidate',25,'123','ya','ya','medical_candidate','interview') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    app.get(&format!("/dashboard/candidate_detail.php?id={id}"))
        .acting_as(&manager)
        .await
        .assert_redirect_to(&format!("/dashboard/candidate-details/{id}"));
    app.get(&format!("/dashboard/candidate_interview_multi.php?id={id}"))
        .acting_as(&manager)
        .await
        .assert_redirect_to(&format!("/dashboard/candidate-interviews/{id}"));
    app.get(&format!("/dashboard/candidate-details/{id}"))
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_status(403);
    app.get(&format!("/dashboard/candidate-details/{id}"))
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("CandidateDetail")
        .equals("candidate.name", "Detail QA Candidate");
    let jobs =
        db::query!("SELECT count(*) AS n FROM system_ai_request_queue WHERE job_type='candidate_interview_prepare'")
            .select_one()
            .await?
            .unwrap()
            .try_get::<i64>("n")?;
    assert_eq!(jobs, 0);
    app.get("/dashboard/document_view.php?id=17&q=hello%20world")
        .acting_as(&manager)
        .await
        .assert_redirect_to("/dashboard/documents/17?q=hello+world");
    app.get("/dashboard/event_participants.php?event_id=8")
        .acting_as(&manager)
        .await
        .assert_redirect_to("/dashboard/events/8/participants");
    app.get("/dashboard/forensic_medical_records.php")
        .acting_as(&manager)
        .await
        .assert_redirect_to("/dashboard/forensic/medical-create");
    Ok(())
}

#[laravel::test]
async fn failed_candidate_audit_keeps_previous_result(_app: Application) -> laravel::Result<()> {
    let _http = laravel::http::client::fake().with("generativelanguage.googleapis.com/*", 401);
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Audit Failure QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Audit Failure',25,'123','ya','ya','medical_candidate','interview') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let flags = json!({"bias":[],"ai_audit":{"realistic":true,"penalty":2,"note":"Tersimpan"}}).to_string();
    let answers = "{}";
    db::query!("INSERT INTO ai_test_results (applicant_id,answers_json,score_total,risk_flags) VALUES ({id},{answers},80,{flags})").statement().await?;
    db::query!("INSERT INTO system_ai_settings (provider,is_enabled,gemini_api_key) VALUES ('gemini',1,'qa-key')")
        .statement()
        .await?;
    assert!(!app::jobs::candidate_audit::generate(id, manager.id as i32, true).await?);
    let saved: String = db::query!("SELECT risk_flags FROM ai_test_results WHERE applicant_id={id}")
        .select_one()
        .await?
        .unwrap()
        .try_get("risk_flags")?;
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&saved)?,
        serde_json::from_str::<serde_json::Value>(&flags)?
    );
    Ok(())
}

#[laravel::test]
async fn candidate_audit_regeneration_preserves_other_flags(app: Application) -> laravel::Result<()> {
    let _http = laravel::http::client::fake().with("generativelanguage.googleapis.com/*",
        json!({"candidates":[{"content":{"parts":[{"text":"{\"realistic\":true,\"penalty\":4,\"note\":\"Pola ditinjau\"}"}]}}]}));
    let queue = queue::fake();
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Audit QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Audit Candidate',25,'123','ya','ya','medical_candidate','interview') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let flags = json!({"bias":["qa"],"ai_audit":{"realistic":false,"penalty":8,"note":"Lama"}}).to_string();
    let answers = json!({"1":"ya"}).to_string();
    db::query!("INSERT INTO ai_test_results (applicant_id,answers_json,score_total,risk_flags) VALUES ({id},{answers},80,{flags})").statement().await?;
    db::query!("INSERT INTO system_ai_settings (provider,is_enabled,gemini_api_key) VALUES ('gemini',1,'qa-key')")
        .statement()
        .await?;
    let url = format!("/dashboard/candidate-interviews/{id}/audit");
    app.post(&url).acting_as(&manager).await.assert_redirect();
    app.post(&url).acting_as(&manager).await.assert_redirect();
    queue.assert_pushed_times::<PrepareInterview>(1);
    let request_id = db::query!("SELECT id FROM system_ai_request_queue WHERE requester_id={manager.id} AND job_type='candidate_interview_prepare'")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    PrepareInterview {
        request_id,
        applicant_id: id,
        interviewer_id: manager.id as i32,
    }
    .handle()
    .await?;
    let row = db::query!("SELECT risk_flags,score_total::text AS score FROM ai_test_results WHERE applicant_id={id}")
        .select_one()
        .await?
        .unwrap();
    let saved: serde_json::Value = serde_json::from_str(&row.try_get::<String>("risk_flags")?)?;
    assert_eq!(saved["bias"], json!(["qa"]));
    assert_eq!(saved["ai_audit"]["penalty"], 4);
    assert_eq!(saved["ai_audit"]["realistic"], true);
    assert_eq!(row.try_get::<String>("score")?, "80.00");
    Ok(())
}

#[laravel::test]
async fn candidate_documents_fall_back_to_matching_account_only(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Document QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Document QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood",
        citizen_id: "QADOC123"
    })
    .await?;
    db::query!("UPDATE user_rh SET file_ktp='user-documents/qa-missing.png',file_skb='user-documents/qa-skb.png' WHERE id={staff.id}").statement().await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,citizen_id,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Document QA','QADOC123',25,'123','ya','ya','medical_candidate','interview') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    db::query!("INSERT INTO applicant_documents (applicant_id,document_type,file_path) VALUES ({id},'skb','applicant-documents/qa.png')").statement().await?;
    let base = format!("/dashboard/candidate-interviews/{id}");
    app.get(&base)
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("documents.0.type", "skb")
        .equals("documents.1.type", "ktp_ic")
        .equals("documents.1.url", format!("{base}/account-documents/ktp_ic"));
    app.get(&format!("{base}/account-documents/ktp_ic"))
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get(&format!("{base}/account-documents/unknown"))
        .acting_as(&manager)
        .await
        .assert_status(404);
    app.get(&format!("{base}/account-documents/ktp_ic"))
        .acting_as(&manager)
        .await
        .assert_status(404);
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = format!("user-documents/qa-candidate-{unique}.png");
    let local = std::path::Path::new("storage/app/private").join(&path);
    std::fs::create_dir_all(local.parent().unwrap())?;
    std::fs::write(&local, include_bytes!("fixtures/recruitment-document.png"))?;
    db::query!("UPDATE user_rh SET file_ktp={path} WHERE id={staff.id}")
        .statement()
        .await?;
    let response = app
        .get(&format!("{base}/account-documents/ktp_ic"))
        .acting_as(&manager)
        .await;
    db::query!("INSERT INTO applicant_documents (applicant_id,document_type,file_path) VALUES ({id},'ktp_ic','storage/applicants/qa-missing/ktp_ic.jpg')").statement().await?;
    app.get(&base)
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("documents.1.available", true)
        .equals("documents.1.url", format!("{base}/account-documents/ktp_ic"))
        .equals("documents.1.valid", json!(null));
    std::fs::remove_file(&local)?;
    response.assert_ok();
    Ok(())
}

#[laravel::test]
async fn interview_queue_recovers_without_duplicate_jobs(_app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let refs = json!({"applicant_id":123,"summary_only":true}).to_string();
    let id = db::query!("INSERT INTO system_ai_request_queue (job_type,requester_id,feature_label,references_json,dedupe_key,queued_at) VALUES ('candidate_interview_prepare',42,'QA',{refs},repeat('c',64),CURRENT_TIMESTAMP - INTERVAL '3 minutes') RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    assert_eq!(app::jobs::interview_questions::recover_queue().await?, 1);
    queue.assert_pushed_times::<PrepareInterview>(1);
    assert_eq!(app::jobs::interview_questions::recover_queue().await?, 0);
    db::query!("UPDATE system_ai_request_queue SET references_json={refs} WHERE id={id}")
        .statement()
        .await?;
    db::query!("INSERT INTO jobs (queue,payload,attempts,available_at,created_at) VALUES ('interviews',jsonb_build_object('job','app::jobs::interview_questions::PrepareInterview','data',jsonb_build_object('request_id',{id}))::text,0,CURRENT_TIMESTAMP,CURRENT_TIMESTAMP)")
        .statement().await?;
    assert_eq!(app::jobs::interview_questions::recover_queue().await?, 0);
    Ok(())
}

#[laravel::test]
async fn candidate_summary_uses_active_template_and_preserves_existing_text(app: Application) -> laravel::Result<()> {
    let _http = laravel::http::client::fake().with("generativelanguage.googleapis.com/*",
        json!({"candidates":[{"content":{"parts":[{"text":"{\"summary\":\"Ringkasan QA\",\"strengths\":[\"Teliti\"]}"}]}}]}));
    let queue = queue::fake();
    let hr = create!(UserRh in "Human Resource" {
        full_name: "Summary QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Summary QA',25,'123','ya','ya','assistant_manager','interview') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let answers = json!({"1":"ya","2":"tidak"}).to_string();
    db::query!("INSERT INTO ai_test_results (applicant_id,answers_json,score_total) VALUES ({id},{answers},80)")
        .statement()
        .await?;
    db::query!("INSERT INTO system_ai_settings (provider,is_enabled,gemini_api_key) VALUES ('gemini',1,'qa-key')")
        .statement()
        .await?;
    let template = "Ringkas {{candidate_payload}}";
    db::query!("INSERT INTO system_ai_prompt_templates (feature_key,title,system_prompt,user_prompt_template) VALUES ('candidate_summary_assistant_manager','QA','Ringkas data', {template})").statement().await?;
    app.get(&format!("/dashboard/candidate-interviews/{id}"))
        .acting_as(&hr)
        .await
        .assert_ok()
        .assert_inertia()
        .has("queue.status");
    queue.assert_pushed_times::<PrepareInterview>(1);
    app.post(&format!("/dashboard/candidate-interviews/{id}/summary"))
        .acting_as(&hr)
        .await
        .assert_redirect();
    queue.assert_pushed_times::<PrepareInterview>(1);
    let req = db::query!(
        "SELECT id FROM system_ai_request_queue WHERE requester_id={hr.id} AND job_type='candidate_interview_prepare'"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i64>("id")?;
    PrepareInterview {
        request_id: req,
        applicant_id: id,
        interviewer_id: hr.id as i32,
    }
    .handle()
    .await?;
    app.assert_database_has(
        "ai_test_results",
        json!({"applicant_id":id,"personality_summary":"Ringkasan QA\n\nKekuatan utama: Teliti."}),
    )
    .await;
    app.assert_database_has(
        "system_ai_request_logs",
        json!({"feature_key":format!("candidate_summary_assistant_manager_applicant_{id}"),"success_flag":1}),
    )
    .await;
    app.post(&format!("/dashboard/candidate-interviews/{id}/summary"))
        .acting_as(&hr)
        .await
        .assert_redirect();
    queue.assert_pushed_times::<PrepareInterview>(1);
    Ok(())
}

#[laravel::test]
async fn candidate_detail_prepares_missing_summary_then_audit_without_duplicate_jobs(
    app: Application,
) -> laravel::Result<()> {
    let _http = laravel::http::client::fake().with(
        "generativelanguage.googleapis.com/*",
        json!({"candidates":[{"content":{"parts":[{"text":"{\"summary\":\"Ringkasan detail QA\"}"}]}}]}),
    );
    let queue = queue::fake();
    let hr = create!(UserRh in "Human Resource" {
        full_name: "Detail Preparation QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Interviewer & Trainer",
        unit_code: "roxwood"
    })
    .await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Detail QA',25,'123','ya','ya','medical_candidate','accepted') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let answers = "{}";
    db::query!("INSERT INTO ai_test_results (applicant_id,answers_json,score_total) VALUES ({id},{answers},80)")
        .statement()
        .await?;
    db::query!("INSERT INTO system_ai_settings (provider,is_enabled,gemini_api_key) VALUES ('gemini',1,'qa-key')")
        .statement()
        .await?;
    db::query!("INSERT INTO system_ai_prompt_templates (feature_key,title,system_prompt,user_prompt_template) VALUES ('candidate_summary_medical_candidate','QA','Ringkas','{{candidate_payload}}')").statement().await?;
    let path = format!("/dashboard/candidate-details/{id}");
    app.get(&format!("/dashboard/candidate-interviews/{id}"))
        .acting_as(&hr)
        .await
        .assert_ok();
    app.get(&path).acting_as(&hr).await.assert_ok();
    app.get(&path).acting_as(&hr).await.assert_ok();
    queue.assert_pushed_times::<PrepareInterview>(1);
    let request = db::query!("SELECT id FROM system_ai_request_queue WHERE requester_id={hr.id} AND job_type='candidate_interview_prepare' AND references_json::jsonb->>'detail'='true' AND references_json::jsonb->>'summary_only'='true'")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    PrepareInterview {
        request_id: request,
        applicant_id: id,
        interviewer_id: hr.id as i32,
    }
    .handle()
    .await?;
    app.assert_database_has(
        "ai_test_results",
        json!({"applicant_id":id,"personality_summary":"Ringkasan detail QA"}),
    )
    .await;
    app.get(&path).acting_as(&hr).await.assert_ok();
    app.get(&path).acting_as(&hr).await.assert_ok();
    queue.assert_pushed_times::<PrepareInterview>(2);
    let audit = db::query!("SELECT id FROM system_ai_request_queue WHERE requester_id={hr.id} AND status='queued' AND references_json::jsonb->>'audit_only'='true' AND references_json::jsonb->>'applicant_id'={id}::text")
        .select_one().await?;
    assert!(audit.is_some());
    assert!(!app::jobs::candidate_summary::generate_for_detail(id, hr.id as i32).await?);
    Ok(())
}

#[laravel::test]
async fn candidate_detail_can_regenerate_summary_without_losing_previous_on_failure(
    app: Application,
) -> laravel::Result<()> {
    let _http = laravel::http::client::fake().with("generativelanguage.googleapis.com/*", 503);
    let queue = queue::fake();
    let hr = create!(UserRh in "Human Resource" {
        full_name: "Regenerate Summary QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Interviewer & Trainer",
        unit_code: "roxwood"
    })
    .await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Regenerate QA',25,'123','ya','ya','medical_candidate','accepted') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let answers = "{}";
    db::query!("INSERT INTO ai_test_results (applicant_id,answers_json,score_total,personality_summary) VALUES ({id},{answers},80,'Ringkasan lama')").statement().await?;
    db::query!("INSERT INTO system_ai_settings (provider,is_enabled,gemini_api_key) VALUES ('gemini',1,'qa-key')")
        .statement()
        .await?;
    db::query!("INSERT INTO system_ai_prompt_templates (feature_key,title,system_prompt,user_prompt_template) VALUES ('candidate_summary_medical_candidate','QA','Ringkas','{{candidate_payload}}')").statement().await?;
    app.post(&format!("/dashboard/candidate-details/{id}/summary"))
        .acting_as(&hr)
        .await
        .assert_redirect_to(&format!("/dashboard/candidate-details/{id}"));
    app.post(&format!("/dashboard/candidate-details/{id}/summary"))
        .acting_as(&hr)
        .await
        .assert_redirect_to(&format!("/dashboard/candidate-details/{id}"));
    queue.assert_pushed_times::<PrepareInterview>(1);
    let req = db::query!(
        "SELECT id FROM system_ai_request_queue WHERE requester_id={hr.id} AND job_type='candidate_interview_prepare'"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i64>("id")?;
    PrepareInterview {
        request_id: req,
        applicant_id: id,
        interviewer_id: hr.id as i32,
    }
    .handle()
    .await?;
    app.assert_database_has(
        "ai_test_results",
        json!({"applicant_id":id,"personality_summary":"Ringkasan lama"}),
    )
    .await;
    app.assert_database_has("system_ai_request_queue", json!({"id":req,"status":"failed"}))
        .await;
    Ok(())
}

#[laravel::test]
async fn candidate_detail_regeneration_replaces_summary_after_success(app: Application) -> laravel::Result<()> {
    let _http = laravel::http::client::fake().with(
        "generativelanguage.googleapis.com/*",
        json!({"candidates":[{"content":{"parts":[{"text":"{\"summary\":\"Ringkasan baru\"}"}]}}]}),
    );
    let hr = create!(UserRh in "Human Resource" {
        full_name: "Successful Summary QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Success QA',25,'123','ya','ya','medical_candidate','accepted') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let answers = "{}";
    db::query!("INSERT INTO ai_test_results (applicant_id,answers_json,score_total,personality_summary) VALUES ({id},{answers},80,'Ringkasan lama')").statement().await?;
    db::query!("INSERT INTO system_ai_settings (provider,is_enabled,gemini_api_key) VALUES ('gemini',1,'qa-key')")
        .statement()
        .await?;
    db::query!("INSERT INTO system_ai_prompt_templates (feature_key,title,system_prompt,user_prompt_template) VALUES ('candidate_summary_medical_candidate','QA','Ringkas','{{candidate_payload}}')").statement().await?;
    assert!(app::jobs::candidate_summary::generate_with_options(id, hr.id as i32, true).await?);
    app.assert_database_has(
        "ai_test_results",
        json!({"applicant_id":id,"personality_summary":"Ringkasan baru"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn interview_scores_include_shared_criteria(app: Application) -> laravel::Result<()> {
    let hr = create!(UserRh in "Human Resource" {
        full_name: "Shared Criteria QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Shared Criteria QA',25,'123','ya','ya','assistant_manager','ai_completed') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let criterion = db::query!("INSERT INTO interview_criteria (code,label,weight,is_active,recruitment_type) VALUES ('shared_qa','Shared QA',2,1,'all') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    db::query!("INSERT INTO interview_criteria (code,label,weight,is_active,recruitment_type) VALUES ('other_qa','Other QA',2,1,'medical_candidate')")
        .statement().await?;
    let q = json!({"text":"Shared question","category":"medis_sop","criterion_code":"shared_qa","intent":"QA","good_answer":"Baik","bad_answer":"Kurang"});
    let mut personal = q.clone();
    personal["category"] = json!("non_medis_kepribadian");
    let pack = json!({"recruitment_type":"assistant_manager","medical_questions":vec![q;10],"personal_questions":vec![personal;10]}).to_string();
    db::query!("INSERT INTO applicant_interview_question_packs (applicant_id,hr_id,recruitment_type,provider,model_name,question_pack_json) VALUES ({id},{hr.id},'assistant_manager','qa','qa',{pack})").statement().await?;
    let base = format!("/dashboard/candidate-interviews/{id}");
    app.get(&base)
        .acting_as(&hr)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("criteria.0.code", "shared_qa");
    app.post(&format!("{base}/scores"))
        .acting_as(&hr)
        .json(json!({"question_scores":vec![4;20]}))
        .await
        .assert_redirect();
    app.assert_database_has("medical_applicants", json!({"id":id,"status":"interview"}))
        .await;
    app.assert_database_has(
        "applicant_interview_scores",
        json!({"applicant_id":id,"hr_id":hr.id,"criteria_id":criterion,"score":4}),
    )
    .await;
    let legacy = format!("/dashboard/candidate_interview_multi.php?id={id}");
    app.post(&legacy)
        .acting_as(&hr)
        .form([
            ("question_score[medical_1]", "2"),
            ("question_score[personal_1]", ""),
            ("notes", "QA parsial"),
        ])
        .await
        .assert_redirect();
    app.assert_database_has(
        "applicant_interview_scores",
        json!({"applicant_id":id,"hr_id":hr.id,"criteria_id":criterion,"score":2,"notes":"QA parsial"}),
    )
    .await;
    let count = db::query!(
        "SELECT count(*) AS total FROM applicant_interview_question_responses WHERE applicant_id={id} AND hr_id={hr.id}"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i64>("total")?;
    assert_eq!(count, 1);
    Ok(())
}

#[laravel::test]
async fn failed_interview_regeneration_preserves_existing_review(app: Application) -> laravel::Result<()> {
    let _http = laravel::http::client::fake().with("generativelanguage.googleapis.com/*", 401);
    let _queue = queue::fake();
    let hr = create!(UserRh in "Human Resource" {
        full_name: "Regeneration QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Regeneration QA',25,'123','ya','ya','assistant_manager','interview') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    db::query!("INSERT INTO system_ai_settings (provider,is_enabled,gemini_api_key) VALUES ('gemini',1,'qa-key')")
        .statement()
        .await?;
    db::query!("INSERT INTO interview_criteria (code,label,weight,is_active,recruitment_type) VALUES ('qa_regen','QA',2,1,'assistant_manager')").statement().await?;
    db::query!("INSERT INTO applicant_interview_question_packs (applicant_id,hr_id,recruitment_type,provider,model_name,question_pack_json) VALUES ({id},{hr.id},'assistant_manager','qa','qa',jsonb_build_object()::text)").statement().await?;
    db::query!("INSERT INTO applicant_interview_scores (applicant_id,hr_id,criteria_id,score) SELECT {id},{hr.id},id,4 FROM interview_criteria WHERE code='qa_regen'").statement().await?;
    app.post(&format!("/dashboard/candidate-interviews/{id}/regenerate"))
        .acting_as(&hr)
        .await
        .assert_redirect();
    app.post(&format!("/dashboard/candidate_interview_multi.php?id={id}"))
        .acting_as(&hr)
        .form([("regenerate_questions", "1")])
        .await
        .assert_redirect();
    let req = db::query!(
        "SELECT id FROM system_ai_request_queue WHERE requester_id={hr.id} AND job_type='candidate_interview_prepare'"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i64>("id")?;
    PrepareInterview {
        request_id: req,
        applicant_id: id,
        interviewer_id: hr.id as i32,
    }
    .handle()
    .await?;
    app.assert_database_has("system_ai_request_queue", json!({"id":req,"status":"failed"}))
        .await;
    app.assert_database_has(
        "applicant_interview_question_packs",
        json!({"applicant_id":id,"hr_id":hr.id,"question_pack_json":"{}"}),
    )
    .await;
    app.assert_database_has(
        "applicant_interview_scores",
        json!({"applicant_id":id,"hr_id":hr.id,"score":4}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn candidate_interview_requires_two_complete_reviews_and_locks(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Interview QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Head Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Human Resource' WHERE id={manager.id}")
        .statement()
        .await?;
    let second = create!(UserRh in "Human Resource" {
        full_name: "Interview QA Second",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Interview QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let row=db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Interview QA',25,'123','ya','ya','assistant_manager','interview') RETURNING id").select_one().await?.unwrap();
    let id: i32 = row.try_get("id")?;
    let base = format!("/dashboard/candidate-interviews/{id}");
    app.get(&base)
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get(&base)
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("CandidateInterview");
    db::query!("INSERT INTO system_ai_settings (is_enabled,ai_max_queue_size,daily_request_limit) VALUES (1,100,1000)")
        .statement()
        .await?;
    let fake = queue::fake();
    app.post(&format!("{base}/prepare"))
        .acting_as(&manager)
        .await
        .assert_redirect();
    fake.assert_pushed_times::<PrepareInterview>(1);
    app.post(&format!("{base}/prepare"))
        .acting_as(&manager)
        .await
        .assert_redirect();
    fake.assert_pushed_times::<PrepareInterview>(1);
    db::query!("UPDATE system_ai_request_queue SET status='completed',active_dedupe_key=NULL WHERE job_type='candidate_interview_prepare'")
        .statement().await?;
    let q = json!({"text":"Pertanyaan QA","category":"medis_sop","criterion_code":"qa_sop","intent":"QA","good_answer":"Baik","bad_answer":"Kurang"});
    let mut personal = q.clone();
    personal["category"] = json!("non_medis_kepribadian");
    let pack=json!({"recruitment_type":"assistant_manager","medical_questions":vec![q;10],"personal_questions":vec![personal;10]}).to_string();
    db::query!("INSERT INTO interview_criteria (code,label,weight,is_active,recruitment_type) VALUES ('qa_sop','SOP QA',2,1,'assistant_manager')").statement().await?;
    let row = db::query!("SELECT id FROM interview_criteria WHERE code='qa_sop'")
        .select_one()
        .await?
        .unwrap();
    let criterion: i32 = row.try_get("id")?;
    for reviewer in [&manager, &second] {
        db::query!("INSERT INTO applicant_interview_question_packs (applicant_id,hr_id,recruitment_type,provider,model_name,question_pack_json) VALUES ({id},{reviewer.id},'assistant_manager','qa','qa',{pack})").statement().await?;
    }
    let criteria = db::query!(
        "SELECT id FROM interview_criteria WHERE recruitment_type='assistant_manager' AND is_active=1 ORDER BY id"
    )
    .select()
    .await?
    .into_iter()
    .map(|r| r.try_get::<i32>("id"))
    .collect::<Result<Vec<_>, _>>()?;
    assert!(criteria.contains(&criterion));
    let scores = json!({"question_scores":vec![4;20],"criterion_ids":criteria,"criterion_scores":vec![4;criteria.len()],"notes":"QA"});
    app.post(&format!("{base}/scores"))
        .acting_as(&manager)
        .json(scores.clone())
        .await
        .assert_redirect();
    app.assert_database_has(
        "applicant_interview_results",
        json!({"applicant_id":id,"total_hr":1,"average_score":80,"ml_confidence":100,"is_locked":0}),
    )
    .await;
    app.post(&format!("{base}/finish"))
        .acting_as(&manager)
        .json(json!({"grade":"baik"}))
        .await
        .assert_status(422);
    let mut second_scores = scores.clone();
    second_scores["question_scores"] = json!([2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    app.post(&format!("{base}/scores"))
        .acting_as(&second)
        .json(second_scores)
        .await
        .assert_redirect();
    let count = db::query!(
        "SELECT count(*) AS n FROM applicant_interview_question_responses WHERE applicant_id={id} AND hr_id={second.id}"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i64>("n")?;
    assert_eq!(count, 1);
    app.post(&format!("{base}/finish"))
        .acting_as(&manager)
        .json(json!({"grade":"baik"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "applicant_interview_results",
        json!({"applicant_id":id,"total_hr":2,"is_locked":1,"average_score":51,"ml_confidence":85,"final_grade":"buruk"}),
    )
    .await;
    app.assert_database_has("medical_applicants", json!({"id":id,"status":"final_review"}))
        .await;
    app.post(&format!("{base}/scores"))
        .acting_as(&manager)
        .json(scores)
        .await
        .assert_status(422);
    db::query!("UPDATE system_ai_request_queue SET status='completed',active_dedupe_key=NULL WHERE job_type='candidate_interview_prepare'")
        .statement().await?;
    app.post(&format!("{base}/remove-reviewer"))
        .acting_as(&second)
        .json(json!({"reviewer_id":second.id,"reason":"QA review"}))
        .await
        .assert_forbidden();
    app.post(&format!("{base}/remove-reviewer"))
        .acting_as(&staff)
        .json(json!({"reviewer_id":second.id,"reason":"QA review"}))
        .await
        .assert_forbidden();
    app.post(&format!("{base}/remove-reviewer"))
        .acting_as(&manager)
        .json(json!({"reviewer_id":second.id,"reason":"QA review"}))
        .await
        .assert_redirect();
    app.assert_database_has("medical_applicants", json!({"id":id,"status":"interview"}))
        .await;
    app.assert_database_has(
        "applicant_interview_results",
        json!({"applicant_id":id,"total_hr":1,"is_locked":0,"average_score":80,"ml_confidence":100,"final_grade":"baik"}),
    )
    .await;
    app.assert_database_has(
        "candidate_action_audits",
        json!({"applicant_id":id,"action":"remove_reviewer"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn invalid_interview_json_is_logged_as_failure_even_with_http_200(_app: Application) -> laravel::Result<()> {
    use laravel::http::client;
    let hr = create!(UserRh in "Human Resource" {
        full_name: "Question QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Question QA',25,'123','ya','ya','assistant_manager','interview') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    db::query!("INSERT INTO system_ai_settings (provider,is_enabled,gemini_api_key) VALUES ('gemini',1,'qa-key')")
        .statement()
        .await?;
    db::query!("INSERT INTO interview_criteria (code,label,weight,is_active,recruitment_type) VALUES ('qa_question','QA',2,1,'assistant_manager')").statement().await?;
    let http = client::fake().with(
        "generativelanguage.googleapis.com/*",
        json!({"candidates":[{"content":{"parts":[{"text":"{"}]}}]}),
    );
    let refs = json!({"applicant_id":id}).to_string();
    let req=db::query!("INSERT INTO system_ai_request_queue (job_type,requester_id,feature_label,references_json,dedupe_key,active_dedupe_key) VALUES ('candidate_interview_prepare',{hr.id},'QA',{refs},'qa','qa') RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    PrepareInterview {
        request_id: req,
        applicant_id: id,
        interviewer_id: hr.id as i32,
    }
    .handle()
    .await?;
    http.assert_sent_count(1);
    _app.assert_database_has("system_ai_request_queue", json!({"id":req,"status":"failed"}))
        .await;
    _app.assert_database_has(
        "system_ai_request_logs",
        json!({"feature_key":"interview_questions","http_status":200,"success_flag":0}),
    )
    .await;
    _app.assert_database_missing("applicant_interview_question_packs", json!({"applicant_id":id}))
        .await;
    Ok(())
}

#[laravel::test]
async fn interview_question_job_validates_provider_output_and_persists_pack(_app: Application) -> laravel::Result<()> {
    use laravel::http::client;
    let hr = create!(UserRh in "Human Resource" {
        full_name: "Question QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Question QA',25,'123','ya','ya','assistant_manager','interview') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    db::query!("INSERT INTO system_ai_settings (provider,is_enabled,gemini_api_key) VALUES ('gemini',1,'qa-key')")
        .statement()
        .await?;
    db::query!("INSERT INTO interview_criteria (code,label,weight,is_active,recruitment_type) VALUES ('qa_question','QA',2,1,'assistant_manager')").statement().await?;
    let questions = |category: &str| {
        (1..=10)
            .map(|i| {
                json!({
                    "text":format!("Pertanyaan {category} {i}"),"category":category,"criterion_code":"qa_question",
                    "intent":"QA","good_answer":"Baik","bad_answer":"Kurang"
                })
            })
            .collect::<Vec<_>>()
    };
    let pack = json!({"recruitment_type":"assistant_manager","medical_questions":questions("medis_sop"),
        "personal_questions":questions("non_medis_kepribadian")})
    .to_string();
    let http = client::fake().with(
        "generativelanguage.googleapis.com/*",
        json!({"candidates":[{"content":{"parts":[{"text":pack}]}}]}),
    );
    let refs = json!({"applicant_id":id}).to_string();
    let req=db::query!("INSERT INTO system_ai_request_queue (job_type,requester_id,feature_label,references_json,dedupe_key,active_dedupe_key) VALUES ('candidate_interview_prepare',{hr.id},'QA',{refs},'qa','qa') RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    PrepareInterview {
        request_id: req,
        applicant_id: id,
        interviewer_id: hr.id as i32,
    }
    .handle()
    .await?;
    http.assert_sent_count(1);
    _app.assert_database_has("system_ai_request_queue", json!({"id":req,"status":"completed"}))
        .await;
    _app.assert_database_has(
        "applicant_interview_question_packs",
        json!({"applicant_id":id,"hr_id":hr.id}),
    )
    .await;
    _app.assert_database_has(
        "system_ai_request_logs",
        json!({"feature_key":"interview_questions","http_status":200,"success_flag":1}),
    )
    .await;
    let other = create!(UserRh in "Human Resource" {
        full_name: "Other Interview QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("INSERT INTO applicant_interview_question_packs (applicant_id,hr_id,recruitment_type,provider,model_name,question_pack_json) SELECT applicant_id,{other.id},recruitment_type,provider,model_name,question_pack_json FROM applicant_interview_question_packs WHERE applicant_id={id} AND hr_id={hr.id}").statement().await?;
    db::query!("INSERT INTO applicant_interview_scores (applicant_id,hr_id,criteria_id,score) SELECT {id},{hr.id},id,4 FROM interview_criteria WHERE code='qa_question'")
        .statement().await?;
    let queue = queue::fake();
    let route = format!("/dashboard/candidate-interviews/{id}/regenerate");
    _app.post(&route).acting_as(&hr).await.assert_redirect();
    _app.post(&route).acting_as(&hr).await.assert_redirect();
    queue.assert_pushed_times::<PrepareInterview>(1);
    let req: i64 = db::query!("SELECT id FROM system_ai_request_queue WHERE job_type='candidate_interview_prepare' AND requester_id={hr.id} AND status='queued'")
        .select_one().await?.unwrap().try_get("id")?;
    PrepareInterview {
        request_id: req,
        applicant_id: id,
        interviewer_id: hr.id as i32,
    }
    .handle()
    .await?;
    _app.assert_database_missing("applicant_interview_scores", json!({"applicant_id":id,"hr_id":hr.id}))
        .await;
    _app.assert_database_has(
        "applicant_interview_question_packs",
        json!({"applicant_id":id,"hr_id":other.id}),
    )
    .await;
    _app.assert_database_has(
        "applicant_interview_question_packs",
        json!({"applicant_id":id,"hr_id":hr.id}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn final_candidate_decision_requires_reason_and_creates_one_account(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Decision QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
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
    let id = db::query!("INSERT INTO medical_applicants (ic_name,citizen_id,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Decision QA Candidate','QADEC123',25,'123','ya','ya','medical_candidate','final_review') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    decision_assessment(id, false).await?;
    db::query!("INSERT INTO applicant_interview_results (applicant_id,total_hr,average_score,ml_confidence,final_grade,is_locked) VALUES ({id},2,85,95,'baik',1)").statement().await?;
    let base = format!("/dashboard/candidate-interviews/{id}");
    app.get(&base).acting_as(&manager).await.assert_ok();
    app.post(&format!("{base}/decision"))
        .acting_as(&staff)
        .json(json!({"result":"lolos","position":"trainee","batch":3,"pin":"8141"}))
        .await
        .assert_forbidden();
    app.post(&format!("{base}/decision"))
        .acting_as(&manager)
        .json(json!({"result":"tidak_lolos"}))
        .await
        .assert_status(422);
    let payload = json!({"result":"lolos","position":"trainee","batch":3,"pin":"8141","reason":"Unused reason"});
    app.post(&format!("{base}/decision"))
        .acting_as(&manager)
        .json(payload.clone())
        .await
        .assert_redirect();
    app.assert_database_has("medical_applicants", json!({"id":id,"status":"accepted"}))
        .await;
    app.assert_database_has(
        "user_rh",
        json!({"full_name":"Decision QA Candidate","position":"trainee","batch":3}),
    )
    .await;
    app.post(&format!("{base}/decision"))
        .acting_as(&manager)
        .json(payload)
        .await
        .assert_status(422);
    app.assert_database_has(
        "applicant_final_decisions",
        json!({"applicant_id":id,"overridden":0,"override_reason":null}),
    )
    .await;
    let count = db::query!("SELECT count(*) AS n FROM user_rh WHERE citizen_id='QADEC123'")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i64>("n")?;
    assert_eq!(count, 1);
    Ok(())
}

#[laravel::test]
async fn candidate_reset_and_delete_are_audited_and_preserve_accounts(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Action QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Head Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Human Resource' WHERE id={manager.id}")
        .statement()
        .await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Action QA',25,'123','ya','ya','medical_candidate','final_review') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    db::query!("INSERT INTO applicant_interview_results (applicant_id,total_hr,average_score,final_grade,is_locked) VALUES ({id},2,80,'baik',1)").statement().await?;
    let base = format!("/dashboard/candidate-interviews/{id}");
    let other = create!(UserRh in "Human Resource" {
        full_name: "Other QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Human Resource' WHERE id={other.id}")
        .statement()
        .await?;
    app.post(&format!("{base}/reset"))
        .acting_as(&other)
        .json(json!({"reason":"QA reset","confirm_id":id}))
        .await
        .assert_forbidden();
    app.post(&format!("{base}/reset"))
        .acting_as(&manager)
        .json(json!({"reason":"QA reset","confirm_id":0}))
        .await
        .assert_status(422);
    app.post(&format!("{base}/reset"))
        .acting_as(&manager)
        .json(json!({"reason":"QA reset","confirm_id":id}))
        .await
        .assert_redirect();
    app.assert_database_has("medical_applicants", json!({"id":id,"status":"interview"}))
        .await;
    app.assert_database_has(
        "candidate_action_audits",
        json!({"applicant_id":id,"action":"reset_interview"}),
    )
    .await;
    let answers = "{}";
    db::query!("INSERT INTO ai_test_results (applicant_id,answers_json,score_total) VALUES ({id},{answers},80)")
        .statement()
        .await?;
    app.post(&format!("/dashboard/candidates/{id}/delete"))
        .acting_as(&manager)
        .json(json!({"reason":"QA delete","confirm_id":id}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "candidate_action_audits",
        json!({"applicant_id":id,"action":"delete_candidate"}),
    )
    .await;
    let count = db::query!("SELECT count(*) AS n FROM ai_test_results WHERE applicant_id={id}")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i64>("n")?;
    assert_eq!(count, 0);
    Ok(())
}

#[laravel::test]
async fn medical_override_creates_linked_account(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Override QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Human Resource' WHERE id={manager.id}")
        .statement()
        .await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,citizen_id,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Override QA Candidate','QAOVERRIDE',25,'123','ya','ya','medical_candidate','rejected') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    db::query!("INSERT INTO applicant_final_decisions (applicant_id,system_result,final_result,decided_by) VALUES ({id},'tidak_lolos','tidak_lolos','QA')").statement().await?;
    let url = format!("/dashboard/candidates/{id}/override");
    app.post(&url)
        .acting_as(&manager)
        .json(json!({"reason":"QA review","position":"trainee","batch":3}))
        .await
        .assert_status(422);
    app.post(&url)
        .acting_as(&manager)
        .json(json!({"reason":"QA review","position":"trainee","batch":3,"pin":"8141"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "user_rh",
        json!({"full_name":"Override QA Candidate","citizen_id":"QAOVERRIDE"}),
    )
    .await;
    app.assert_database_has("medical_applicants", json!({"id":id,"status":"accepted"}))
        .await;
    let linked = db::query!("SELECT linked_user_id FROM applicant_final_decisions WHERE applicant_id={id}")
        .select_one()
        .await?
        .unwrap()
        .try_get::<Option<i32>>("linked_user_id")?;
    assert!(linked.is_some());
    Ok(())
}

#[laravel::test]
async fn assistant_candidate_answers_include_source_questions(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Question Bank QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Question Bank QA',25,'123','ya','ya','assistant_manager','interview') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let answers = r#"{"1001":"YA","1002":"TIDAK"}"#;
    db::query!("INSERT INTO ai_test_results (applicant_id,answers_json,score_total) VALUES ({id},{answers},80)")
        .statement()
        .await?;
    app.get(&format!("/dashboard/candidate-interviews/{id}"))
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("CandidateInterview")
        .equals("detail.answers.0.question", "Saya tetap menjalankan SOP EMS meskipun situasi lapangan sedang menekan. Saat respon emergency berlangsung.")
        .equals("detail.answers.1.answer", "TIDAK");
    Ok(())
}

#[laravel::test]
async fn accepted_candidates_receive_source_account_fields_and_documents(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Account Transfer QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,citizen_id,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('dr. Transfer QA, S. Ked','QATRANSFER',25,'123','ya','ya','medical_candidate','final_review') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    decision_assessment(id, false).await?;
    db::query!("INSERT INTO applicant_interview_results (applicant_id,total_hr,average_score,ml_confidence,final_grade,is_locked) VALUES ({id},2,85,95,'baik',1)").statement().await?;
    let source = format!("applicant-documents/qa-transfer-{}-{id}.jpg", std::process::id());
    let file = std::path::Path::new("storage/app/private").join(&source);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, b"QA document").unwrap();
    db::query!(
        "INSERT INTO applicant_documents (applicant_id,document_type,file_path) VALUES ({id},'ktp_ic',{source})"
    )
    .statement()
    .await?;
    app.post(&format!("/dashboard/candidate-interviews/{id}/decision"))
        .acting_as(&manager)
        .json(json!({"result":"lolos","position":"paramedic","batch":3,"pin":"8141"}))
        .await
        .assert_redirect();
    let account = db::query!(
        "SELECT id,full_name,kode_nomor_induk_rs,tanggal_masuk,file_ktp FROM user_rh WHERE citizen_id='QATRANSFER'"
    )
    .select_one()
    .await?
    .unwrap();
    let account_id: i32 = account.try_get("id")?;
    assert_eq!(account.try_get::<String>("full_name")?, "Transfer QA, A. Md Kep");
    assert_eq!(
        account.try_get::<String>("kode_nomor_induk_rs")?,
        format!("RHC-{account_id:02}20181701")
    );
    assert!(account.try_get::<Option<String>>("file_ktp")?.is_some());
    let copied: String = account.try_get("file_ktp")?;
    let destination = std::path::Path::new("storage/app/private").join(copied);
    assert_eq!(std::fs::read(&destination).unwrap(), b"QA document");
    std::fs::remove_file(file).unwrap();
    std::fs::remove_file(destination).unwrap();
    Ok(())
}

#[laravel::test]
async fn assistant_candidate_acceptance_uses_selected_role_and_division(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Assistant Decision QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,citizen_id,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Assistant Transfer QA','QAASSISTTRANSFER',25,'123','ya','ya','assistant_manager','final_review') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    decision_assessment(id, true).await?;
    db::query!("INSERT INTO applicant_interview_results (applicant_id,total_hr,average_score,ml_confidence,final_grade,is_locked) VALUES ({id},2,85,95,'baik',1)").statement().await?;
    app.post(&format!("/dashboard/candidate-interviews/{id}/decision"))
        .acting_as(&manager)
        .json(json!({"result":"lolos","role":"Assisten Manager","division":"Human Resource","pin":"8141"}))
        .await
        .assert_redirect();
    app.assert_database_has("user_rh", json!({"citizen_id":"QAASSISTTRANSFER","role":"Assisten Manager","division":"Human Resource","position":null,"batch":null})).await;
    Ok(())
}

#[laravel::test]
async fn assistant_promotion_preserves_verified_staff_identity(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Assistant Decision QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,citizen_id,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Verified Assistant QA','QASTAFF123',25,'123','ya','ya','assistant_manager','final_review') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    decision_assessment(id, true).await?;
    db::query!("INSERT INTO applicant_interview_results (applicant_id,total_hr,average_score,ml_confidence,final_grade,is_locked) VALUES ({id},2,85,95,'baik',1)").statement().await?;
    let staff = create!(UserRh in "Medis" {
        full_name: "Verified Assistant QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET citizen_id='QASTAFF123' WHERE id={staff.id}")
        .statement()
        .await?;
    let url = format!("/dashboard/candidate-decisions/{id}");
    let input = json!({"result":"lolos","role":"Assisten Manager","division":"Human Resource"});
    app.post(&url)
        .acting_as(&manager)
        .json(input.clone())
        .await
        .assert_redirect();
    app.assert_database_has(
        "user_rh",
        json!({"id":staff.id,"role":"Assisten Manager","division":"Human Resource"}),
    )
    .await;
    app.assert_database_has(
        "applicant_final_decisions",
        json!({"applicant_id":id,"linked_user_id":staff.id}),
    )
    .await;
    app.post(&url).acting_as(&manager).json(input).await.assert_status(422);
    Ok(())
}

#[laravel::test]
async fn legacy_interview_refresh_respects_permissions_and_preserves_single_pack(
    app: Application,
) -> laravel::Result<()> {
    let hr = create!(UserRh in "Human Resource" {
        full_name: "Legacy Interview HR QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Head Manager",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh in "Human Resource" {
        full_name: "Legacy Interview Other QA",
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
    db::query!("UPDATE user_rh SET division='Medis' WHERE id={other.id}")
        .statement()
        .await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Legacy Interview QA',25,'123','ya','ya','medical_candidate','final_review') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let criterion = db::query!("INSERT INTO interview_criteria (code,label,weight,is_active,recruitment_type) VALUES ('legacy_refresh_qa','QA',1,1,'medical_candidate') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let pack = "{}";
    for reviewer in [&hr, &other] {
        db::query!("INSERT INTO applicant_interview_scores (applicant_id,hr_id,criteria_id,score) VALUES ({id},{reviewer.id},{criterion},4)").statement().await?;
        db::query!("INSERT INTO applicant_interview_question_packs (applicant_id,hr_id,question_pack_json) VALUES ({id},{reviewer.id},{pack})").statement().await?;
    }
    app.get("/dashboard/candidates?range=all&search=Legacy%20Interview%20QA")
        .acting_as(&hr)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("can_manage_sessions", true)
        .equals("candidates.0.reviewers.0.id", hr.id as i32)
        .equals("candidates.0.reviewers.1.id", other.id as i32);
    app.get("/dashboard/candidates?range=all&search=Legacy%20Interview%20QA")
        .acting_as(&other)
        .await
        .assert_redirect_to("/dashboard");
    let path = "/dashboard/candidates.php";
    let input = json!({"refresh_interview_result":"1","applicant_id":id,"interviewer_id":other.id});
    app.post(path)
        .acting_as(&other)
        .json(input.clone())
        .await
        .assert_forbidden();
    app.post(path)
        .acting_as(&hr)
        .json(json!({"refresh_interview_result":"1","applicant_id":id}))
        .await
        .assert_status(422);
    app.post(path).acting_as(&hr).json(input).await.assert_redirect();
    let remaining = db::query!("SELECT count(*) AS n FROM applicant_interview_scores WHERE applicant_id={id}")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i64>("n")?;
    assert_eq!(remaining, 1);
    app.assert_database_has("applicant_interview_results", json!({"applicant_id":id,"total_hr":1}))
        .await;
    app.post(path)
        .acting_as(&hr)
        .json(json!({"refresh_interview_result":"1","applicant_id":id}))
        .await
        .assert_redirect();
    let remaining = db::query!("SELECT count(*) AS n FROM applicant_interview_scores WHERE applicant_id={id}")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i64>("n")?;
    assert_eq!(remaining, 0);
    app.assert_database_has(
        "applicant_interview_question_packs",
        json!({"applicant_id":id,"hr_id":hr.id}),
    )
    .await;
    app.assert_database_has("medical_applicants", json!({"id":id,"status":"interview"}))
        .await;
    Ok(())
}

#[laravel::test]
async fn medical_candidate_legacy_actions_cannot_modify_assistant_candidates(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Candidate Scope QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Head Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Human Resource' WHERE id={manager.id}")
        .statement()
        .await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Assistant Scope QA',25,'123','ya','ya','assistant_manager','interview') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    for action in [
        "refresh_interview_result",
        "finish_interview",
        "delete_candidate_permanently",
    ] {
        let input = json!({"applicant_id":id, (action):"1"});
        app.post("/dashboard/candidates.php")
            .acting_as(&manager)
            .json(input)
            .await
            .assert_status(404);
    }
    app.assert_database_has(
        "medical_applicants",
        json!({"id":id,"recruitment_type":"assistant_manager","status":"interview"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn assistant_legacy_actions_keep_tracks_and_staff_accounts_separate(app: Application) -> laravel::Result<()> {
    let officer = create!(UserRh in "Human Resource" {
        full_name: "Assistant Legacy QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='General Affair' WHERE id={officer.id}")
        .statement()
        .await?;
    let linked = create!(UserRh {
        full_name: "Existing Staff QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let row = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Assistant QA',25,'123','ya','ya','assistant_manager','ai_completed') RETURNING id")
        .select_one().await?.unwrap();
    let id: i32 = row.try_get("id")?;
    let medical = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Medical QA',25,'456','ya','ya','medical_candidate','ai_completed') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let path = "/dashboard/assistant_manager_candidates.php";
    app.post(path)
        .acting_as(&officer)
        .json(json!({"ai_decision":"proceed","applicant_id":medical}))
        .await
        .assert_not_found();
    app.post(path)
        .acting_as(&officer)
        .json(json!({"ai_decision":"proceed","applicant_id":id}))
        .await
        .assert_redirect();
    app.assert_database_has("medical_applicants", json!({"id":id,"status":"interview"}))
        .await;
    let criterion = db::query!("INSERT INTO interview_criteria (code,label,weight,is_active,recruitment_type) VALUES ('assistant_legacy_qa','QA',1,1,'assistant_manager') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    for reviewer in [&officer, &linked] {
        db::query!("INSERT INTO applicant_interview_scores (applicant_id,hr_id,criteria_id,score) VALUES ({id},{reviewer.id},{criterion},4)")
            .statement().await?;
    }
    app.post(path)
        .acting_as(&officer)
        .json(json!({"finish_interview":"1","applicant_id":id}))
        .await
        .assert_redirect();
    app.assert_database_has("medical_applicants", json!({"id":id,"status":"final_review"}))
        .await;
    let rejected = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Rejected QA',25,'789','ya','ya','assistant_manager','ai_completed') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    app.post(path)
        .acting_as(&officer)
        .json(json!({"ai_decision":"reject","applicant_id":rejected}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "medical_applicants",
        json!({"id":rejected,"status":"rejected","rejection_stage":"ai"}),
    )
    .await;
    app.post(path).acting_as(&officer).json(json!({"save_ga_recruitment_portal_settings":"1","portal_status":"open","current_batch":7,"closed_message":"QA"}))
        .await.assert_redirect();
    app.assert_database_has(
        "recruitment_portal_settings",
        json!({"track":"assistant_manager","is_open":1,"current_batch":7}),
    )
    .await;
    db::query!("INSERT INTO applicant_final_decisions (applicant_id,system_result,final_result,decided_by,linked_user_id) VALUES ({id},'lolos','lolos','QA',{linked.id})")
        .statement().await?;
    db::query!("INSERT INTO applicant_documents (applicant_id,document_type,file_path) VALUES ({id},'ktp_ic','user-documents/qa-existing.png')")
        .statement().await?;
    app.post(path)
        .acting_as(&officer)
        .json(json!({"delete_ga_candidate_permanently":"1","applicant_id":id}))
        .await
        .assert_redirect();
    app.assert_database_missing("medical_applicants", json!({"id":id}))
        .await;
    app.assert_database_has("user_rh", json!({"id":linked.id})).await;
    Ok(())
}

#[laravel::test]
async fn hr_interviewer_can_read_medical_candidates_but_cannot_manage_decisions(
    app: Application,
) -> laravel::Result<()> {
    let interviewer = create!(UserRh in "Human Resource" {
        full_name: "Listing Interviewer QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Interviewer & Trainer",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Listing Staff QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/dashboard/candidates")
        .acting_as(&interviewer)
        .await
        .assert_ok();
    app.get("/dashboard/assistant-manager-candidates")
        .acting_as(&interviewer)
        .await
        .assert_redirect_to("/dashboard");
    for path in ["/dashboard/candidates", "/dashboard/assistant-manager-candidates"] {
        app.get(path).acting_as(&staff).await.assert_redirect_to("/dashboard");
    }
    let id = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Listing QA',25,'123','ya','ya','medical_candidate','ai_completed') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    app.post("/dashboard/candidates.php")
        .acting_as(&interviewer)
        .json(json!({"ai_decision":"proceed","applicant_id":id}))
        .await
        .assert_forbidden();
    app.assert_database_has("medical_applicants", json!({"id":id,"status":"ai_completed"}))
        .await;
    Ok(())
}

#[laravel::test]
async fn decision_lock_handles_final_review_and_preserves_existing_lock(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "Human Resource" {
        full_name: "QA Lock Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let reviewer = create!(UserRh {
        full_name: "QA Lock Reviewer",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('QA Lock Candidate',25,'123','ya','ya','medical_candidate','final_review') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let criterion = db::query!("INSERT INTO interview_criteria (code,label,weight,is_active,recruitment_type) VALUES ('qa_decision_lock','QA Lock',1,1,'medical_candidate') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    for hr in [&manager, &reviewer] {
        db::query!("INSERT INTO applicant_interview_scores (applicant_id,hr_id,criteria_id,score) VALUES ({id},{hr.id},{criterion},4)")
            .statement().await?;
    }
    let legacy = format!("/dashboard/candidate_decision.php?id={id}");
    let decision = format!("/dashboard/candidate-decisions/{id}");
    app.post(&legacy)
        .acting_as(&reviewer)
        .form([("lock_interview", "")])
        .await
        .assert_forbidden();
    app.post(&legacy)
        .acting_as(&manager)
        .form([("lock_interview", "")])
        .await
        .assert_redirect_to(&decision);
    app.assert_database_has(
        "applicant_interview_results",
        json!({"applicant_id":id,"is_locked":1,"total_hr":2}),
    )
    .await;
    db::query!("UPDATE applicant_interview_results SET locked_at='2026-01-01 10:00:00' WHERE applicant_id={id}")
        .statement()
        .await?;
    app.post(format!("{decision}/lock"))
        .acting_as(&manager)
        .await
        .assert_redirect_to(&decision);
    let preserved = db::query!("SELECT locked_at IS NOT NULL AND locked_at::timestamp = TIMESTAMP '2026-01-01 10:00:00' AS preserved FROM applicant_interview_results WHERE applicant_id={id}")
        .select_one().await?.unwrap().try_get::<bool>("preserved")?;
    assert!(preserved);
    Ok(())
}

#[laravel::test]
async fn legacy_final_decision_uses_server_recommendation_and_checks_override(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Legacy Decision Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Legacy Decision Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,citizen_id,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Legacy Decision Candidate','QALDEC123',25,'123','ya','ya','medical_candidate','final_review') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let fixture: serde_json::Value = serde_json::from_str(include_str!("fixtures/candidate-decision-medical.json"))?;
    let answers = fixture["answers"].to_string();
    db::query!("INSERT INTO ai_test_results (applicant_id,answers_json,duration_seconds,score_total,decision) VALUES ({id},{answers},300,1,'not_recommended')").statement().await?;
    db::query!("INSERT INTO applicant_interview_results (applicant_id,total_hr,average_score,ml_confidence,final_grade,is_locked) VALUES ({id},2,85,95,'baik',1)").statement().await?;
    let url = format!("/dashboard/candidate_decision.php?id={id}");
    app.get(&url)
        .acting_as(&manager)
        .await
        .assert_redirect_to(&format!("/dashboard/candidate-decisions/{id}"));
    app.get(format!("/dashboard/candidate-decisions/{id}"))
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("decision_only", true)
        .equals("decision_summary.test", 61.38)
        .equals("decision_summary.recommendation", "lolos")
        .equals("locked", true);
    db::query!("UPDATE applicant_interview_results SET average_score=95,ml_confidence=NULL WHERE applicant_id={id}")
        .statement()
        .await?;
    app.get(format!("/dashboard/candidate-decisions/{id}"))
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("decision_summary.confidence", 0.0)
        .equals("decision_summary.combined", 75.41)
        .equals("decision_summary.recommendation", "lolos");
    app.post(&url)
        .acting_as(&staff)
        .form([("submit_decision", "1")])
        .await
        .assert_status(403);
    app.post(&url)
        .from(&format!("/dashboard/candidate-interviews/{id}"))
        .acting_as(&manager)
        .form([("submit_decision", "1"), ("override", "on")])
        .await
        .assert_redirect_back_with_errors(&["reason"]);
    app.post(&url)
        .acting_as(&manager)
        .form([
            ("submit_decision", ""),
            ("system_result", "tidak_lolos"),
            ("recommended_position", "trainee"),
            ("recommended_batch", "3"),
        ])
        .await
        .assert_redirect();
    app.assert_database_has(
        "applicant_final_decisions",
        json!({"applicant_id":id,"system_result":"lolos","final_result":"lolos","overridden":0}),
    )
    .await;
    app.assert_database_has("medical_applicants", json!({"id":id,"status":"accepted"}))
        .await;
    Ok(())
}

#[laravel::test]
async fn candidate_decision_previews_current_scores_without_allowing_finalization(
    app: Application,
) -> laravel::Result<()> {
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Preview QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,citizen_id,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Preview QA','QAPREVIEW',25,'123','ya','ya','medical_candidate','interview') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    decision_assessment(id, false).await?;
    let criterion = db::query!("INSERT INTO interview_criteria (code,label,weight,is_active,recruitment_type) VALUES ('qa_preview','QA Preview',2,1,'medical_candidate') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let hr = manager.id as i32;
    db::query!(
        "INSERT INTO applicant_interview_scores (applicant_id,hr_id,criteria_id,score,notes) VALUES ({id},{hr},{criterion},4,'Catatan QA')"
    )
    .statement()
    .await?;
    let page = format!("/dashboard/candidate-decisions/{id}");
    app.get(&page)
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("locked", false)
        .equals("decision_summary.preview", true)
        .equals("decision_summary.interview", 80.0)
        .equals("decision_summary.confidence", 100.0)
        .equals("decision_summary.flags.score_variance", "rendah")
        .equals("reviewers.0.notes", "Catatan QA");
    app.post(&format!("/dashboard/candidate-interviews/{id}/decision"))
        .acting_as(&manager)
        .json(json!({"result":"tidak_lolos"}))
        .await
        .assert_status(422);
    app.assert_database_missing("applicant_interview_results", json!({"applicant_id":id}))
        .await;
    app.assert_database_missing("applicant_final_decisions", json!({"applicant_id":id}))
        .await;
    let flags = json!({"score_variance":"sedang"}).to_string();
    db::query!("INSERT INTO applicant_interview_results (applicant_id,total_hr,average_score,ml_confidence,final_grade,is_locked,ml_flags) VALUES ({id},2,90,95,'sangat_baik',1,{flags})")
        .statement().await?;
    app.get(&page)
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("locked", true)
        .equals("decision_summary.preview", false)
        .equals("decision_summary.interview", 90.0)
        .equals("decision_summary.confidence", 95.0)
        .equals("decision_summary.grade", "sangat_baik")
        .equals("decision_summary.reviewers", 2)
        .equals("decision_summary.flags.score_variance", "sedang");
    db::query!("INSERT INTO applicant_final_decisions (applicant_id,system_result,final_result,overridden,override_reason,decided_by,recommended_role,recommended_division) VALUES ({id},'lolos','tidak_lolos',1,'Alasan QA','Preview QA Manager','Probation Manager','Human Resource')")
        .statement().await?;
    app.get(&page)
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("decision.result", "tidak_lolos")
        .equals("decision.overridden", true)
        .equals("decision.reason", "Alasan QA")
        .equals("decision.decided_by", "Preview QA Manager")
        .equals("decision.role", "Probation Manager");
    Ok(())
}

#[laravel::test]
async fn decision_page_requires_manager_and_keeps_interviewer_out_of_final_decisions(
    app: Application,
) -> laravel::Result<()> {
    let medic = create!(UserRh in "Human Resource" {
        full_name: "QA Decision Medic",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Interviewer & Trainer",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "QA Decision Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('QA Decision Applicant',25,'123','ya','ya','medical_candidate','final_review') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    decision_assessment(id, false).await?;
    db::query!("INSERT INTO applicant_interview_results (applicant_id,total_hr,average_score,ml_confidence,final_grade,is_locked) VALUES ({id},2,85,95,'baik',1)")
        .statement().await?;
    let detail = format!("/dashboard/candidate-details/{id}");
    app.get(&detail)
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get(&detail)
        .acting_as(&medic)
        .await
        .assert_ok()
        .assert_inertia()
        .component("CandidateDetail")
        .equals("can_interview", true);
    app.post(&format!("{detail}/summary"))
        .acting_as(&medic)
        .await
        .assert_redirect_to(&detail);
    app.post(&format!("{detail}/summary"))
        .acting_as(&staff)
        .await
        .assert_forbidden();
    let page = format!("/dashboard/candidate-decisions/{id}");
    app.get(&page).await.assert_redirect_to("/login");
    app.get(&page)
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get(&page).acting_as(&medic).await.assert_redirect_to("/dashboard");
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Decision HR Manager QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Head Manager",
        unit_code: "roxwood"
    })
    .await?;
    app.get(&page)
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("decision_only", true)
        .equals("can_finish", true);
    app.post(&page)
        .acting_as(&medic)
        .json(json!({"result":"tidak_lolos","reason":"QA review"}))
        .await
        .assert_forbidden();
    app.post(format!("{page}/lock"))
        .acting_as(&staff)
        .await
        .assert_forbidden();
    app.post(&page)
        .acting_as(&staff)
        .json(json!({"result":"tidak_lolos","reason":"QA review"}))
        .await
        .assert_forbidden();
    app.post(&page)
        .acting_as(&manager)
        .json(json!({"result":"tidak_lolos","reason":"QA review"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "applicant_final_decisions",
        json!({"applicant_id":id,"final_result":"tidak_lolos"}),
    )
    .await;
    Ok(())
}

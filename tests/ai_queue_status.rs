use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn ai_queue_status_is_private_and_reports_progress(app: Application) -> laravel::Result<()> {
    let owner = create!(UserRh {
        full_name: "Queue Owner",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Queue Other",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let programmer = create!(UserRh {
        full_name: "Programmer Roxwood",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id: i64 = db::query!("INSERT INTO system_ai_request_queue (job_type,requester_id,feature_label,references_json,dedupe_key,active_dedupe_key) VALUES ('roxy_chat',{owner.id},'Chat Roxy','{{}}',repeat('a',64),repeat('a',64)) RETURNING id")
        .select_one().await?.unwrap().try_get("id")?;
    let url = format!("/ajax/ai_queue_status.php?job_id={id}");
    app.get(&url)
        .acting_as(&owner)
        .await
        .assert_json_path("status", "queued")
        .assert_json_path("position", 1);
    app.get(&url).acting_as(&other).await.assert_not_found();
    app.get("/ajax/ai_queue_status.php?job_id=0")
        .acting_as(&owner)
        .await
        .assert_status(400);
    app.get("/ajax/ai_usage_queue_status.php")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_status(403);
    app.get("/ajax/ai_usage_queue_status.php")
        .acting_as(&programmer)
        .await
        .assert_json_path("counts.queued", 1);
    let result = serde_json::json!({"answer":"Selesai"}).to_string();
    db::query!("UPDATE system_ai_request_queue SET status='completed',result_json={result} WHERE id={id}")
        .statement()
        .await?;
    app.get(&url)
        .acting_as(&owner)
        .await
        .assert_json_path("result.answer", "Selesai");
    app.get(&format!("/dashboard/ai_queue_wait.php?job_id={id}"))
        .acting_as(&other)
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test]
async fn ai_queue_submission_validates_access_and_reuses_work(app: Application) -> laravel::Result<()> {
    let queue = laravel::queue::fake();
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Queue Manager",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Queue Staff",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("INSERT INTO system_ai_settings (provider,is_enabled,gemini_api_key) VALUES ('gemini',1,'qa-key')")
        .statement()
        .await?;
    let applicant = db::query!("INSERT INTO medical_applicants (ic_name,ooc_age,ic_phone,academy_ready,rule_commitment,recruitment_type,status) VALUES ('Queue QA',25,'123','ya','ya','medical_candidate','interview') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let input = serde_json::json!({"job_type":"candidate_interview_prepare","references":{"applicant_id":applicant,"hr_id":manager.id},"return_to":"https://example.com/"});
    app.post("/ajax/ai_queue_submit.php").acting_as(&staff)
        .json(serde_json::json!({"job_type":"candidate_interview_prepare","references":{"applicant_id":applicant,"hr_id":staff.id}}))
        .await.assert_status(403);
    app.post("/ajax/ai_queue_submit.php")
        .acting_as(&manager)
        .json(input.clone())
        .await
        .assert_json_path("ok", true)
        .assert_json_path("reused", false);
    app.post("/ajax/ai_queue_submit.php")
        .acting_as(&manager)
        .json(input)
        .await
        .assert_json_path("reused", true);
    queue.assert_pushed_times::<app::jobs::interview_questions::PrepareInterview>(1);
    let raw: String = db::query!("SELECT references_json FROM system_ai_request_queue WHERE requester_id={manager.id}")
        .select_one()
        .await?
        .unwrap()
        .try_get("references_json")?;
    assert!(
        serde_json::from_str::<serde_json::Value>(&raw)
            .unwrap()
            .get("return_to")
            .is_none()
    );
    Ok(())
}

#[laravel::test]
async fn ai_queue_worker_handles_empty_and_invalid_work(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Worker QA",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    app.post("/ajax/ai_queue_work.php")
        .acting_as(&user)
        .await
        .assert_json_path("status", "idle");
    let refs = "{}";
    let id = db::query!("INSERT INTO system_ai_request_queue (job_type,requester_id,feature_label,references_json,dedupe_key) VALUES ('medical_record_validation',{user.id},'QA',{refs},repeat('b',64)) RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    app.post("/ajax/ai_queue_work.php")
        .acting_as(&user)
        .await
        .assert_json_path("status", "processed");
    let status: String = db::query!("SELECT status FROM system_ai_request_queue WHERE id={id}")
        .select_one()
        .await?
        .unwrap()
        .try_get("status")?;
    assert_eq!(status, "failed");
    Ok(())
}

#[laravel::test]
async fn ai_queue_medical_validation_checks_unit_and_visibility(app: Application) -> laravel::Result<()> {
    let queue = laravel::queue::fake();
    let actor = create!(UserRh {
        full_name: "Medical Queue QA",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Other Queue QA",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "other"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Medical Affair' WHERE id={actor.id} OR id={other.id}")
        .statement()
        .await?;
    db::query!("INSERT INTO system_ai_settings (provider,is_enabled,gemini_api_key) VALUES ('gemini',1,'qa-key')")
        .statement()
        .await?;
    let record = db::query!("INSERT INTO medical_records (patient_name,medical_result_html,visibility_scope,operasi_type,doctor_id) VALUES ('QA','QA','standard','minor',{actor.id}) RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let payload = serde_json::json!({"job_type":"medical_record_validation","references":{"record_id":record,"requester_id":actor.id},"return_to":"/dashboard/medical_records.php?id=1"});
    app.post("/ajax/ai_queue_submit.php").acting_as(&other)
        .json(serde_json::json!({"job_type":"medical_record_validation","references":{"record_id":record,"requester_id":other.id}}))
        .await.assert_not_found();
    app.post("/ajax/ai_queue_submit.php")
        .acting_as(&actor)
        .json(payload)
        .await
        .assert_json_path("ok", true);
    queue.assert_pushed_times::<app::jobs::medical_record_validation::ValidateMedicalRecord>(1);
    Ok(())
}

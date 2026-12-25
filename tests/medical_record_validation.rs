use app::jobs::medical_record_validation::ValidateMedicalRecord;
use app::models::UserRh;
use laravel::db;
use laravel::http::client;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn validation_recovery_redispatches_only_missing_jobs(app: Application) -> laravel::Result<()> {
    use laravel::queue::Job;
    let queue = laravel::queue::fake();
    let actor = create!(UserRh {
        full_name: "Recovery QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let actor = actor.id as i32;
    let missing = db::query!("INSERT INTO system_ai_request_queue (job_type,requester_id,feature_label,references_json,dedupe_key,active_dedupe_key,queued_at) VALUES ('medical_record_validation',{actor},'QA',jsonb_build_object('record_id',1)::text,'missing','missing',CURRENT_TIMESTAMP - INTERVAL '3 minutes') RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    let pending = db::query!("INSERT INTO system_ai_request_queue (job_type,requester_id,feature_label,references_json,dedupe_key,queued_at) VALUES ('medical_record_validation',{actor},'QA',jsonb_build_object('record_id',2)::text,'pending',CURRENT_TIMESTAMP - INTERVAL '3 minutes') RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    let job_name = <ValidateMedicalRecord as Job>::NAME;
    db::query!("INSERT INTO jobs (queue,payload,attempts,available_at,created_at) VALUES ('interviews',jsonb_build_object('job',{job_name}::text,'data',jsonb_build_object('request_id',{pending}))::text,0,CURRENT_TIMESTAMP,CURRENT_TIMESTAMP)")
        .statement().await?;
    let expired = db::query!("INSERT INTO system_ai_request_queue (job_type,requester_id,feature_label,references_json,dedupe_key,active_dedupe_key,status,lease_expires_at) VALUES ('medical_record_validation',{actor},'QA',jsonb_build_object('record_id',3)::text,'expired','expired','running',CURRENT_TIMESTAMP - INTERVAL '1 minute') RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    assert_eq!(app::jobs::medical_record_validation::recover_queue().await?, 1);
    assert_eq!(app::jobs::medical_record_validation::recover_queue().await?, 0);
    queue.assert_pushed_times::<ValidateMedicalRecord>(1);
    app.assert_database_has(
        "system_ai_request_queue",
        json!({"id":expired,"status":"failed","active_dedupe_key":null}),
    )
    .await;
    app.assert_database_has("system_ai_request_queue", json!({"id":missing,"status":"queued"}))
        .await;
    Ok(())
}

#[laravel::test]
async fn clinical_validation_saves_referenced_findings_and_rejects_invalid_citations(
    app: Application,
) -> laravel::Result<()> {
    let actor = create!(UserRh {
        full_name: "Validation QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit"
    })
    .await?;
    let actor_id = actor.id as i32;
    db::query!("UPDATE user_rh SET division='Medical Affair' WHERE id={actor_id}")
        .statement()
        .await?;
    let record = db::query!(
        r#"INSERT INTO medical_records (patient_name,medical_result_html,operasi_type,doctor_id,visibility_scope)
        VALUES ('QA Patient','QA report','minor',{actor_id},'standard') RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i32>("id")?;
    let folder = db::query!(
        "INSERT INTO document_folders (unit_code,division,name) VALUES ('qa-unit','Medical Affair','QA') RETURNING id"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i32>("id")?;
    let document = db::query!(r#"INSERT INTO document_files (unit_code,folder_id,division,title,original_filename,file_path,extracted_text,extraction_status)
        VALUES ('qa-unit',{folder},'Medical Affair','QA Policy','policy.txt','qa/policy.txt','Pasal 1: QA','manual') RETURNING id"#)
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    db::query!("UPDATE user_rh SET position='QA Position' WHERE id={actor_id}")
        .statement()
        .await?;
    let details = json!({"obat_obatan":["QA medication"]}).to_string();
    db::query!("UPDATE medical_records SET jenis_operasi='Craniotomy',assistant_id={actor_id},remote_medical_details_json={details} WHERE id={record}")
        .statement()
        .await?;
    db::query!("UPDATE document_files SET extracted_text=repeat('Pendahuluan umum. ',500)||chr(10)||'PASAL 8 Craniotomy memerlukan pencatatan.'||chr(10)||'Ketentuan pencatatan.' WHERE id={document}")
        .statement().await?;
    db::query!("INSERT INTO document_files (unit_code,folder_id,division,title,original_filename,file_path,extracted_text,extraction_status) VALUES ('other-unit',{folder},'Medical Affair','Foreign Policy','foreign.txt','qa/foreign.txt','Craniotomy foreign confidential','manual')")
        .statement().await?;
    db::query!("INSERT INTO system_ai_settings (provider,is_enabled,gemini_api_key) VALUES ('gemini',1,'qa-key')")
        .statement()
        .await?;
    let refs = json!({"record_id":record,"requester_id":actor_id}).to_string();
    let request = db::query!("INSERT INTO system_ai_request_queue (job_type,requester_id,feature_label,references_json,dedupe_key) VALUES ('medical_record_validation',{actor_id},'QA',{refs},'qa-validation') RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    let answer = json!({"findings":[{"rule_key":"qa","severity":"review","finding":"Perlu ditinjau","recommendation":"Periksa dokumen",
        "reference_title":"QA Policy","reference_location":"Pasal 1","reference_url":format!("https://roxwoodhospitalime.my.id/dashboard/documents/{document}")}]}).to_string();
    let http = client::fake().with(
        "generativelanguage.googleapis.com/*",
        json!({"candidates":[{"content":{"parts":[{"text":answer}]}}]}),
    );
    ValidateMedicalRecord {
        request_id: request,
        record_id: record,
        actor_id,
    }
    .handle()
    .await?;
    http.assert_sent_count(1);
    http.assert_sent(|request| {
        let body = request.data();
        let prompt = body["contents"][0]["parts"][0]["text"].as_str().unwrap_or("");
        prompt.contains("PASAL 8 Craniotomy")
            && !prompt.contains("Foreign Policy")
            && prompt.contains("Dokumen adalah dasar aturan")
            && prompt.contains("GCS total")
            && prompt.contains("QA medication")
            && prompt.contains("Jabatan asisten")
            && prompt.contains("QA Position")
    });
    app.assert_database_has(
        "medical_record_validation_findings",
        json!({"medical_record_id":record,"rule_key":"ai_v2_qa","reference_title":"QA Policy","status":"pending"}),
    )
    .await;
    app.assert_database_has("system_ai_request_queue", json!({"id":request,"status":"completed"}))
        .await;
    drop(http);
    let bad_refs = json!({"record_id":record,"requester_id":actor_id}).to_string();
    let bad_request = db::query!("INSERT INTO system_ai_request_queue (job_type,requester_id,feature_label,references_json,dedupe_key) VALUES ('medical_record_validation',{actor_id},'QA',{bad_refs},'qa-invalid') RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    let invalid = json!({"findings":[{"rule_key":"bad","severity":"review","finding":"QA","recommendation":"QA",
        "reference_title":"Unknown","reference_location":"Pasal 1","reference_url":"https://example.org/policy"}]})
    .to_string();
    let _http = client::fake().with(
        "generativelanguage.googleapis.com/*",
        json!({"candidates":[{"content":{"parts":[{"text":invalid}]}}]}),
    );
    ValidateMedicalRecord {
        request_id: bad_request,
        record_id: record,
        actor_id,
    }
    .handle()
    .await?;
    app.assert_database_has("system_ai_request_queue", json!({"id":bad_request,"status":"failed"}))
        .await;
    app.assert_database_has(
        "medical_record_validation_findings",
        json!({"medical_record_id":record,"rule_key":"ai_v2_qa","status":"pending"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn validation_actions_require_medical_affair_and_are_idempotent(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "QA Medical Affair",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let outsider = create!(UserRh {
        full_name: "QA Outsider",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-unit"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Medical Affair' WHERE id={manager.id}")
        .statement()
        .await?;
    let record = db::query!("INSERT INTO medical_records (patient_name,medical_result_html,doctor_id,visibility_scope,operasi_type) VALUES ('QA','QA',{manager.id},'standard','minor') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let finding = db::query!("INSERT INTO medical_record_validation_findings (medical_record_id,subject_user_id,rule_key,finding) VALUES ({record},{manager.id},'qa','QA') RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    let url = format!("/dashboard/specialist-operations/findings/{finding}/action");
    app.post(&url)
        .acting_as(&outsider)
        .json(json!({"action":"notice"}))
        .await
        .assert_forbidden();
    app.post(&url)
        .acting_as(&manager)
        .json(json!({"action":"notice"}))
        .await
        .assert_redirect();
    app.post(&url)
        .acting_as(&manager)
        .json(json!({"action":"notice"}))
        .await
        .assert_not_found();
    app.assert_database_has(
        "medical_record_validation_findings",
        json!({"id":finding,"status":"notice_sent"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn offline_validation_uses_imported_medical_center_details(app: Application) -> laravel::Result<()> {
    let actor = create!(UserRh {
        full_name: "QA Medical Affair",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "qa-validation"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Medical Affair' WHERE id={actor.id}")
        .statement()
        .await?;
    let payload = json!({"medical_details":{"pasien":{
        "nama_pasien":"QA Patient","citizen_id":"QA123456","pekerjaan":"Civilian","jenis_kelamin":"Male"
    },"tindakan":{"nama_tindakan":"Wound Care"}},"creator":{"name":"QA Creator"}})
    .to_string();
    let doctor = json!({"name":"QA Doctor"}).to_string();
    let assistants = json!([{"name":"QA Assistant"}]).to_string();
    let imported = db::query!(
        r#"INSERT INTO medical_records
        (patient_name,medical_result_html,operasi_type,source_provider,remote_payload_json,
         remote_dpjp_json,remote_assistants_json,patient_dob,created_by)
        VALUES ('','QA','minor','medical_center',{payload},{doctor},{assistants},'2000-01-01',{actor.id})
        RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i32>("id")?;
    let local = db::query!(
        r#"INSERT INTO medical_records
        (patient_name,medical_result_html,operasi_type,created_by)
        VALUES ('Local QA','QA','minor',{actor.id}) RETURNING id"#
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i32>("id")?;
    app.get("/dashboard/specialist-operations?view=local")
        .acting_as(&actor)
        .await
        .assert_ok();
    let count = db::query!("SELECT count(*) AS total FROM medical_record_validation_findings WHERE medical_record_id={imported} AND source='offline'")
        .select_one().await?.unwrap().try_get::<i64>("total")?;
    assert_eq!(count, 0);
    app.assert_database_has(
        "medical_record_validation_findings",
        json!({"medical_record_id":local,"rule_key":"field_missing_patient_dob","source":"offline"}),
    )
    .await;
    Ok(())
}

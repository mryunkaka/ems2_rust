use app::jobs::roxy_response::{GenerateRoxyResponse, recover_queue};
use app::models::UserRh;
use laravel::db;
mod support;

use laravel::queue;
use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn roxy_legacy_history_and_send_are_scoped_and_idempotent(app: Application) -> laravel::Result<()> {
    let queued = queue::fake();
    let owner = create!(UserRh {
        full_name: "Roxy Legacy Owner",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Roxy Legacy Other",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let programmer = create!(UserRh {
        full_name: "Programmer Roxwood",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("INSERT INTO system_ai_settings (provider,is_enabled,gemini_api_key) VALUES ('gemini',1,'qa-key')")
        .statement()
        .await?;
    let payload = json!({"message":"Pertanyaan QA","conversation_id":null,"client_request_id":"0123456789abcdef0123456789abcdef"});
    app.post("/actions/roxy_chat_action.php")
        .acting_as(&owner)
        .json(payload.clone())
        .await
        .assert_json_path("success", true)
        .assert_json_path("reused", false);
    app.post("/actions/roxy_chat_action.php")
        .acting_as(&owner)
        .json(payload)
        .await
        .assert_json_path("success", true)
        .assert_json_path("reused", true);
    queued.assert_pushed_times::<GenerateRoxyResponse>(1);
    let id = db::query!("SELECT id FROM bot_conversations WHERE user_id={owner.id}")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i32>("id")?;
    let url = format!("/ajax/roxy_conversations.php?action=messages&conversation_id={id}");
    app.get("/ajax/roxy_conversations.php?action=list")
        .acting_as(&owner)
        .await
        .assert_json_path("conversations.0.id", id);
    app.get(&url)
        .acting_as(&owner)
        .await
        .assert_json_path("messages.0.content", "Pertanyaan QA")
        .assert_json_path("pending_jobs.0.status", "queued");
    app.get(&url).acting_as(&other).await.assert_not_found();
    app.get(&url)
        .acting_as(&programmer)
        .await
        .assert_json_path("messages.0.content", "Pertanyaan QA");
    app.post("/actions/roxy_chat_action.php")
        .acting_as(&programmer)
        .json(json!({"message":"Pertanyaan programmer","client_request_id":"abcdef0123456789abcdef0123456789"}))
        .await
        .assert_json_path("success", true);
    let programmer_chat = db::query!("SELECT id FROM bot_conversations WHERE user_id={programmer.id}")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i32>("id")?;
    app.get(&format!(
        "/ajax/roxy_conversations.php?action=messages&conversation_id={programmer_chat}"
    ))
    .acting_as(&programmer)
    .await
    .assert_json_path("pending_jobs.0.status", "queued");
    app.post("/ajax/roxy_conversations.php")
        .acting_as(&other)
        .json(json!({"action":"delete","conversation_id":id}))
        .await
        .assert_not_found();
    app.post("/ajax/roxy_conversations.php")
        .acting_as(&owner)
        .json(json!({"action":"delete","conversation_id":id}))
        .await
        .assert_json_path("success", true);
    app.get(&url).acting_as(&owner).await.assert_not_found();
    app.post("/ajax/roxy_conversations.php")
        .acting_as(&owner)
        .json(json!({"action":"delete_all"}))
        .await
        .assert_json_path("deleted_conversations", 0);
    Ok(())
}

#[laravel::test]
async fn roxy_cites_only_documents_accessible_to_the_requester(_app: Application) -> laravel::Result<()> {
    let _http = laravel::http::client::fake().with(
        "generativelanguage.googleapis.com/*",
        json!({"candidates":[{"content":{"parts":[{"text":json!({"answer":"Lihat SOP Alpha, SOP Beta, dan SOP Gamma.","expression":"netral","needs_deeper_research":false}).to_string()}]}}]}),
    );
    let user = create!(UserRh {
        full_name: "Roxy Document QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Medical Affair' WHERE id={user.id}")
        .statement()
        .await?;
    let folder = db::query!(
        "INSERT INTO document_folders (unit_code,division,name) VALUES ('roxwood','Medical Affair','QA') RETURNING id"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i32>("id")?;
    let mut ids = Vec::new();
    for (unit, division, title) in [
        ("roxwood", "Medical Affair", "SOP Alpha"),
        ("roxwood", "Executive", "SOP Beta"),
        ("other", "Medical Affair", "SOP Gamma"),
    ] {
        let id = db::query!("INSERT INTO document_files (unit_code,folder_id,division,title,original_filename,file_path,extracted_text,extraction_status) VALUES ({unit},{folder},{division},{title},'qa.txt','documents/qa.txt','Ketentuan SOP Alpha','done') RETURNING id")
            .select_one().await?.unwrap().try_get::<i32>("id")?;
        ids.push(id);
    }
    db::query!("INSERT INTO system_ai_settings (provider,is_enabled,gemini_api_key) VALUES ('gemini',1,'qa-key')")
        .statement()
        .await?;
    _app.post("/dashboard/roxy-chat")
        .acting_as(&user)
        .json(json!({"message":"Jelaskan SOP Alpha", "conversation_id":null}))
        .await
        .assert_redirect();
    let answer = db::query!("SELECT content FROM bot_messages WHERE user_id={user.id} AND sender='bot'")
        .select_one()
        .await?
        .unwrap()
        .try_get::<String>("content")?;
    assert!(answer.contains(&format!("/dashboard/documents/{}", ids[0])));
    assert!(!answer.contains(&format!("/dashboard/documents/{}", ids[1])));
    assert!(!answer.contains(&format!("/dashboard/documents/{}", ids[2])));
    Ok(())
}

#[laravel::test]
async fn roxy_recovery_does_not_duplicate_a_database_job(_app: Application) -> laravel::Result<()> {
    let row = db::query!("INSERT INTO system_ai_request_queue (job_type,requester_id,feature_label,references_json,dedupe_key,active_dedupe_key,queued_at) VALUES ('roxy_chat',1,'Chat Roxy',jsonb_build_object()::text,repeat('a',64),repeat('a',64),CURRENT_TIMESTAMP - INTERVAL '3 minutes') RETURNING id")
        .select_one().await?.unwrap();
    let request: i64 = row.try_get("id")?;
    db::query!("INSERT INTO jobs (queue,payload,attempts,available_at,created_at) VALUES ('interviews',jsonb_build_object('job','roxy.generate-response','data',jsonb_build_object('request_id',{request}))::text,0,CURRENT_TIMESTAMP,CURRENT_TIMESTAMP)")
        .statement().await?;
    assert_eq!(recover_queue().await?, 0);
    Ok(())
}

#[laravel::test]
async fn roxy_queue_persists_and_processes_without_the_browser(app: Application) -> laravel::Result<()> {
    let queued = queue::fake();
    let _http = laravel::http::client::fake().with(
        "generativelanguage.googleapis.com/*",
        json!({"candidates":[{"content":{"parts":[{"text":json!({"answer":"Jawaban antrean","expression":"netral","needs_deeper_research":false}).to_string()}]}}]}),
    );
    let user = create!(UserRh {
        full_name: "Roxy Queue QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("INSERT INTO system_ai_settings (provider,is_enabled,gemini_api_key) VALUES ('gemini',1,'qa-key')")
        .statement()
        .await?;
    app.post("/dashboard/roxy-chat")
        .acting_as(&user)
        .json(json!({"message":"Pertanyaan antrean", "conversation_id":null}))
        .await
        .assert_redirect();
    queued.assert_pushed_times::<GenerateRoxyResponse>(1);
    let row = db::query!("SELECT id,(references_json::jsonb->>'conversation_id')::integer AS conversation FROM system_ai_request_queue WHERE requester_id={user.id} AND job_type='roxy_chat' AND status='queued'")
        .select_one().await?.unwrap();
    let request: i64 = row.try_get("id")?;
    let conversation: i32 = row.try_get("conversation")?;
    app.get(&format!("/dashboard/roxy-chat/{conversation}"))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .has("pending.position");
    app.post("/dashboard/roxy-chat")
        .acting_as(&user)
        .json(json!({"message":"Pesan ganda", "conversation_id":conversation}))
        .await
        .assert_status(422);
    queued.assert_pushed_times::<GenerateRoxyResponse>(1);
    db::query!("UPDATE system_ai_request_queue SET references_json=jsonb_set(references_json::jsonb,ARRAY['last_dispatch_at'],to_jsonb((CURRENT_TIMESTAMP - INTERVAL '3 minutes')::text))::text WHERE id={request}")
        .statement().await?;
    assert_eq!(recover_queue().await?, 1);
    queued.assert_pushed_times::<GenerateRoxyResponse>(2);
    assert_eq!(recover_queue().await?, 0);
    db::query!("UPDATE system_ai_request_queue SET references_json=(references_json::jsonb - 'message_id')::text WHERE id={request}")
        .statement().await?;
    GenerateRoxyResponse { request_id: request }.handle().await?;
    GenerateRoxyResponse { request_id: request }.handle().await?;
    app.assert_database_has("system_ai_request_queue", json!({"id":request,"status":"completed"}))
        .await;
    app.assert_database_has(
        "bot_messages",
        json!({"conversation_id":conversation,"sender":"bot","content":"Jawaban antrean"}),
    )
    .await;
    let count: i64 =
        db::query!("SELECT count(*) AS n FROM bot_messages WHERE conversation_id={conversation} AND sender='bot'")
            .select_one()
            .await?
            .unwrap()
            .try_get("n")?;
    assert_eq!(count, 1);
    Ok(())
}

#[laravel::test]
async fn roxy_deleting_all_history_is_scoped_to_the_user_and_unit(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Roxy History QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Roxy Other QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    for (owner, unit) in [(user.id, "roxwood"), (user.id, "other"), (other.id, "roxwood")] {
        let row = db::query!(
            "INSERT INTO bot_conversations (unit_code,user_id,title) VALUES ({unit},{owner},'History QA') RETURNING id"
        )
        .select_one()
        .await?
        .unwrap();
        let id: i32 = row.try_get("id")?;
        db::query!(
            "INSERT INTO bot_messages (conversation_id,user_id,sender,content) VALUES ({id},{owner},'user','QA')"
        )
        .statement()
        .await?;
    }
    let foreign = db::query!(
        "SELECT id FROM bot_conversations WHERE user_id={user.id} AND unit_code='other' AND title='History QA'"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i32>("id")?;
    app.get(&format!("/dashboard/roxy-chat/{foreign}"))
        .acting_as(&user)
        .await
        .assert_not_found();
    app.post(&format!("/dashboard/roxy-chat/{foreign}/delete"))
        .acting_as(&user)
        .await
        .assert_not_found();
    app.post("/dashboard/roxy-chat/history/delete")
        .acting_as(&user)
        .await
        .assert_redirect();
    let rows = db::query!("SELECT user_id,unit_code FROM bot_conversations WHERE title='History QA'")
        .select()
        .await?;
    assert_eq!(rows.len(), 2);
    let messages = db::query!("SELECT id FROM bot_messages WHERE content='QA' AND conversation_id IN (SELECT id FROM bot_conversations WHERE title='History QA')")
        .select().await?;
    assert_eq!(messages.len(), 2);
    let remaining = db::query!("SELECT count(*) AS n FROM bot_messages WHERE user_id={user.id} AND conversation_id NOT IN (SELECT id FROM bot_conversations)")
        .select_one().await?.unwrap();
    assert_eq!(remaining.try_get::<i64>("n")?, 0);
    Ok(())
}

#[laravel::test]
async fn roxy_knowledge_and_conversations_are_scoped(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Roxy QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Roxy QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "other"
    })
    .await?;
    app.get("/dashboard/roxy-chat").await.assert_redirect_to("/login");
    app.get("/dashboard/roxy-knowledge")
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.post("/dashboard/roxy-knowledge").acting_as(&manager)
        .json(json!({"title":"Panduan QA","category":"Panduan","tags":"qa","content":"Panduan pengujian untuk unit aplikasi EMS."})).await.assert_redirect();
    let row = db::query!("SELECT id FROM bot_knowledge_base WHERE title='Panduan QA'")
        .select_one()
        .await?
        .unwrap();
    let id: i32 = row.try_get("id")?;
    app.post(&format!("/dashboard/roxy-knowledge/{id}/delete"))
        .acting_as(&staff)
        .await
        .assert_forbidden();
    app.post(&format!("/dashboard/roxy-knowledge/{id}/update"))
        .acting_as(&manager)
        .json(json!({"title":"Panduan QA baru","content":"Panduan pengujian yang telah diperbarui."}))
        .await
        .assert_redirect();
    app.post(&format!("/dashboard/roxy-knowledge/{id}/delete"))
        .acting_as(&manager)
        .await
        .assert_redirect();
    let row = db::query!(
        "INSERT INTO bot_conversations (unit_code,user_id,title) VALUES ('roxwood',{manager.id},'QA') RETURNING id"
    )
    .select_one()
    .await?
    .unwrap();
    let chat: i32 = row.try_get("id")?;
    db::query!(
        "INSERT INTO bot_messages (conversation_id,user_id,sender,content) VALUES ({chat},{manager.id},'user','QA')"
    )
    .statement()
    .await?;
    app.get(&format!("/dashboard/roxy-chat/{chat}"))
        .acting_as(&staff)
        .await
        .assert_not_found();
    app.get(&format!("/dashboard/roxy-chat/{chat}"))
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("RoxyChat");
    app.post(&format!("/dashboard/roxy-chat/{chat}/delete"))
        .acting_as(&manager)
        .await
        .assert_redirect();
    app.assert_database_missing("bot_messages", json!({"conversation_id":chat}))
        .await;
    app.get("/dashboard/ai-usage")
        .acting_as(&manager)
        .await
        .assert_redirect_to("/dashboard");
    app.get("/dashboard/roxy-monitoring")
        .acting_as(&manager)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    let programmer = create!(UserRh {
        full_name: "Programmer Roxwood",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/dashboard/ai-usage").acting_as(&programmer).await.assert_ok();
    app.get("/dashboard/roxy-monitoring")
        .acting_as(&programmer)
        .await
        .assert_ok();
    app.get("/dashboard/ai-settings")
        .acting_as(&manager)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn roxy_chat_uses_configured_provider_and_records_usage(app: Application) -> laravel::Result<()> {
    use laravel::http::client;
    let http = client::fake().with(
        "generativelanguage.googleapis.com/*",
        json!({
            "candidates":[{"content":{"parts":[{"text":json!({"answer":"Jawaban QA","expression":"happy","needs_deeper_research":false}).to_string()}]}}],
            "usageMetadata":{"promptTokenCount":5,"candidatesTokenCount":3,"totalTokenCount":8}
        }),
    );
    let user = create!(UserRh {
        full_name: "Roxy QA Chat",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("INSERT INTO system_ai_settings (provider,is_enabled,gemini_api_key,temperature,top_p,top_k) VALUES ('gemini',1,'qa-key',0.7,0.8,17)")
        .statement()
        .await?;
    app.post("/dashboard/roxy-chat")
        .acting_as(&user)
        .json(json!({"message":"Pertanyaan pengujian","conversation_id":null}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "bot_messages",
        json!({"user_id":user.id,"sender":"bot","content":"Jawaban QA","answer_source":"free_model","expression_tag":"happy"}),
    )
    .await;
    app.assert_database_has(
        "system_ai_request_logs",
        json!({"created_by":user.id,"feature_key":"roxy_chat","total_tokens":8,"success_flag":1}),
    )
    .await;
    let chat = db::query!("SELECT conversation_id FROM bot_messages WHERE user_id={user.id} AND sender='bot'")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i32>("conversation_id")?;
    app.get(&format!("/dashboard/roxy-chat/{chat}"))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("RoxyChat")
        .has("messages.1.answer_source");
    http.assert_sent(|r| r.url().contains("generateContent"));
    http.assert_sent(|r| {
        let data = r.data();
        data["generationConfig"]["temperature"] == json!(0.7)
            && data["generationConfig"]["topP"] == json!(0.8)
            && data["generationConfig"]["topK"] == json!(17)
            && data["generationConfig"]["responseMimeType"] == "application/json"
    });
    Ok(())
}

#[laravel::test]
async fn roxy_compares_document_versions_in_chronological_order(app: Application) -> laravel::Result<()> {
    let http = laravel::http::client::fake().with(
        "generativelanguage.googleapis.com/*",
        json!({"candidates":[{"content":{"parts":[{"text":json!({
            "answer":"Jawaban QA","expression":"netral","needs_deeper_research":false
        }).to_string()}]}}]}),
    );
    let user = create!(UserRh {
        full_name: "Roxy Version QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Medical Affair' WHERE id={user.id}")
        .statement()
        .await?;
    let folder = db::query!(
        "INSERT INTO document_folders (unit_code,division,name) VALUES ('roxwood','Medical Affair','QA') RETURNING id"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i32>("id")?;
    db::query!("INSERT INTO document_files (unit_code,folder_id,division,title,original_filename,file_path,extracted_text,extraction_status,updated_at) VALUES
        ('roxwood',{folder},'Medical Affair','SOP Nebulisasi Versi 1','a.txt','documents/a','nebulisasi lama','done','2025-01-01'),
        ('roxwood',{folder},'Medical Affair','SOP Nebulisasi Versi 2','b.txt','documents/b','nebulisasi baru','done','2026-01-01'),
        ('roxwood',{folder},'Medical Affair','Panduan Lain','c.txt','documents/c','nebulisasi lain','done','2026-02-01')")
        .statement().await?;
    db::query!("INSERT INTO system_ai_settings (provider,is_enabled,gemini_api_key) VALUES ('gemini',1,'qa-key')")
        .statement()
        .await?;
    app.post("/dashboard/roxy-chat")
        .acting_as(&user)
        .json(json!({"message":"Jelaskan nebulisasi","conversation_id":null}))
        .await
        .assert_redirect();
    http.assert_sent(|request| {
        let data = request.data();
        let prompt = data["systemInstruction"]["parts"][0]["text"]
            .as_str()
            .unwrap_or_default();
        prompt.contains("isi versi berbeda")
            && prompt
                .find("SOP Nebulisasi Versi 1")
                .zip(prompt.find("SOP Nebulisasi Versi 2"))
                .is_some_and(|(a, b)| a < b)
            && !prompt.contains("Panduan Lain")
    });
    db::query!("UPDATE document_files SET extracted_text='  NEBULISASI   LAMA  ' WHERE title='SOP Nebulisasi Versi 2'")
        .statement()
        .await?;
    app.post("/dashboard/roxy-chat")
        .acting_as(&user)
        .json(json!({"message":"SOP nebulisasi","conversation_id":null}))
        .await
        .assert_redirect();
    http.assert_sent(|request| {
        let data = request.data();
        data["systemInstruction"]["parts"][0]["text"]
            .as_str()
            .unwrap_or_default()
            .contains("isi seluruh versi sama setelah normalisasi")
    });
    http.assert_sent_count(2);
    Ok(())
}

#[laravel::test]
async fn roxy_searches_only_authorized_secretary_attachments(app: Application) -> laravel::Result<()> {
    let http = laravel::http::client::fake().with(
        "generativelanguage.googleapis.com/*",
        json!({"candidates":[{"content":{"parts":[{"text":json!({
            "answer":"Jawaban QA","expression":"netral","needs_deeper_research":false
        }).to_string()}]}}]}),
    );
    let manager = create!(UserRh {
        full_name: "Roxy Secretary Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Roxy Secretary Staff",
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
    db::query!("UPDATE user_rh SET division='Unassigned' WHERE id={staff.id}")
        .statement()
        .await?;
    db::query!("WITH p AS (INSERT INTO secretary_file_records (owner_division,file_code,reference_number,title,counterparty_name,document_date,created_by) VALUES ('Medical Affair','FILE-QA','REF','File QA','QA','2026-01-01',{manager.id}) RETURNING id) INSERT INTO secretary_file_record_attachments (record_id,file_path,extracted_text,extraction_status) SELECT id,'qa','nebulisasi filemarker','done' FROM p").statement().await?;
    db::query!("WITH p AS (INSERT INTO secretary_visit_agendas (owner_division,agenda_code,visitor_name,visit_purpose,visit_date,visit_time,location,pic_user_id,created_by) VALUES ('Medical Affair','VIS-QA','QA','Visit QA','2026-01-01','12:00','QA',{manager.id},{manager.id}) RETURNING id) INSERT INTO secretary_visit_agenda_attachments (agenda_id,file_path,extracted_text,extraction_status) SELECT id,'qa','nebulisasi visitmarker','manual' FROM p").statement().await?;
    db::query!("WITH p AS (INSERT INTO secretary_internal_coordinations (owner_division,coordination_code,title,division_scope,host_user_id,coordination_date,start_time,created_by) VALUES ('Medical Affair','CO-QA','Coord QA','Medical Affair',{manager.id},'2026-01-01','12:00',{manager.id}) RETURNING id) INSERT INTO secretary_internal_coordination_attachments (coordination_id,file_path,extracted_text,extraction_status) SELECT id,'qa','nebulisasi coordmarker','done' FROM p").statement().await?;
    db::query!("WITH p AS (INSERT INTO meeting_minutes (minutes_code,meeting_title,meeting_date,meeting_time,division_scope,participants,summary,created_by) VALUES ('MIN-QA','Minutes QA','2026-01-01','12:00','Medical Affair','QA','QA',{manager.id}) RETURNING id) INSERT INTO meeting_minutes_attachments (meeting_minutes_id,file_path,extracted_text,extraction_status) SELECT id,'qa','nebulisasi minutesmarker','done' FROM p").statement().await?;
    db::query!("WITH p AS (INSERT INTO incoming_letters (letter_code,institution_name,sender_name,sender_phone,meeting_topic,appointment_date,appointment_time,division_scope,target_user_id,target_name_snapshot,target_role_snapshot) VALUES ('IN-QA','QA','QA','QA','Incoming QA','2026-01-01','12:00','Medical Affair',{manager.id},'QA','Manager') RETURNING id) INSERT INTO incoming_letter_attachments (incoming_letter_id,file_path,extracted_text,extraction_status) SELECT id,'qa','nebulisasi incomingmarker','done' FROM p").statement().await?;
    db::query!("WITH p AS (INSERT INTO outgoing_letters (outgoing_code,institution_name,subject,letter_body,division_scope,created_by) VALUES ('OUT-QA','QA','Outgoing QA','QA','Medical Affair',{manager.id}) RETURNING id) INSERT INTO outgoing_letter_attachments (outgoing_letter_id,file_path,extracted_text,extraction_status) SELECT id,'qa','nebulisasi outgoingmarker','done' FROM p").statement().await?;
    db::query!("WITH p AS (INSERT INTO secretary_file_records (owner_division,file_code,reference_number,title,counterparty_name,document_date,created_by) VALUES ('Other','FILE-OTHER','REF','Other QA','QA','2026-01-01',{staff.id}) RETURNING id) INSERT INTO secretary_file_record_attachments (record_id,file_path,extracted_text,extraction_status) SELECT id,'qa','nebulisasi forbiddenmarker','done' FROM p").statement().await?;
    db::query!("INSERT INTO system_ai_settings (provider,is_enabled,gemini_api_key) VALUES ('gemini',1,'qa-key')")
        .statement()
        .await?;
    app.post("/dashboard/roxy-chat")
        .acting_as(&manager)
        .json(json!({"message":"nebulisasi","conversation_id":null}))
        .await
        .assert_redirect();
    http.assert_sent(|request| {
        let data = request.data();
        let prompt = data["systemInstruction"]["parts"][0]["text"]
            .as_str()
            .unwrap_or_default();
        [
            "filemarker",
            "visitmarker",
            "coordmarker",
            "minutesmarker",
            "incomingmarker",
            "outgoingmarker",
        ]
        .iter()
        .all(|marker| prompt.contains(marker))
            && !prompt.contains("forbiddenmarker")
    });
    app.post("/dashboard/roxy-chat")
        .acting_as(&staff)
        .json(json!({"message":"nebulisasi","conversation_id":null}))
        .await
        .assert_redirect();
    http.assert_sent(|request| {
        let data = request.data();
        let prompt = data["systemInstruction"]["parts"][0]["text"]
            .as_str()
            .unwrap_or_default();
        !prompt.contains("filemarker") && !prompt.contains("incomingmarker") && !prompt.contains("forbiddenmarker")
    });
    http.assert_sent_count(2);
    Ok(())
}

#[laravel::test]
async fn roxy_retrieves_knowledge_content_tags_and_relevant_document_sections(app: Application) -> laravel::Result<()> {
    let http = laravel::http::client::fake().with(
        "generativelanguage.googleapis.com/*",
        json!({"candidates":[{"content":{"parts":[{"text":json!({
            "answer":"Jawaban QA","expression":"netral","needs_deeper_research":false
        }).to_string()}]}}]}),
    );
    let user = create!(UserRh {
        full_name: "Roxy Retrieval QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Medical Affair' WHERE id={user.id}")
        .statement()
        .await?;
    db::query!("INSERT INTO bot_knowledge_base (unit_code,title,content,tags) VALUES ('roxwood','Panduan A','Langkah prosedur nebulisasi yang disetujui','nebulisasi'),('other','Panduan B','RAHASIA prosedur nebulisasi','nebulisasi')")
        .statement().await?;
    let folder = db::query!(
        "INSERT INTO document_folders (unit_code,division,name) VALUES ('roxwood','Medical Affair','QA') RETURNING id"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i32>("id")?;
    let document = format!(
        "1.1.1 Pendahuluan\n{}\n2.1.1 Prosedur nebulisasi\nBukti khusus nebulisasi\n3.1.1 Penutup",
        "pengantar ".repeat(900)
    );
    db::query!("INSERT INTO document_files (unit_code,folder_id,division,title,original_filename,file_path,extracted_text,extraction_status) VALUES ('roxwood',{folder},'Medical Affair','Panduan Klinis','qa.txt','documents/qa.txt',{document},'done')")
        .statement().await?;
    db::query!("INSERT INTO system_ai_settings (provider,is_enabled,gemini_api_key) VALUES ('gemini',1,'qa-key')")
        .statement()
        .await?;
    app.post("/dashboard/roxy-chat")
        .acting_as(&user)
        .json(json!({"message":"Bagaimana prosedur nebulisasi?","conversation_id":null}))
        .await
        .assert_redirect();
    http.assert_sent(|request| {
        let data = request.data();
        let prompt = data["systemInstruction"]["parts"][0]["text"]
            .as_str()
            .unwrap_or_default();
        prompt.contains("Langkah prosedur nebulisasi yang disetujui")
            && prompt.contains("Bukti khusus nebulisasi")
            && !prompt.contains("RAHASIA prosedur nebulisasi")
    });
    Ok(())
}

#[laravel::test]
async fn roxy_uses_openai_compatible_settings_and_accepts_fenced_json(app: Application) -> laravel::Result<()> {
    use laravel::http::client;
    let http = client::fake().with(
        "9router.saijaan.my.id/*",
        json!({"choices":[{"message":{"content":"\x60\x60\x60JSON\n{\"answer\":\"Jawaban penyedia\",\"expression\":\"unknown\",\"needs_deeper_research\":false}\n\x60\x60\x60"}}],
            "usage":{"prompt_tokens":4,"completion_tokens":2,"total_tokens":6}}),
    );
    let user = create!(UserRh {
        full_name: "Roxy Custom Provider QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("INSERT INTO system_ai_settings (provider,is_enabled,custom_api_key,custom_base_url,custom_default_model,temperature,top_p) VALUES ('openai_compatible',1,'qa-key','https://9router.saijaan.my.id/v1','qa-model',0.6,0.75)")
        .statement()
        .await?;
    app.post("/dashboard/roxy-chat")
        .acting_as(&user)
        .json(json!({"message":"Pertanyaan penyedia QA","conversation_id":null}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "bot_messages",
        json!({"user_id":user.id,"sender":"bot","content":"Jawaban penyedia","expression_tag":"netral","answer_source":"free_model"}),
    )
    .await;
    http.assert_sent(|r| {
        let data = r.data();
        r.url().ends_with("/v1/chat/completions")
            && r.has_header("authorization", "Bearer qa-key")
            && data["model"] == "qa-model"
            && data["temperature"] == json!(0.6)
            && data["top_p"] == json!(0.75)
            && data["response_format"]["type"] == "json_object"
    });
    Ok(())
}

#[laravel::test]
async fn roxy_requests_deeper_research_and_records_the_second_answer(app: Application) -> laravel::Result<()> {
    use laravel::http::client;
    let response = |answer: &str, expression: &str, research: bool| {
        json!({"candidates":[{"content":{"parts":[{"text":json!({
            "answer":answer,"expression":expression,"needs_deeper_research":research
        }).to_string()}]}}]})
    };
    let http = client::fake().with(
        "generativelanguage.googleapis.com/*",
        client::sequence()
            .push(response("Jawaban awal", "thinking", true))
            .push(response("Jawaban riset", "happy", false)),
    );
    let user = create!(UserRh {
        full_name: "Roxy Research QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("INSERT INTO system_ai_settings (provider,is_enabled,gemini_api_key) VALUES ('gemini',1,'qa-key')")
        .statement()
        .await?;
    app.post("/dashboard/roxy-chat")
        .acting_as(&user)
        .json(json!({"message":"Pertanyaan riset QA","conversation_id":null}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "bot_messages",
        json!({"user_id":user.id,"sender":"bot","content":"Jawaban riset","answer_source":"global_provider","expression_tag":"happy"}),
    )
    .await;
    app.assert_database_has(
        "system_ai_request_logs",
        json!({"created_by":user.id,"feature_key":"roxy_chat_deep_research","success_flag":1}),
    )
    .await;
    http.assert_sent_count(2);
    Ok(())
}

#[laravel::test]
async fn roxy_keeps_the_first_answer_when_deeper_research_fails(app: Application) -> laravel::Result<()> {
    use laravel::http::client;
    let http = client::fake().with(
        "generativelanguage.googleapis.com/*",
        client::sequence()
            .push(json!({"candidates":[{"content":{"parts":[{"text":json!({
                "answer":"Jawaban awal","expression":"thinking","needs_deeper_research":true
            }).to_string()}]}}]}))
            .push(503),
    );
    let user = create!(UserRh {
        full_name: "Roxy Research Fallback QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("INSERT INTO system_ai_settings (provider,is_enabled,gemini_api_key) VALUES ('gemini',1,'qa-key')")
        .statement()
        .await?;
    app.post("/dashboard/roxy-chat")
        .acting_as(&user)
        .json(json!({"message":"Pertanyaan fallback QA","conversation_id":null}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "bot_messages",
        json!({"user_id":user.id,"sender":"bot","content":"Jawaban awal","answer_source":"free_model","expression_tag":"thinking"}),
    )
    .await;
    app.assert_database_has(
        "system_ai_request_logs",
        json!({"created_by":user.id,"feature_key":"roxy_chat_deep_research","http_status":503,"success_flag":0}),
    )
    .await;
    http.assert_sent_count(2);
    Ok(())
}

#[laravel::test]
async fn roxy_corrections_are_reviewed_and_reused_within_unit(app: Application) -> laravel::Result<()> {
    use laravel::http::client;
    let _http = client::fake().with(
        "generativelanguage.googleapis.com/*",
        json!({"candidates":[{"content":{"parts":[{"text":json!({"answer":"Jawaban hasil QA","expression":"netral","needs_deeper_research":false}).to_string()}]}}]}),
    );
    let staff = create!(UserRh {
        full_name: "Roxy Staff Correction",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let manager = create!(UserRh {
        full_name: "Roxy Manager Correction",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let outsider = create!(UserRh {
        full_name: "Roxy Other Correction",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "other"
    })
    .await?;
    let chat = db::query!(
        "INSERT INTO bot_conversations (unit_code,user_id,title) VALUES ('roxwood',{staff.id},'QA') RETURNING id"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i32>("id")?;
    let question = db::query!("INSERT INTO bot_messages (conversation_id,user_id,sender,content) VALUES ({chat},{staff.id},'user','Panduan   QA medis') RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let answer = db::query!("INSERT INTO bot_messages (conversation_id,user_id,sender,content,reply_to_message_id) VALUES ({chat},{staff.id},'bot','Jawaban lama',{question}) RETURNING id")
        .select_one().await?.unwrap().try_get::<i32>("id")?;
    let path = format!("/dashboard/roxy-chat/messages/{answer}/correction");
    let data = json!({"corrected_answer":"Panduan yang telah diperiksa manager."});
    app.post(&path)
        .acting_as(&outsider)
        .json(data.clone())
        .await
        .assert_not_found();
    let legacy = "/actions/roxy_correction_action.php";
    let legacy_data = json!({"original_message_id":answer,"corrected_answer":"Panduan yang telah diperiksa manager."});
    app.post(legacy)
        .acting_as(&outsider)
        .json(legacy_data.clone())
        .await
        .assert_not_found()
        .assert_json_path("success", false);
    let answer_id = answer.to_string();
    app.post(legacy)
        .acting_as(&staff)
        .form([
            ("original_message_id", answer_id.as_str()),
            ("corrected_answer", "Panduan yang telah diperiksa manager."),
        ])
        .await
        .assert_ok()
        .assert_json_path("success", true);
    app.post(legacy)
        .acting_as(&staff)
        .json(legacy_data)
        .await
        .assert_status(409)
        .assert_json_path("success", false);
    app.post(&path)
        .acting_as(&staff)
        .json(data.clone())
        .await
        .assert_status(422);
    app.post(&path).acting_as(&staff).json(data).await.assert_status(422);
    let correction = db::query!("SELECT id FROM bot_answer_corrections WHERE original_message_id={answer}")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i32>("id")?;
    let review = format!("/dashboard/roxy-corrections/{correction}/review");
    app.post(&review)
        .acting_as(&staff)
        .json(json!({"decision":"verify","note":"Sudah diperiksa"}))
        .await
        .assert_forbidden();
    app.post(&review)
        .acting_as(&outsider)
        .json(json!({"decision":"verify","note":"Sudah diperiksa"}))
        .await
        .assert_status(422);
    app.assert_database_missing("bot_learned_answers", json!({"source_correction_id":correction}))
        .await;
    app.post("/actions/roxy_correction_review_action.php")
        .acting_as(&staff)
        .json(json!({"correction_id":correction,"decision":"verify","verification_note":"Sudah diperiksa"}))
        .await
        .assert_forbidden();
    let correction_id = correction.to_string();
    app.post("/actions/roxy_correction_review_action.php")
        .acting_as(&manager)
        .form([
            ("correction_id", correction_id.as_str()),
            ("decision", "verify"),
            ("verification_note", "Sudah diperiksa"),
        ])
        .await
        .assert_redirect_to("/dashboard/roxy-corrections");
    app.assert_database_has(
        "bot_answer_corrections",
        json!({"id":correction,"verification_status":"verified"}),
    )
    .await;
    db::query!("INSERT INTO system_ai_settings (provider,is_enabled,gemini_api_key,default_model) VALUES ('gemini',1,'qa-key','qa-model')").statement().await?;
    app.post("/dashboard/roxy-chat")
        .acting_as(&staff)
        .json(json!({"message":" panduan qa medis ","conversation_id":chat}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "bot_learned_answers",
        json!({"source_correction_id":correction,"times_reused":1}),
    )
    .await;
    app.assert_database_has(
        "bot_messages",
        json!({"conversation_id":chat,"sender":"bot","answer_source":"learned_correction"}),
    )
    .await;
    Ok(())
}

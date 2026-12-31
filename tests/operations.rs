use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn legacy_ai_settings_preserve_keys_and_validate_custom_models(app: Application) -> laravel::Result<()> {
    let admin = create!(UserRh {
        full_name: "Programmer Roxwood",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Legacy AI Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let path = "/dashboard/ai_settings_action.php?action=save";
    let form = [
        ("provider", "openai_compatible"),
        ("is_enabled", "1"),
        ("custom_provider", "QA"),
        ("custom_base_url", "https://9router.saijaan.my.id/v1"),
        ("custom_default_model", "openai/gpt-4o-mini"),
    ];
    app.post(path).acting_as(&staff).form(form).await.assert_forbidden();
    app.get("/dashboard/ai-settings").acting_as(&admin).await.assert_ok();
    db::query!("UPDATE system_ai_settings SET custom_api_key='qa-stored-key'")
        .statement()
        .await?;
    app.post(path).acting_as(&admin).form(form).await.assert_redirect();
    app.assert_database_has("system_ai_settings",json!({"provider":"openai_compatible","custom_default_model":"openai/gpt-4o-mini","custom_api_key":"qa-stored-key"})).await;
    app.post("/dashboard/ai_settings_action.php?action=test_connection")
        .acting_as(&admin)
        .form([("provider", "gemini")])
        .await
        .assert_redirect();
    app.assert_database_missing(
        "system_ai_request_queue",
        json!({"job_type":"ai_connection_test","requester_id":admin.id}),
    )
    .await;
    app.post(path)
        .acting_as(&admin)
        .form([
            ("provider", "openai_compatible"),
            ("custom_base_url", "http://127.0.0.1"),
            ("custom_default_model", "openai/gpt-4o-mini"),
        ])
        .await
        .assert_redirect();
    app.assert_database_has(
        "system_ai_settings",
        json!({"custom_base_url":"https://9router.saijaan.my.id/v1"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn custom_provider_namespaced_model_can_be_tested(app: Application) -> laravel::Result<()> {
    let _http = laravel::http::client::fake().with(
        "9router.saijaan.my.id/*",
        json!({"choices":[{"message":{"content":"OK"}}]}),
    );
    let admin = create!(UserRh {
        full_name: "Programmer Roxwood",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/dashboard/ai-settings").acting_as(&admin).await.assert_ok();
    db::query!("UPDATE system_ai_settings SET provider='openai_compatible',is_enabled=1,custom_api_key='qa-key',custom_base_url='https://9router.saijaan.my.id/v1',custom_default_model='openai/gpt-4o-mini'")
        .statement().await?;
    app.post("/dashboard/ai-settings/connection-test")
        .acting_as(&admin)
        .await
        .assert_redirect();
    app.assert_database_has(
        "system_ai_request_logs",
        json!({"feature_key":"ai_connection_test","model_name":"openai/gpt-4o-mini","success_flag":1}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn ai_connection_queue_recovers_and_reports_failed_provider(app: Application) -> laravel::Result<()> {
    use app::jobs::ai_connection_test::{TestAiConnection, recover_queue};
    let queue = laravel::queue::fake();
    let _http = laravel::http::client::fake().with("generativelanguage.googleapis.com/*", 401);
    let admin = create!(UserRh {
        full_name: "Programmer Roxwood",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/dashboard/ai-settings").acting_as(&admin).await.assert_ok();
    db::query!("UPDATE system_ai_settings SET provider='gemini',is_enabled=1,gemini_api_key='qa-key',default_model='gemini-2.5-flash'")
        .statement().await?;
    app.post("/dashboard/ai-settings/connection-test")
        .acting_as(&admin)
        .await
        .assert_redirect();
    app.post("/dashboard/ai-settings/connection-test")
        .acting_as(&admin)
        .await
        .assert_redirect();
    queue.assert_pushed_times::<TestAiConnection>(1);
    let id: i64 = db::query!(
        "SELECT id FROM system_ai_request_queue WHERE job_type='ai_connection_test' AND requester_id={admin.id}"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get("id")?;
    db::query!("UPDATE system_ai_request_queue SET references_json=jsonb_set(references_json::jsonb,ARRAY['last_dispatch_at'],to_jsonb((CURRENT_TIMESTAMP - INTERVAL '3 minutes')::text))::text WHERE id={id}")
        .statement()
        .await?;
    assert_eq!(recover_queue().await?, 1);
    queue.assert_pushed_times::<TestAiConnection>(2);
    assert_eq!(recover_queue().await?, 0);
    TestAiConnection { request_id: id }.handle().await?;
    app.assert_database_has("system_ai_request_queue", json!({"id":id,"status":"failed"}))
        .await;
    app.assert_database_has(
        "system_ai_request_logs",
        json!({"feature_key":"ai_connection_test","http_status":401,"success_flag":0}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn ai_connection_test_is_restricted_and_records_provider_result(app: Application) -> laravel::Result<()> {
    let _http = laravel::http::client::fake().with(
        "generativelanguage.googleapis.com/*",
        json!({"candidates":[{"content":{"parts":[{"text":"OK"}]}}]}),
    );
    let admin = create!(UserRh {
        full_name: "dr. Programmer Roxwood",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "AI Connection QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    app.get("/dashboard/ai-settings").acting_as(&admin).await.assert_ok();
    db::query!("UPDATE system_ai_settings SET provider='gemini',is_enabled=1,gemini_api_key='qa-key',default_model='gemini-2.5-flash'")
        .statement().await?;
    let route = "/dashboard/ai-settings/connection-test";
    app.post(route).acting_as(&staff).await.assert_forbidden();
    app.post(route).acting_as(&admin).await.assert_redirect();
    app.assert_database_has(
        "system_ai_request_queue",
        json!({"job_type":"ai_connection_test","requester_id":admin.id,"status":"completed"}),
    )
    .await;
    app.assert_database_has(
        "system_ai_request_logs",
        json!({"feature_key":"ai_connection_test","created_by":admin.id,"success_flag":1}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn storage_cleanup_preserves_referenced_and_unmanaged_files(app: Application) -> laravel::Result<()> {
    let admin = create!(UserRh {
        full_name: "Programmer Roxwood",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Storage Cleanup QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let folder = format!("medical_records/qa-storage-{stamp}");
    let root = std::path::Path::new("storage/app/private").join(&folder);
    std::fs::create_dir_all(&root).map_err(laravel::Error::from)?;
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(root.clone());
    std::fs::write(root.join("used.jpg"), b"QA").map_err(laravel::Error::from)?;
    std::fs::write(root.join("unused.jpg"), b"QA").map_err(laravel::Error::from)?;
    let used = format!("{folder}/used.jpg");
    let unused = format!("{folder}/unused.jpg");
    let stored_reference = used.replace('/', "\\");
    let contract = format!("{folder}/contract.jpg");
    let contract_reference = format!("storage/{contract}");
    std::fs::write(root.join("contract.jpg"), b"QA").map_err(laravel::Error::from)?;
    db::query!("UPDATE user_rh SET file_kontrak_kerja={contract_reference} WHERE id={staff.id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET file_ktp={stored_reference} WHERE id={staff.id}")
        .statement()
        .await?;
    app.get("/dashboard/storage-audit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("references.0.path", contract.as_str())
        .equals("references.0.sources.0", "user_rh.file_kontrak_kerja");
    let body = json!({"paths":[used,unused,contract,"migration-backups/private.dump","../secret"],"confirmation":"HAPUS FILE"});
    let route = "/dashboard/storage-audit/delete-files";
    app.post(route)
        .acting_as(&staff)
        .json(body.clone())
        .await
        .assert_forbidden();
    app.post(route)
        .acting_as(&admin)
        .json(json!({"paths":[unused],"confirmation":"wrong"}))
        .await
        .assert_status(422);
    app.post(route).acting_as(&admin).json(body).await.assert_redirect();
    assert!(root.join("used.jpg").exists());
    assert!(root.join("contract.jpg").exists());
    assert!(!root.join("unused.jpg").exists());
    std::fs::write(root.join("legacy.jpg"), b"QA").map_err(laravel::Error::from)?;
    let legacy = "/dashboard/storage_audit.php";
    let legacy_path = format!("storage/{folder}/legacy.jpg");
    let used_path = format!("storage/{used}");
    app.post(legacy)
        .acting_as(&staff)
        .form([
            ("action", "delete_orphan_file"),
            ("relative_path", legacy_path.as_str()),
        ])
        .await
        .assert_forbidden();
    app.post(legacy)
        .acting_as(&admin)
        .form([("action", "delete_orphan_file"), ("relative_path", used_path.as_str())])
        .await
        .assert_forbidden();
    app.post(legacy)
        .acting_as(&admin)
        .form([
            ("action", "delete_orphan_file"),
            ("relative_path", legacy_path.as_str()),
        ])
        .await
        .assert_redirect();
    assert!(!root.join("legacy.jpg").exists());
    assert!(root.join("used.jpg").exists());
    Ok(())
}

#[laravel::test]
async fn operations_require_programmer_and_ai_settings_preserve_keys(app: Application) -> laravel::Result<()> {
    let admin = create!(UserRh {
        full_name: "Programmer Roxwood",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Operations QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='Executive' WHERE id={admin.id}")
        .statement()
        .await?;
    for path in [
        "/dashboard/deployment-monitoring",
        "/dashboard/storage-audit",
        "/dashboard/database-tools",
        "/dashboard/ai-settings",
    ] {
        app.get(path)
            .acting_as(&staff)
            .header("Accept", "application/json")
            .await
            .assert_forbidden();
        app.get(path).acting_as(&admin).await.assert_ok();
    }
    db::query!("INSERT INTO system_ai_request_queue (job_type,requester_id,feature_label,references_json,dedupe_key,status) VALUES ('qa',{admin.id},'QA Running','[]',repeat('a',64),'running'),('qa',{staff.id},'QA Waiting','[]',repeat('b',64),'queued')")
        .statement().await?;
    db::query!(
        "INSERT INTO system_ai_prompt_templates (feature_key,title,version_label) VALUES ('qa','QA Template','v1')"
    )
    .statement()
    .await?;
    app.get("/dashboard/ai-settings")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .has("monitor.active_jobs.0")
        .has("monitor.waiting_jobs.0")
        .has("monitor.templates.0");
    db::query!("UPDATE system_ai_settings SET custom_api_key='qa-key-preserved'")
        .statement()
        .await?;
    app.post("/dashboard/ai-settings").acting_as(&admin).json(json!({"provider":"gemini","enabled":"1","custom_provider":"OpenAI-Compatible",
        "custom_base_url":"","custom_default_model":"","default_model":"gemini-2.5-flash","summary_model":"gemini-2.5-flash",
        "interview_question_model":"gemini-2.5-flash","criteria_scoring_model":"gemini-2.5-flash","temperature":"0.40","top_p":"0.95",
        "top_k":40,"max_output_tokens":2048,"timeout_seconds":30,"daily_request_limit":0,"concurrent":1,"queue_size":50,
        "gemini_api_key":"","custom_api_key":""})).await.assert_redirect();
    app.assert_database_has(
        "system_ai_settings",
        json!({"custom_api_key":"qa-key-preserved","provider":"gemini","daily_request_limit":0}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn database_backup_download_requires_programmer_access(app: Application) -> laravel::Result<()> {
    let staff = create!(UserRh {
        full_name: "Backup QA Staff",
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
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let path = "/dashboard/database-tools/backups/export-123.emsbackup";
    app.get(path).await.assert_redirect_to("/login");
    app.get(path)
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get("/dashboard/database-tools/backups/not-a-backup")
        .acting_as(&programmer)
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test]
async fn legacy_database_tools_preserve_access_and_restore_confirmation(app: Application) -> laravel::Result<()> {
    use laravel::http::client::Attachment;

    let staff = create!(UserRh {
        full_name: "Database QA Staff",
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
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let path = "/dashboard/database_tools.php";
    app.get(path).await.assert_redirect_to("/login");
    app.get(path)
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get("/dashboard/database_tools.php?export=1")
        .acting_as(&programmer)
        .await
        .assert_redirect_to("/dashboard/database-tools/export-sql");
    app.get("/dashboard/database_tools.php?download=..%2Fprivate")
        .acting_as(&programmer)
        .await
        .assert_not_found();
    app.get("/dashboard/database_tools.php?download=export-123.emsbackup")
        .acting_as(&programmer)
        .await
        .assert_redirect_to("/dashboard/database-tools/backups/export-123.emsbackup");
    app.post(path)
        .acting_as(&staff)
        .form([
            ("action", "import"),
            ("confirm_replace", "GANTI SELURUH DATABASE"),
            ("pin", "qa-pin"),
        ])
        .attach("sql_file", Attachment::fake("invalid.sql", 1))
        .await
        .assert_forbidden();
    app.post(path)
        .acting_as(&programmer)
        .form([("action", "import"), ("confirm_replace", "SALAH"), ("pin", "qa-pin")])
        .attach("sql_file", Attachment::fake("invalid.sql", 1))
        .await
        .assert_redirect();
    Ok(())
}

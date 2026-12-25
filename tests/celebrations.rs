use app::models::UserRh;
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn legacy_celebration_notices_limit_requests_per_user(app: Application) -> laravel::Result<()> {
    let viewer = create!(UserRh {
        full_name: "QA Notice Rate Viewer",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "QA Notice Rate Other",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    for _ in 0..10 {
        app.get("/actions/work_anniversary_notices.php")
            .acting_as(&viewer)
            .await
            .assert_ok();
    }
    app.get("/actions/work_anniversary_notices.php")
        .acting_as(&viewer)
        .await
        .assert_status(429);
    app.get("/actions/work_anniversary_notices.php")
        .acting_as(&other)
        .await
        .assert_ok();
    app.get("/actions/birthday_notices.php")
        .acting_as(&viewer)
        .await
        .assert_ok();
    Ok(())
}

#[laravel::test]
async fn legacy_celebrations_preserve_response_and_unit_permissions(app: Application) -> laravel::Result<()> {
    let viewer = create!(UserRh {
        full_name: "QA Legacy Viewer",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let colleague = create!(UserRh {
        full_name: "QA Legacy Colleague",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "QA Legacy Other",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    let id = colleague.id as i32;
    let other_id = other.id as i32;
    db::query!("UPDATE user_rh SET tanggal_lahir_ic=((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - INTERVAL '25 years')::date, tanggal_masuk=((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - INTERVAL '3 years')::date, last_farmasi_web_login_at=CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' WHERE id IN ({id},{other_id})")
        .statement().await?;
    db::query!("INSERT INTO work_anniversary_greetings (user_id,anniversary_year,greeting) VALUES ({id},EXTRACT(YEAR FROM CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::smallint,REPEAT('a',2400))")
        .statement().await?;
    db::query!("UPDATE user_rh SET position='Co. Asst',division='Divisi Medis' WHERE id={id}")
        .statement()
        .await?;
    app.get("/actions/birthday_notices.php")
        .acting_as(&viewer)
        .await
        .assert_ok()
        .assert_json_fragment(json!({"success":true}))
        .assert_json_fragment(json!({"id":id,"name":"QA Legacy Colleague","age":25,"turning_age":25,"position":"Co. Asst","division":"Medis"}));
    app.get("/actions/work_anniversary_notices.php")
        .acting_as(&viewer)
        .await
        .assert_ok()
        .assert_json_path("pending", json!([]))
        .assert_json_fragment(json!({"id":id,"years":3,"image_url":"","position":"Co. Asst","division":"Medis"}));
    app.get("/actions/work_anniversary_notices.php?mode=generate")
        .acting_as(&viewer)
        .await
        .assert_status(405);
    app.post(&format!(
        "/actions/work_anniversary_notices.php?mode=generate&user_id={other_id}"
    ))
    .acting_as(&viewer)
    .await
    .assert_status(404);
    Ok(())
}

#[laravel::test]
async fn birthday_viewer_and_inactive_anniversary_follow_source_rules(app: Application) -> laravel::Result<()> {
    let viewer = create!(UserRh {
        full_name: "QA Birthday Viewer",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let colleague = create!(UserRh {
        full_name: "QA Birthday Colleague",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET tanggal_lahir_ic=((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - INTERVAL '25 years')::date WHERE id IN ({viewer.id},{colleague.id})")
        .statement().await?;
    app.get("/celebrations")
        .acting_as(&viewer)
        .await
        .assert_json_path("items", json!([]));
    db::query!("UPDATE user_rh SET tanggal_lahir_ic=NULL WHERE id={viewer.id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET tanggal_masuk=((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - INTERVAL '3 years')::date WHERE id={colleague.id}")
        .statement().await?;
    app.get("/celebrations")
        .acting_as(&viewer)
        .await
        .assert_json_fragment(json!({"id":colleague.id,"kind":"birthday","years":25}))
        .assert_json_path("items.0.kind", "birthday");
    db::query!("UPDATE user_rh SET tanggal_lahir_ic=NULL WHERE id={colleague.id}")
        .statement()
        .await?;
    app.get("/celebrations")
        .acting_as(&viewer)
        .await
        .assert_json_path("items", json!([]));
    Ok(())
}

#[laravel::test]
async fn celebrations_show_only_current_unit_and_preserve_existing_greetings(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "QA Celebration Viewer",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let colleague = create!(UserRh {
        full_name: "QA Celebration Colleague",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "QA Celebration Other",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    let colleague_id = colleague.id as i32;
    let other_id = other.id as i32;
    db::query!("UPDATE user_rh SET tanggal_lahir_ic = ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - INTERVAL '25 years')::date, tanggal_masuk = ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - INTERVAL '3 years')::date, last_farmasi_web_login_at = CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' WHERE id IN ({colleague_id},{other_id})")
        .statement().await?;
    db::query!("INSERT INTO work_anniversary_greetings (user_id,anniversary_year,greeting) VALUES ({colleague_id},EXTRACT(YEAR FROM CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::smallint,REPEAT('QA greeting',240))")
        .statement().await?;
    app.get("/celebrations")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_json_fragment(json!({"id":colleague_id,"kind":"birthday","years":25}))
        .assert_json_fragment(
            json!({"id":colleague_id,"kind":"anniversary","years":3,"greeting":"QA greeting".repeat(240)}),
        );
    app.post(&format!("/celebrations/anniversaries/{other_id}"))
        .acting_as(&user)
        .await
        .assert_status(404);
    app.post(&format!("/celebrations/anniversaries/{colleague_id}"))
        .acting_as(&user)
        .await
        .assert_json_fragment(json!({"status":"existing"}));
    Ok(())
}

#[laravel::test]
async fn anniversary_generation_is_deduplicated_and_uses_configured_provider(app: Application) -> laravel::Result<()> {
    use app::jobs::work_anniversaries::GenerateWorkAnniversary;
    use laravel::http::client;
    use laravel::queue;
    use laravel::storage;

    let _disk = storage::fake("local")?;

    let viewer = create!(UserRh {
        full_name: "QA Anniversary Viewer",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let colleague = create!(UserRh {
        full_name: "QA Anniversary Colleague",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id = colleague.id as i32;
    db::query!(
        "UPDATE user_rh SET last_farmasi_web_login_at = CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' WHERE id={id}"
    )
    .statement()
    .await?;
    db::query!("UPDATE user_rh SET tanggal_masuk = ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::date - INTERVAL '3 years')::date WHERE id={id}")
        .statement().await?;
    db::query!("INSERT INTO system_ai_settings (provider,is_enabled,gemini_api_key) VALUES ('gemini',1,'qa-key')")
        .statement()
        .await?;
    db::query!("INSERT INTO work_anniversary_greetings (user_id,anniversary_year,greeting) VALUES ({id},EXTRACT(YEAR FROM CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::smallint,'Apresiasi lama')")
        .statement().await?;
    let year = db::query!("SELECT EXTRACT(YEAR FROM CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::integer AS year")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i32>("year")?;
    let references = json!({"user_id":id,"year":year}).to_string();
    db::query!("INSERT INTO system_ai_request_queue (job_type,requester_id,feature_label,references_json,dedupe_key,status) VALUES ('work_anniversary_generate',{id},'QA',{references},'old-qa-anniversary','completed')")
        .statement().await?;
    let queued = queue::fake();
    app.post(&format!("/celebrations/anniversaries/{id}"))
        .acting_as(&viewer)
        .await
        .assert_json_fragment(json!({"status":"queued"}));
    app.post(&format!("/celebrations/anniversaries/{id}"))
        .acting_as(&viewer)
        .await
        .assert_json_fragment(json!({"status":"existing"}));
    queued.assert_pushed_times::<GenerateWorkAnniversary>(1);
    let request = db::query!("SELECT id,EXTRACT(YEAR FROM CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')::integer AS year FROM system_ai_request_queue WHERE job_type='work_anniversary_generate' ORDER BY id DESC LIMIT 1")
        .select_one().await?.unwrap();
    let request_id = request.try_get::<i64>("id")?;
    let year = request.try_get::<i32>("year")?;
    let greeting = "Apresiasi QA untuk rekan kerja. ".repeat(100);
    let http = client::fake().with(
        "*/models/gemini-3.1-flash-image:generateContent",
        json!({"candidates":[{"content":{"parts":[{"inlineData":{"mimeType":"image/png",
            "data":"iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/aXcAAAAASUVORK5CYII="}}]}}]}),
    ).with(
        "generativelanguage.googleapis.com/*",
        json!({"candidates":[{"content":{"parts":[{"text":json!({
            "greeting":greeting,"image_prompt":"Pemandangan simbolis perjalanan pelayanan."
        }).to_string()}]}}]}),
    );
    GenerateWorkAnniversary {
        request_id,
        user_id: id,
        year,
    }
    .handle()
    .await?;
    http.assert_sent_count(2);
    let image_path = format!("storage/work_anniversary/{id}_{year}.png");
    assert!(storage::exists(&image_path).await?);
    let image_url = format!("/ajax/secure_file.php?path={image_path}");
    app.get(&image_url).acting_as(&viewer).await.assert_ok();
    app.assert_database_has("system_ai_request_queue", json!({"id":request_id,"status":"completed"}))
        .await;
    app.assert_database_has(
        "work_anniversary_greetings",
        json!({"user_id":id,"anniversary_year":year,"greeting":greeting.trim()}),
    )
    .await;
    app.get("/celebrations")
        .acting_as(&viewer)
        .await
        .assert_ok()
        .assert_json_fragment(json!({"id":id,"kind":"anniversary","greeting":greeting.trim(),"image_url":image_url}));
    Ok(())
}

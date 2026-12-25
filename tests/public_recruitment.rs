use app::models::UserRh;
use app::recruitment::assessment;
use laravel::db;
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;
use std::collections::BTreeMap;

async fn open_assistant_portal() -> laravel::Result<()> {
    db::query!(
        "INSERT INTO recruitment_portal_settings (id,track,is_open,current_batch)
                VALUES (250,'assistant_manager',1,1) ON CONFLICT (track) DO UPDATE SET is_open=1,current_batch=1"
    )
    .statement()
    .await?;
    Ok(())
}

fn gate(track: &str, citizen: &str) -> serde_json::Value {
    json!({format!("public_recruitment_{track}"): {"citizen":citizen,"name":"QA Applicant"}})
}

#[laravel::test]
async fn switching_recruitment_tracks_replaces_the_previous_gate(app: Application) -> laravel::Result<()> {
    open_assistant_portal().await?;
    let staff = create!(UserRh {
        full_name: "QA Gate Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff"
    })
    .await?;
    db::query!("UPDATE user_rh SET citizen_id='QAGATESTAF' WHERE id={staff.id}")
        .statement()
        .await?;
    let medical = json!({
        "public_recruitment_medical": {"citizen":"QAMEDICAL", "name":"QA Medical"},
        "public_recruitment_started_medical": 1,
        "recruitment_chat_medical": "qa-chat"
    });
    app.post("/public/ga_recruitment.php")
        .with_session(medical.clone())
        .form([("ic_name", "QA Staff"), ("citizen_id", "QAGATESTAF")])
        .await
        .assert_redirect_to("/public/recruitment/assistant-manager/form")
        .assert_session_present("public_recruitment_assistant-manager")
        .assert_session_missing("public_recruitment_medical")
        .assert_session_missing("public_recruitment_started_medical")
        .assert_session_missing("recruitment_chat_medical");
    app.post("/public/ga_recruitment.php")
        .with_session(medical)
        .form([("ic_name", "QA Staff"), ("citizen_id", "UNKNOWN")])
        .await
        .assert_session_present("public_recruitment_medical");
    app.post("/public/index.php")
        .with_session(json!({
            "public_recruitment_assistant-manager": {"citizen":"QAGATESTAF","name":"QA Staff"},
            "public_recruitment_started_assistant-manager": 1,
            "recruitment_chat_assistant-manager": "qa-chat"
        }))
        .form([("ic_name", "QA Medical"), ("citizen_id", "QAMEDICAL")])
        .await
        .assert_redirect_to("/public/recruitment/medical/form")
        .assert_session_present("public_recruitment_medical")
        .assert_session_missing("public_recruitment_assistant-manager")
        .assert_session_missing("public_recruitment_started_assistant-manager")
        .assert_session_missing("recruitment_chat_assistant-manager");
    Ok(())
}

#[laravel::test]
async fn legacy_recruitment_access_uses_native_gate_and_portal_rules(app: Application) -> laravel::Result<()> {
    open_assistant_portal().await?;
    app.post("/public/index.php")
        .form([("ic_name", "QA Applicant"), ("citizen_id", "qa-legacy-123")])
        .await
        .assert_redirect_to("/public/recruitment/medical/form");
    app.post("/public/ga_recruitment.php")
        .form([("ic_name", "QA Applicant"), ("citizen_id", "UNKNOWNSTAFF")])
        .await
        .assert_redirect();
    let user = create!(UserRh {
        full_name: "QA Legacy Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff"
    })
    .await?;
    db::query!("UPDATE user_rh SET citizen_id='QALEGACYSTAFF' WHERE id={user.id}")
        .statement()
        .await?;
    app.post("/public/ga_recruitment.php")
        .form([("ic_name", "QA Legacy Staff"), ("citizen_id", "qalegacystaff")])
        .await
        .assert_redirect_to("/public/recruitment/assistant-manager/form");
    for (url, track) in [
        ("/public/index.php?reset=1", "medical"),
        ("/public/ga_recruitment.php?reset=1", "assistant-manager"),
    ] {
        app.get(url)
            .with_session(gate(track, "QALEGACY"))
            .await
            .assert_redirect_to(&format!("/public/recruitment/{track}"));
    }
    for (url, track) in [
        ("/public/recruitment_form.php", "medical"),
        ("/public/recruitment_form_assistant_manager.php", "assistant-manager"),
    ] {
        app.get(url)
            .await
            .assert_redirect_to(&format!("/public/recruitment/{track}"));
        app.get(url)
            .with_session(gate(track, "QALEGACY"))
            .await
            .assert_redirect_to(&format!("/public/recruitment/{track}/form"));
    }
    Ok(())
}

#[laravel::test]
async fn legacy_recruitment_posts_share_native_validation_and_session(app: Application) -> laravel::Result<()> {
    let session = gate("medical", "QALEGACY");
    let png = include_bytes!("fixtures/recruitment-document.png");
    let fields = [
        ("recruitment_type", "medical_candidate"),
        ("citizen_id", "QALEGACY"),
        ("ic_name", "QA Applicant"),
        ("ooc_age", "20"),
        ("jenis_kelamin", "Perempuan"),
        ("ic_phone", "12345"),
        ("medical_experience", "Experience"),
        ("city_duration", "2 minggu"),
        ("online_schedule", "19.00-23.00"),
        ("other_city_responsibility", "None"),
        ("motivation", "Motivation"),
        ("work_principle", "Principles"),
        ("academy_ready", "ya"),
        ("rule_commitment", "ya"),
        ("duty_duration", "2 jam"),
    ];
    app.post("/public/recruitment_submit.php")
        .with_session(gate("medical", "OTHER"))
        .form(fields)
        .await
        .assert_status(403);
    app.post("/public/recruitment_submit.php")
        .with_session(session.clone())
        .attach("ktp_ic", Attachment::from_data(png.to_vec(), "ktp.png"))
        .attach("skb", Attachment::from_data(png.to_vec(), "skb.png"))
        .attach("sim", Attachment::from_data(png.to_vec(), "sim.png"))
        .form(fields)
        .await
        .assert_redirect_to("/public/recruitment/medical/assessment");
    let row = db::query!("SELECT id,jenis_kelamin FROM medical_applicants WHERE citizen_id='QALEGACY'")
        .select_one()
        .await?
        .expect("legacy application saved");
    let id: i32 = row.try_get("id")?;
    assert_eq!(row.try_get::<String>("jenis_kelamin")?, "Perempuan");
    let mut answers: BTreeMap<String, String> = assessment::questions(false, id)
        .into_iter()
        .map(|q| (format!("q{}", q.id), "ya".to_owned()))
        .collect();
    answers.insert("applicant_id".into(), id.to_string());
    answers.insert("recruitment_type".into(), "medical_candidate".into());
    app.post("/public/ai_test_submit.php")
        .with_session(session.clone())
        .form(&answers)
        .await
        .assert_status(403);
    let mut started = session;
    started["public_recruitment_started_medical"] = json!(1);
    app.post("/public/ai_test_submit.php")
        .with_session(started.clone())
        .form(&answers)
        .await
        .assert_redirect_to("/public/recruitment/medical/done");
    app.assert_database_has("medical_applicants", json!({"id":id,"status":"ai_completed"}))
        .await;
    answers.insert("applicant_id".into(), (id + 1).to_string());
    app.post("/public/ai_test_submit.php")
        .with_session(started)
        .form(&answers)
        .await
        .assert_status(403);
    for doc in db::query!("SELECT file_path FROM applicant_documents WHERE applicant_id={id}")
        .select()
        .await?
    {
        let path: String = doc.try_get("file_path")?;
        storage::disk("local")?.delete(&path).await?;
    }
    Ok(())
}

#[laravel::test]
async fn assistant_staff_search_returns_exact_active_verified_matches_only(app: Application) -> laravel::Result<()> {
    open_assistant_portal().await?;
    let user = create!(UserRh {
        full_name: "QA Search Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff"
    })
    .await?;
    db::query!("UPDATE user_rh SET citizen_id='QASEARCH123',no_hp_ic='555123' WHERE id={user.id}")
        .statement()
        .await?;
    app.get("/ajax/search_recruitment_user.php?q=qasearch123")
        .await
        .assert_json_path("items.0.full_name", "QA Search Staff")
        .assert_json_path("items.0.documents_complete", false)
        .assert_json_missing_path("items.0.no_hp_ic");
    app.get("/ajax/search_recruitment_user.php?q=QASEARCH")
        .await
        .assert_json(json!({"items":[]}));
    db::query!("UPDATE user_rh SET is_active=0 WHERE id={user.id}")
        .statement()
        .await?;
    app.get("/ajax/search_recruitment_user.php?q=QASEARCH123")
        .await
        .assert_json(json!({"items":[]}));
    db::query!("INSERT INTO recruitment_portal_settings (id,track,is_open) VALUES (251,'assistant_manager',0) ON CONFLICT (track) DO UPDATE SET is_open=0")
        .statement().await?;
    app.get("/ajax/search_recruitment_user.php?q=QASEARCH123")
        .await
        .assert_json(json!({"items":[]}));
    Ok(())
}

#[laravel::test]
async fn legacy_recruitment_closed_links_select_the_correct_portal(app: Application) -> laravel::Result<()> {
    app.get("/public/recruitment_closed.php")
        .await
        .assert_redirect_to("/public/recruitment/medical");
    for track in ["assistant_manager", "assistant-manager", "ASSISTEN%20MANAGER"] {
        app.get(&format!("/public/recruitment_closed.php?track={track}"))
            .await
            .assert_redirect_to("/public/recruitment/assistant-manager");
    }
    app.get("/public/recruitment_closed.php?track=https%3A%2F%2Fexample.com")
        .await
        .assert_redirect_to("/public/recruitment/medical");
    app.post("/public/recruitment/assistant-manager/reset")
        .with_session(gate("assistant-manager", "QASTAFF"))
        .await
        .assert_redirect_to("/public/recruitment/assistant-manager");
    Ok(())
}

#[laravel::test]
async fn medical_recruitment_submits_documents_assessment_and_prevents_duplicates(
    app: Application,
) -> laravel::Result<()> {
    app.get("/public/recruitment/medical")
        .await
        .assert_ok()
        .assert_inertia()
        .component("PublicRecruitment");
    app.get("/public/recruitment/medical/form").await.assert_status(403);
    app.post("/public/recruitment/medical")
        .form([("name", "QA Applicant"), ("citizen", "qa-123")])
        .await
        .assert_redirect();
    let session = gate("medical", "QA123");
    app.get("/public/recruitment/medical/form")
        .with_session(session.clone())
        .await
        .assert_ok();
    let png = include_bytes!("fixtures/recruitment-document.png");
    app.post("/public/recruitment/medical/form")
        .with_session(session.clone())
        .attach("ktp_ic", Attachment::from_data(png.to_vec(), "ktp.png"))
        .attach("skb", Attachment::from_data(png.to_vec(), "skb.png"))
        .attach("sim", Attachment::from_data(png.to_vec(), "sim.png"))
        .form([
            ("name", "QA Applicant"),
            ("gender", "Laki-laki"),
            ("phone", "12345"),
            ("age", "20"),
            ("experience", "-"),
            ("city_duration", "2 minggu"),
            ("online_schedule", "19.00-23.00"),
            ("other_responsibility", "-"),
            ("motivation", "QA motivation"),
            ("work_principle", "QA principles"),
            ("academy_ready", "ya"),
            ("rule_commitment", "ya"),
            ("duty_duration", "2 jam"),
        ])
        .await
        .assert_redirect();
    let row = db::query!("SELECT id,status FROM medical_applicants WHERE citizen_id='QA123'")
        .select_one()
        .await?
        .expect("application saved");
    let id: i32 = row.try_get("id")?;
    assert_eq!(row.try_get::<String>("status")?, "ai_test");
    let docs = db::query!("SELECT file_path FROM applicant_documents WHERE applicant_id={id}")
        .select()
        .await?;
    assert_eq!(docs.len(), 3);
    app.get("/public/recruitment/medical/assessment")
        .with_session(session.clone())
        .await
        .assert_ok()
        .assert_inertia()
        .component("PublicRecruitment");
    app.post("/public/recruitment/medical/assessment")
        .with_session(session.clone())
        .json(json!({"answers":{}}))
        .await
        .assert_status(403);
    app.post("/public/recruitment/medical/assessment/start")
        .with_session(session.clone())
        .await
        .assert_redirect();
    let mut session = session;
    session["public_recruitment_started_medical"] = json!(1);
    let answers: BTreeMap<_, _> = assessment::questions(false, id)
        .into_iter()
        .map(|q| (q.id, "ya"))
        .collect();
    app.post("/public/recruitment/medical/assessment")
        .with_session(session.clone())
        .json(json!({"answers":{"1":"ya"}}))
        .await
        .assert_status(422);
    app.post("/public/recruitment/medical/assessment")
        .with_session(session.clone())
        .json(json!({"answers":answers}))
        .await
        .assert_redirect();
    app.assert_database_has("medical_applicants", json!({"id":id,"status":"ai_completed"}))
        .await;
    app.post("/public/recruitment/medical/assessment")
        .with_session(session)
        .json(json!({"answers":answers}))
        .await
        .assert_status(422);
    for doc in docs {
        let path: String = doc.try_get("file_path")?;
        storage::disk("local")?.delete(&path).await?;
    }
    Ok(())
}

#[laravel::test]
async fn assistant_recruitment_requires_active_staff_and_honors_closed_portal(app: Application) -> laravel::Result<()> {
    open_assistant_portal().await?;
    let user = create!(UserRh {
        full_name: "QA Recruitment Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff"
    })
    .await?;
    db::query!("UPDATE user_rh SET citizen_id='QASTAFF',no_hp_ic='12345',jenis_kelamin='Perempuan',division='Medis',tanggal_masuk=DATE '2026-01-01' WHERE id={user.id}")
        .statement().await?;
    app.post("/public/recruitment/assistant-manager")
        .json(json!({"name":"QA","citizen":"UNKNOWN"}))
        .await
        .assert_status(422);
    app.post("/public/recruitment/assistant-manager")
        .json(json!({"name":"QA","citizen":"QASTAFF"}))
        .await
        .assert_redirect();
    app.get("/public/recruitment/assistant-manager/form")
        .with_session(gate("assistant-manager", "QASTAFF"))
        .await
        .assert_ok()
        .assert_inertia()
        .component("PublicRecruitment");
    db::query!("UPDATE recruitment_portal_settings SET is_open=0 WHERE track='assistant_manager'")
        .statement()
        .await?;
    db::query!("INSERT INTO recruitment_portal_settings (id,track,is_open,closed_message) VALUES (250,'assistant_manager',0,'QA closed') ON CONFLICT (track) DO UPDATE SET is_open=0,closed_message='QA closed'")
        .statement().await?;
    app.get("/public/recruitment/assistant-manager")
        .with_session(json!({
            "public_recruitment_assistant-manager": {"citizen":"QASTAFF","name":"QA Staff"},
            "public_recruitment_started_assistant-manager": 1,
            "recruitment_chat_assistant-manager": "qa-chat",
            "public_recruitment_medical": {"citizen":"QAMEDICAL","name":"QA Medical"}
        }))
        .await
        .assert_ok()
        .assert_session_missing("public_recruitment_assistant-manager")
        .assert_session_missing("public_recruitment_started_assistant-manager")
        .assert_session_missing("recruitment_chat_assistant-manager")
        .assert_session_missing("public_recruitment_medical")
        .assert_inertia()
        .component("PublicRecruitment");
    for path in [
        "/public/recruitment/assistant-manager/form",
        "/public/recruitment/assistant-manager/assessment",
        "/public/recruitment/assistant-manager/done",
        "/public/recruitment_form_assistant_manager.php",
    ] {
        app.get(path)
            .with_session(gate("assistant-manager", "QASTAFF"))
            .await
            .assert_redirect_to("/public/recruitment/assistant-manager")
            .assert_session_missing("public_recruitment_assistant-manager");
    }
    app.post("/public/ga_recruitment.php")
        .with_session(gate("assistant-manager", "QASTAFF"))
        .form([("ic_name", "QA Staff"), ("citizen_id", "QASTAFF")])
        .await
        .assert_redirect_to("/public/recruitment/assistant-manager")
        .assert_session_missing("public_recruitment_assistant-manager");
    Ok(())
}

#[laravel::test]
async fn assistant_application_uses_verified_identity_duty_and_recovered_documents(
    app: Application,
) -> laravel::Result<()> {
    open_assistant_portal().await?;
    use sha2::{Digest, Sha256};
    let user = create!(UserRh {
        full_name: "QA Verified Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff"
    })
    .await?;
    let id = user.id as i32;
    let disk = storage::disk("local")?;
    let png = include_bytes!("fixtures/recruitment-document.png");
    let mut paths = Vec::new();
    for kind in ["ktp", "skb", "sim", "kta"] {
        let path = if kind == "kta" {
            format!("user-documents/recovered/qa-{id}-{kind}.png")
        } else {
            format!("user-documents/qa-{id}-{kind}.png")
        };
        disk.put(&path, png.as_slice()).await?;
        paths.push(path);
    }
    let original = format!("storage/legacy/qa-{id}.png");
    let hash: String = Sha256::digest(original.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let recovered = &paths[3];
    let ktp = &paths[0];
    let skb = &paths[1];
    let sim = &paths[2];
    db::query!("INSERT INTO user_document_recoveries (user_id,reference_hash,file_path,reason,restored_by) VALUES ({id},{hash},{recovered},'QA',{id})").statement().await?;
    db::query!("UPDATE user_rh SET citizen_id='QASTAFF2',no_hp_ic='555123',jenis_kelamin='Perempuan',division='Medis',tanggal_masuk=DATE '2025-01-01',file_ktp={ktp},file_skb={skb},file_sim={sim},file_kta={original} WHERE id={id}")
        .statement().await?;
    db::query!("INSERT INTO user_farmasi_sessions (user_id,medic_name,session_start,session_end,duration_seconds) VALUES ({id},'QA Verified Staff',TIMESTAMP '2026-12-17 19:00:00',TIMESTAMP '2026-12-17 21:00:00',7200)")
        .statement().await?;
    let input = json!({"verified_user_id":id,"age":22,"name":"Untrusted Name","gender":"Laki-laki","phone":"000",
        "experience":"e".repeat(80),"city_duration":"Untrusted","online_schedule":"Untrusted",
        "other_responsibility":"r".repeat(30),"motivation":"m".repeat(120),"work_principle":"w".repeat(120),
        "academy_ready":"ya","rule_commitment":"ya","duty_duration":"Untrusted"});
    let mut stale = input.clone();
    stale["verified_user_id"] = json!(id + 1);
    app.post("/public/recruitment/assistant-manager/form")
        .with_session(gate("assistant-manager", "QASTAFF2"))
        .json(stale)
        .await
        .assert_status(422);
    app.post("/public/recruitment/assistant-manager/form")
        .with_session(gate("assistant-manager", "QASTAFF2"))
        .json(input)
        .await
        .assert_redirect();
    let row = db::query!("SELECT id,ic_name,ic_phone,jenis_kelamin,city_duration,online_schedule,duty_duration,target_division FROM medical_applicants WHERE citizen_id='QASTAFF2'")
        .select_one().await?.expect("assistant application saved");
    assert_eq!(row.try_get::<String>("ic_name")?, "QA Verified Staff");
    assert_eq!(row.try_get::<String>("ic_phone")?, "555123");
    assert_eq!(row.try_get::<String>("jenis_kelamin")?, "Perempuan");
    assert_eq!(row.try_get::<String>("target_division")?, "Medis");
    assert!(
        row.try_get::<String>("online_schedule")?
            .contains("Malam jam 19:00-21:00")
    );
    assert_eq!(row.try_get::<String>("duty_duration")?, "Rata-rata 2 jam per hari");
    let applicant_id: i32 = row.try_get("id")?;
    let docs = db::query!("SELECT file_path FROM applicant_documents WHERE applicant_id={applicant_id}")
        .select()
        .await?;
    assert_eq!(docs.len(), 4);
    for doc in docs {
        disk.delete(&doc.try_get::<String>("file_path")?).await?;
    }
    for path in paths {
        disk.delete(&path).await?;
    }
    Ok(())
}

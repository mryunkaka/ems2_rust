use app::models::UserRh;
mod support;

use laravel::testing::prelude::*;
use support::create;

async fn process_training_generation() -> laravel::Result<()> {
    let request_id: i64 = laravel::db::query!(
        "SELECT id FROM system_ai_request_queue WHERE job_type='training_group_generate' ORDER BY id DESC LIMIT 1"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get("id")?;
    app::jobs::training_groups::GenerateTrainingGroups { request_id }
        .handle()
        .await?;
    let status: String = laravel::db::query!("SELECT status FROM system_ai_request_queue WHERE id={request_id}")
        .select_one()
        .await?
        .unwrap()
        .try_get("status")?;
    assert_eq!(status, "completed");
    Ok(())
}

#[laravel::test]
async fn training_generation_is_queued_deduplicated_and_rechecks_access(app: Application) -> laravel::Result<()> {
    use app::jobs::training_groups::GenerateTrainingGroups;
    use laravel::{db, queue};
    let manager = create!(UserRh {
        full_name: "Queued Training QA",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let queued = queue::fake();
    for _ in 0..2 {
        app.post("/dashboard/training-groups")
            .acting_as(&manager)
            .json(json!({"batch":20,"group_size":3,"mentor_ids":[]}))
            .await
            .assert_redirect();
    }
    queued.assert_pushed_times::<GenerateTrainingGroups>(1);
    let request_id: i64 = db::query!(
        "SELECT id FROM system_ai_request_queue WHERE job_type='training_group_generate' AND requester_id={manager.id}"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get("id")?;
    app.assert_database_has("system_ai_request_queue", json!({"id":request_id,"status":"queued"}))
        .await;
    db::query!("UPDATE user_rh SET is_active=0 WHERE id={manager.id}")
        .statement()
        .await?;
    GenerateTrainingGroups { request_id }.handle().await?;
    app.assert_database_has("system_ai_request_queue", json!({"id":request_id,"status":"failed"}))
        .await;
    Ok(())
}

#[laravel::test]
async fn training_generation_recovers_missing_jobs_and_expires_running_work(app: Application) -> laravel::Result<()> {
    use app::jobs::training_groups::{GenerateTrainingGroups, recover_generation};
    use laravel::{db, queue};
    let manager = create!(UserRh {
        full_name: "Recovery Training QA",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let queued = queue::fake();
    app.post("/dashboard/training-groups")
        .acting_as(&manager)
        .json(json!({"batch":19,"group_size":3,"mentor_ids":[]}))
        .await
        .assert_redirect();
    let id: i64 = db::query!(
        "SELECT id FROM system_ai_request_queue WHERE job_type='training_group_generate' AND requester_id={manager.id}"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get("id")?;
    db::query!("UPDATE system_ai_request_queue SET references_json=jsonb_set(references_json::jsonb,ARRAY['last_dispatch_at'],to_jsonb((CURRENT_TIMESTAMP-INTERVAL '3 minutes')::text))::text WHERE id={id}").statement().await?;
    assert_eq!(recover_generation().await?, 1);
    queued.assert_pushed_times::<GenerateTrainingGroups>(2);
    db::query!("UPDATE system_ai_request_queue SET status='running',lease_expires_at=CURRENT_TIMESTAMP-INTERVAL '1 second' WHERE id={id}").statement().await?;
    assert_eq!(recover_generation().await?, 0);
    app.assert_database_has("system_ai_request_queue", json!({"id":id,"status":"failed"}))
        .await;
    Ok(())
}

#[laravel::test]
async fn availability_displays_normalized_online_user_labels_within_unit(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Availability Labels QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Assisten Manager",
        unit_code: "roxwood"
    })
    .await?;
    laravel::db::query!("UPDATE user_rh SET division='Medical', position='general_practitioner' WHERE id={user.id}")
        .statement()
        .await?;
    app.post("/actions/toggle_user_availability.php")
        .acting_as(&user)
        .json(json!({"status":"online"}))
        .await
        .assert_json_path("success", true);
    app.get("/dashboard/user-availability")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("UserAvailability")
        .equals("online.0.name", "Availability Labels QA")
        .equals("online.0.division", "Medis")
        .equals("online.0.role", "Assisten Manager")
        .equals("online.0.position", "Dokter Umum");
    Ok(())
}

#[laravel::test]
async fn legacy_availability_returns_json_and_preserves_session_history(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Availability QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let path = "/actions/toggle_user_availability.php";
    app.post(path)
        .acting_as(&user)
        .json(json!({"status":"invalid"}))
        .await
        .assert_json_path("success", false);
    for _ in 0..2 {
        app.post(path)
            .acting_as(&user)
            .json(json!({"status":"online"}))
            .await
            .assert_json_path("success", true)
            .assert_json_path("status", "online");
    }
    app.assert_database_has(
        "training_user_availability",
        json!({"user_id":user.id,"status":"online","current_session_number":1}),
    )
    .await;
    app.post(path)
        .acting_as(&user)
        .json(json!({"status":"offline"}))
        .await
        .assert_json_path("success", true)
        .assert_json_path("status", "offline");
    app.assert_database_has(
        "training_user_availability_sessions",
        json!({"user_id":user.id,"session_number":1,"end_reason":"manual_offline"}),
    )
    .await;
    app.assert_database_has(
        "training_user_availability",
        json!({"user_id":user.id,"status":"offline","current_session_number":0}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn training_groups_require_online_members_and_preserve_closed_history(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Training QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    let trainee = create!(UserRh {
        full_name: "Training QA Trainee",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        batch: 23,
        unit_code: "roxwood"
    })
    .await?;
    laravel::db::query!("UPDATE user_rh SET position='trainee' WHERE id={trainee.id}")
        .statement()
        .await?;
    let path = "/dashboard/training-groups";
    app.get(path).await.assert_redirect_to("/login");
    app.get("/dashboard/training-groups?batch=23")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("TrainingGroups");
    app.post("/dashboard/training-groups/presence")
        .acting_as(&manager)
        .json(json!({"status":"online"}))
        .await
        .assert_redirect();
    app.post("/dashboard/training-groups/presence")
        .acting_as(&trainee)
        .json(json!({"status":"online"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "training_user_availability",
        json!({"user_id":trainee.id,"status":"online"}),
    )
    .await;
    app.get("/dashboard/user-availability?unit=roxwood")
        .acting_as(&manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("UserAvailability");
    app.get("/dashboard/user-availability?unit=alta")
        .acting_as(&trainee)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    app.get("/dashboard/user-availability?unit=alta")
        .acting_as(&manager)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    let input = json!({"batch":23,"group_size":5,"mentor_ids":[]});
    app.post(path)
        .acting_as(&trainee)
        .json(input.clone())
        .await
        .assert_forbidden();
    app.post(path)
        .acting_as(&manager)
        .json(input.clone())
        .await
        .assert_redirect();
    app.post(path).acting_as(&manager).json(input).await.assert_redirect();
    app.assert_database_has("training_groups", json!({"batch":23,"status":"closed"}))
        .await;
    app.assert_database_has(
        "training_group_members",
        json!({"user_id":trainee.id,"member_role":"trainee","is_active":1}),
    )
    .await;
    app.get("/dashboard/training-groups/export?batch=23")
        .acting_as(&manager)
        .await
        .assert_ok();
    laravel::db::query!("UPDATE user_rh SET jenis_kelamin='Perempuan' WHERE id={trainee.id}")
        .statement()
        .await?;
    let text = app
        .get("/dashboard/training-groups/export?batch=23&format=text")
        .acting_as(&manager)
        .await;
    text.assert_ok();
    let body = text.text();
    assert!(body.contains("Kelompok Aktif Batch 23"));
    assert!(body.contains("Training QA Trainee / Trainee / Perempuan"));
    app.get("/dashboard/training-groups/export?batch=23&format=text")
        .acting_as(&trainee)
        .header("Accept", "application/json")
        .await
        .assert_status(403);
    app.post("/dashboard/training-groups/close")
        .acting_as(&manager)
        .json(json!({"batch":23}))
        .await
        .assert_redirect();
    app.assert_database_has("training_groups", json!({"batch":23,"status":"closed"}))
        .await;
    app.post("/dashboard/training-groups/presence")
        .acting_as(&trainee)
        .json(json!({"status":"offline","return_to":"availability"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "training_user_availability",
        json!({"user_id":trainee.id,"status":"offline"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn training_group_source_snapshots_follow_account_unit(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Training Source QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    laravel::db::query!(
        "INSERT INTO training_group_source_snapshots (unit_code,batch,data)
         VALUES ('roxwood',9,jsonb_build_object('registered',3,'online',0,'managers_online',1,'members',jsonb_build_array())),
                ('alta',9,jsonb_build_object('registered',7,'online',0,'managers_online',2,'members',jsonb_build_array()))"
    ).statement().await?;
    app.get("/dashboard/training-groups?batch=9&unit=alta")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("TrainingGroups")
        .equals("source.data.registered", 3)
        .equals("source.data.managers_online", 1);
    let director = create!(UserRh {
        full_name: "Training Director QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director",
        unit_code: "roxwood"
    })
    .await?;
    laravel::db::query!("UPDATE user_rh SET can_view_all_units=1 WHERE id={director.id}")
        .statement()
        .await?;
    app.get("/dashboard/training-groups?batch=9&unit=alta")
        .acting_as(&director)
        .await
        .assert_ok()
        .assert_inertia()
        .component("TrainingGroups")
        .equals("unit", "alta")
        .equals("source.data.registered", 7);
    Ok(())
}

#[laravel::test]
async fn training_groups_balance_and_fill_late_online_members(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Group Balance Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "alta"
    })
    .await?;
    app.post("/dashboard/training-groups/presence")
        .acting_as(&manager)
        .json(json!({"status":"online"}))
        .await
        .assert_redirect();
    for (name, gender) in [
        ("Balance One", "Perempuan"),
        ("Balance Two", "Perempuan"),
        ("Balance Three", "Laki-laki"),
        ("Balance Four", "Laki-laki"),
    ] {
        let member = create!(UserRh {
            full_name: name,
            password: "qa-pin",
            is_active: 1,
            is_verified: 1,
            role: "Staff",
            batch: 24,
            unit_code: "alta"
        })
        .await?;
        laravel::db::query!("UPDATE user_rh SET position='trainee',jenis_kelamin={gender} WHERE id={member.id}")
            .statement()
            .await?;
        app.post("/dashboard/training-groups/presence")
            .acting_as(&member)
            .json(json!({"status":"online"}))
            .await
            .assert_redirect();
    }
    app.post("/dashboard/training-groups")
        .acting_as(&manager)
        .json(json!({"batch":24,"group_size":3,"mentor_ids":[]}))
        .await
        .assert_redirect();
    process_training_generation().await?;
    let rows = laravel::db::query!(
        "SELECT g.id, count(*) FILTER (WHERE m.member_role='trainee') AS trainees,
         count(*) FILTER (WHERE m.member_role='trainee' AND u.jenis_kelamin='Perempuan') AS women
         FROM training_groups g JOIN training_group_members m ON m.group_id=g.id AND m.is_active=1
         JOIN user_rh u ON u.id=m.user_id WHERE g.unit_code='alta' AND g.batch=24 AND g.status='active'
         GROUP BY g.id"
    )
    .select()
    .await?;
    assert_eq!(rows.len(), 2);
    for row in rows {
        assert_eq!(row.try_get::<i64>("trainees")?, 2);
        assert_eq!(row.try_get::<i64>("women")?, 1);
    }
    let late = create!(UserRh {
        full_name: "Balance Late",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        batch: 24,
        unit_code: "alta"
    })
    .await?;
    laravel::db::query!("UPDATE user_rh SET position='paramedic' WHERE id={late.id}")
        .statement()
        .await?;
    app.post("/dashboard/training-groups/presence")
        .acting_as(&late)
        .json(json!({"status":"online"}))
        .await
        .assert_redirect();
    app.get("/dashboard/training-groups?batch=24")
        .acting_as(&manager)
        .await
        .assert_ok();
    app.assert_database_has(
        "training_group_members",
        json!({
            "user_id":late.id,"member_role":"trainee","assignment_source":"auto_online_fill","is_active":1
        }),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn training_group_ai_identity_uses_validated_catalog(app: Application) -> laravel::Result<()> {
    use app::jobs::training_groups::GenerateGroupIdentities;
    use laravel::db;
    use laravel::http::client;
    use laravel::queue;
    let manager = create!(UserRh {
        full_name: "Identity QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "alta"
    })
    .await?;
    let trainee = create!(UserRh {
        full_name: "Identity QA Trainee",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        batch: 25,
        unit_code: "alta"
    })
    .await?;
    db::query!("UPDATE user_rh SET position='trainee' WHERE id={trainee.id}")
        .statement()
        .await?;
    app.post("/dashboard/training-groups/presence")
        .acting_as(&trainee)
        .json(json!({"status":"online"}))
        .await
        .assert_redirect();
    db::query!("INSERT INTO system_ai_settings (provider,is_enabled,gemini_api_key) VALUES ('gemini',1,'qa-key')")
        .statement()
        .await?;
    let queued = queue::fake();
    app.post("/dashboard/training-groups")
        .acting_as(&manager)
        .json(json!({"batch":25,"group_size":3,"mentor_ids":[]}))
        .await
        .assert_redirect();
    process_training_generation().await?;
    queued.assert_pushed_times::<GenerateGroupIdentities>(1);
    let request_id = db::query!(
        "SELECT id FROM system_ai_request_queue WHERE job_type='training_group_identity' ORDER BY id DESC LIMIT 1"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i64>("id")?;
    let group = db::query!("SELECT id FROM training_groups WHERE unit_code='alta' AND batch=25 AND status='active'")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i32>("id")?;
    let answer =
        json!({"groups":[{"group_number":1,"name":"Kelompok USG","philosophy":"Ketelitian membaca situasi.","mentor_summary":"Mentor mendukung koordinasi."}]})
            .to_string();
    let http = client::fake().with(
        "generativelanguage.googleapis.com/*",
        json!({"candidates":[{"content":{"parts":[{"text":answer}]}}]}),
    );
    GenerateGroupIdentities {
        request_id,
        actor: manager.id as i32,
        unit: "alta".into(),
        batch: 25,
        groups: vec![group],
    }
    .handle()
    .await?;
    http.assert_sent_count(1);
    app.assert_database_has(
        "training_groups",
        json!({"id":group,"group_name":"Kelompok USG","group_philosophy":"Ketelitian membaca situasi.","mentor_summary":"Mentor mendukung koordinasi."}),
    )
    .await;
    app.assert_database_has("system_ai_request_queue", json!({"id":request_id,"status":"completed"}))
        .await;
    Ok(())
}

#[laravel::test]
async fn going_online_fills_all_active_batches_in_the_unit(app: Application) -> laravel::Result<()> {
    let trainee = create!(UserRh {
        full_name: "Late Batch QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        batch: 22,
        unit_code: "alta"
    })
    .await?;
    laravel::db::query!("UPDATE user_rh SET position='trainee' WHERE id={trainee.id}")
        .statement()
        .await?;
    laravel::db::query!(
        "INSERT INTO training_groups (unit_code,batch,group_code,group_name,target_member_count)
         VALUES ('alta',21,'QA21','QA Batch 21',2),('alta',22,'QA22','QA Batch 22',2),
                ('roxwood',22,'QA-R22','QA Other Unit',2)"
    )
    .statement()
    .await?;
    for _ in 0..2 {
        app.post("/dashboard/training-groups/presence")
            .acting_as(&trainee)
            .json(json!({"status":"online"}))
            .await
            .assert_redirect();
    }
    app.assert_database_has(
        "training_group_members",
        json!({
            "user_id":trainee.id,"member_role":"trainee","assignment_source":"auto_online_fill","is_active":1
        }),
    )
    .await;
    let rows = laravel::db::query!(
        "SELECT g.batch,g.unit_code FROM training_group_members m
         JOIN training_groups g ON g.id=m.group_id WHERE m.user_id={trainee.id} AND m.is_active=1"
    )
    .select()
    .await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].try_get::<i32>("batch")?, 22);
    assert_eq!(rows[0].try_get::<String>("unit_code")?, "alta");
    app.post("/dashboard/training-groups/presence")
        .acting_as(&trainee)
        .json(json!({"status":"offline"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "training_user_availability",
        json!({
            "user_id":trainee.id,"status":"offline","current_session_number":0
        }),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn changed_role_uses_separate_training_assignments(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Training Role Change QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        batch: 24,
        unit_code: "alta"
    })
    .await?;
    laravel::db::query!("UPDATE user_rh SET position='trainee' WHERE id={user.id}")
        .statement()
        .await?;
    laravel::db::query!(
        "INSERT INTO training_groups (unit_code,batch,group_code,group_name,target_member_count)
         VALUES ('alta',24,'QA24','QA Batch 24',2)"
    )
    .statement()
    .await?;
    app.post("/dashboard/training-groups/presence")
        .acting_as(&user)
        .json(json!({"status":"online"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "training_group_members",
        json!({
            "user_id":user.id,"member_role":"trainee","is_active":1
        }),
    )
    .await;
    laravel::db::query!("UPDATE user_rh SET role='Manager' WHERE id={user.id}")
        .statement()
        .await?;
    app.get("/dashboard/user-availability")
        .acting_as(&user)
        .await
        .assert_ok();
    app.assert_database_has(
        "training_group_members",
        json!({
            "user_id":user.id,"member_role":"mentor","is_active":1
        }),
    )
    .await;
    app.get("/dashboard/user-availability")
        .acting_as(&user)
        .await
        .assert_ok();
    let rows = laravel::db::query!(
        "SELECT id FROM training_group_members WHERE user_id={user.id} AND member_role='mentor' AND is_active=1"
    )
    .select()
    .await?;
    assert_eq!(rows.len(), 1);
    Ok(())
}

#[laravel::test]
async fn availability_retains_personal_assignments_after_unit_transfer(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Transferred Training QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        batch: 20,
        unit_code: "alta"
    })
    .await?;
    let group = laravel::db::query!(
        "INSERT INTO training_groups (unit_code,batch,group_code,group_name)
         VALUES ('roxwood',20,'QA20','Previous Unit Group') RETURNING id"
    )
    .select_one()
    .await?
    .unwrap()
    .try_get::<i32>("id")?;
    laravel::db::query!(
        "INSERT INTO training_group_members (group_id,user_id,member_role)
         VALUES ({group},{user.id},'trainee')"
    )
    .statement()
    .await?;
    app.get("/dashboard/user-availability")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("UserAvailability")
        .equals("groups.0.name", "Previous Unit Group")
        .equals("groups.0.code", "QA20");
    Ok(())
}

#[laravel::test]
async fn training_group_queue_recovers_missing_jobs_and_expires_running_requests(
    _app: Application,
) -> laravel::Result<()> {
    use app::jobs::training_groups::{GenerateGroupIdentities, recover_queue};
    use laravel::{db, queue};

    let manager = create!(UserRh {
        full_name: "QA Queue Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "alta"
    })
    .await?;
    let actor = manager.id as i32;
    let refs = json!({"unit":"alta","batch":25,"groups":[123]}).to_string();
    db::query!("INSERT INTO system_ai_request_queue
        (job_type,requester_id,feature_label,references_json,status,queued_at,dedupe_key,active_dedupe_key,lease_expires_at)
        VALUES ('training_group_identity',{actor},'QA',{refs},'queued',CURRENT_TIMESTAMP - INTERVAL '3 minutes','qa-queued','qa-queued',NULL),
               ('training_group_identity',{actor},'QA',{refs},'running',CURRENT_TIMESTAMP - INTERVAL '5 minutes','qa-running','qa-running',CURRENT_TIMESTAMP - INTERVAL '1 minute')")
        .statement().await?;
    let queued = queue::fake();
    assert_eq!(recover_queue().await?, 1);
    queued.assert_pushed_times::<GenerateGroupIdentities>(1);
    _app.assert_database_has(
        "system_ai_request_queue",
        json!({"active_dedupe_key":null,"status":"failed","job_type":"training_group_identity"}),
    )
    .await;
    assert_eq!(recover_queue().await?, 0);
    Ok(())
}

#[laravel::test]
async fn legacy_training_forms_follow_permissions_and_queue_generation(app: Application) -> laravel::Result<()> {
    use app::jobs::training_groups::GenerateTrainingGroups;
    use laravel::{db, queue};
    let manager = create!(UserRh {
        full_name: "Legacy Training Manager",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Legacy Training Staff",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let queued = queue::fake();
    let path = "/dashboard/training_group_generator.php";
    app.post(path)
        .acting_as(&staff)
        .json(json!({"open_batch":"1","batch":8}))
        .await
        .assert_forbidden();
    app.post(path)
        .acting_as(&manager)
        .json(json!({"open_batch":"1","batch":8}))
        .await
        .assert_redirect_to("/dashboard/training-groups?batch=8&unit=roxwood");
    app.post(path)
        .acting_as(&manager)
        .json(json!({"generate_training_groups":"1","batch":8,"group_size":3,"preferred_manager_ids":""}))
        .await
        .assert_redirect();
    queued.assert_pushed_times::<GenerateTrainingGroups>(1);
    let row = db::query!(
        "SELECT id FROM system_ai_request_queue WHERE job_type='training_group_generate' AND requester_id={manager.id}"
    )
    .select_one()
    .await?;
    assert!(row.is_some());
    app.post(path)
        .acting_as(&manager)
        .json(json!({"close_training_groups":"1","batch":8}))
        .await
        .assert_redirect_to("/dashboard/training-groups?batch=8&unit=roxwood");
    app.post(path)
        .acting_as(&manager)
        .json(json!({"open_batch":"1","close_training_groups":"1","batch":8}))
        .await
        .assert_status(422);
    Ok(())
}

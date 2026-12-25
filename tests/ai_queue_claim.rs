use app::models::UserRh;
use laravel::db;
use laravel::testing::prelude::*;
mod support;
use support::create;

#[laravel::test]
async fn claims_follow_queue_order_and_respect_capacity(_app: Application) -> laravel::Result<()> {
    let actor = create!(UserRh {
        full_name: "Queue Claim QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    db::query!("DELETE FROM system_ai_settings").statement().await?;
    db::query!("INSERT INTO system_ai_settings (provider,is_enabled,ai_max_concurrent_requests) VALUES ('gemini',1,2)")
        .statement()
        .await?;
    let rows = db::query!(r#"INSERT INTO system_ai_request_queue
        (job_type,requester_id,feature_label,references_json,dedupe_key,active_dedupe_key)
        VALUES ('medical_record_validation',{actor.id},'First',jsonb_build_object('record_id',12)::text,'first','first'),
               ('roxy_chat',{actor.id},'Second','{{}}','second','second'),
               ('ai_connection_test',{actor.id},'Third','{{}}','third','third')
        RETURNING id,dedupe_key"#).select().await?;
    let id = |key: &str| {
        rows.iter()
            .find_map(|r| {
                (r.try_get::<String>("dedupe_key")
                    .ok()
                    .is_some_and(|value| value.trim() == key))
                .then(|| r.try_get::<i64>("id").unwrap())
            })
            .unwrap()
    };
    let (first, second, third) = (id("first"), id("second"), id("third"));
    let claim = app::actions::ai_queue::claim;
    assert!(claim(second, "roxy_chat", 120, None, None).await?.is_none());
    assert!(
        claim(
            first,
            "medical_record_validation",
            120,
            Some(actor.id as i32),
            Some(("record_id", "13".into()))
        )
        .await?
        .is_none()
    );
    assert!(
        claim(
            first,
            "medical_record_validation",
            120,
            Some(actor.id as i32),
            Some(("record_id", "12".into()))
        )
        .await?
        .is_some()
    );
    assert!(claim(second, "roxy_chat", 120, None, None).await?.is_some());
    assert!(claim(third, "ai_connection_test", 120, None, None).await?.is_none());
    db::query!("UPDATE system_ai_request_queue SET status='completed',active_dedupe_key=NULL WHERE id={first}")
        .statement()
        .await?;
    assert!(claim(third, "ai_connection_test", 120, None, None).await?.is_some());
    assert!(claim(second, "roxy_chat", 120, None, None).await?.is_none());
    Ok(())
}

#[laravel::test]
async fn simultaneous_connections_cannot_exceed_capacity(_app: Application) -> laravel::Result<()> {
    let setup = db::default_connection()?.outside_transaction();
    setup
        .query("INSERT INTO system_ai_settings (id,provider,ai_max_concurrent_requests) VALUES (-1,'gemini',1)")
        .insert()
        .await?;
    let rows = setup
        .query(
            "INSERT INTO system_ai_request_queue
        (job_type,requester_id,feature_label,references_json,dedupe_key)
        VALUES ('roxy_chat',1,'QA','{}','claim-race-first'),
               ('ai_connection_test',1,'QA','{}','claim-race-second') RETURNING id",
        )
        .select()
        .await?;
    let first = rows[0].try_get::<i64>("id")?;
    let second = rows[1].try_get::<i64>("id")?;
    let left = db::default_connection()?.outside_transaction();
    let right = db::default_connection()?.outside_transaction();
    let other = db::default_connection()?.outside_transaction();
    let (a, b, c) = tokio::join!(
        app::actions::ai_queue::claim_on(&left, first, "roxy_chat", 120, None, None),
        app::actions::ai_queue::claim_on(&right, first, "roxy_chat", 120, None, None),
        app::actions::ai_queue::claim_on(&other, second, "ai_connection_test", 120, None, None),
    );
    setup
        .query("DELETE FROM system_ai_request_queue WHERE dedupe_key IN ('claim-race-first','claim-race-second')")
        .delete()
        .await?;
    setup
        .query("DELETE FROM system_ai_settings WHERE id=-1")
        .delete()
        .await?;
    let (a, b, c) = (a?, b?, c?);
    assert_eq!(usize::from(a.is_some()) + usize::from(b.is_some()), 1);
    assert!(c.is_none());
    Ok(())
}

#[laravel::test]
async fn worker_defers_until_a_slot_is_available(_app: Application) -> laravel::Result<()> {
    use app::jobs::ai_connection_test::TestAiConnection;
    use laravel::queue::Queueable;
    let actor = create!(UserRh {
        full_name: "Queue Worker QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    db::query!("DELETE FROM system_ai_settings").statement().await?;
    db::query!("INSERT INTO system_ai_settings (provider,ai_max_concurrent_requests) VALUES ('gemini',1)")
        .statement()
        .await?;
    let active = db::query!("INSERT INTO system_ai_request_queue (job_type,requester_id,feature_label,references_json,dedupe_key,status,lease_expires_at) VALUES ('roxy_chat',{actor.id},'QA','{{}}','active','running',CURRENT_TIMESTAMP + INTERVAL '2 minutes') RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    let queued = db::query!("INSERT INTO system_ai_request_queue (job_type,requester_id,feature_label,references_json,dedupe_key) VALUES ('ai_connection_test',{actor.id},'QA','{{}}','queued') RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    TestAiConnection { request_id: queued }
        .dispatch()
        .on_queue("interviews")
        .await?;
    let status: String = db::query!("SELECT status FROM system_ai_request_queue WHERE id={queued}")
        .select_one()
        .await?
        .unwrap()
        .try_get("status")?;
    assert_eq!(status, "queued");
    db::query!("UPDATE system_ai_request_queue SET status='completed' WHERE id={active}")
        .statement()
        .await?;
    TestAiConnection { request_id: queued }
        .dispatch()
        .on_queue("interviews")
        .await?;
    let status: String = db::query!("SELECT status FROM system_ai_request_queue WHERE id={queued}")
        .select_one()
        .await?
        .unwrap()
        .try_get("status")?;
    assert_eq!(status, "failed");
    Ok(())
}

#[laravel::test]
async fn recovery_restores_deferred_and_rejects_invalid_references(_app: Application) -> laravel::Result<()> {
    let queue = laravel::queue::fake();
    let valid = db::query!("INSERT INTO system_ai_request_queue (job_type,requester_id,feature_label,references_json,dedupe_key,queued_at) VALUES ('work_anniversary_generate',1,'QA',jsonb_build_object('user_id',2,'year',2026)::text,'valid',CURRENT_TIMESTAMP - INTERVAL '1 minute') RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    let invalid = db::query!("INSERT INTO system_ai_request_queue (job_type,requester_id,feature_label,references_json,dedupe_key,queued_at) VALUES ('birthday_message',1,'QA','{{}}','invalid',CURRENT_TIMESTAMP - INTERVAL '1 minute') RETURNING id")
        .select_one().await?.unwrap().try_get::<i64>("id")?;
    assert_eq!(app::jobs::ai_queue::recover_deferred().await?, 1);
    assert_eq!(app::jobs::ai_queue::recover_deferred().await?, 0);
    queue.assert_pushed_times::<app::jobs::work_anniversaries::GenerateWorkAnniversary>(1);
    let valid_status: String = db::query!("SELECT status FROM system_ai_request_queue WHERE id={valid}")
        .select_one()
        .await?
        .unwrap()
        .try_get("status")?;
    let invalid_status: String = db::query!("SELECT status FROM system_ai_request_queue WHERE id={invalid}")
        .select_one()
        .await?
        .unwrap()
        .try_get("status")?;
    assert_eq!(valid_status, "queued");
    assert_eq!(invalid_status, "failed");
    Ok(())
}

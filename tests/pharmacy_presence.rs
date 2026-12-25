use app::http::handlers::pharmacy_summary::expire_stale_pharmacy_sessions;
use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn legacy_duty_limits_expire_only_the_requesting_user(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Duty Limits QA",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Duty Other QA",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("INSERT INTO farmasi_online_settings (max_online_medics,max_duty_minutes,auto_offline_minutes,cooldown_minutes,unit_code)
        VALUES (0,10,60,5,'roxwood')").statement().await?;
    db::query!(
        "INSERT INTO user_farmasi_status (user_id,status,last_activity_at)
        VALUES ({user.id},'online',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta'),
               ({other.id},'online',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')"
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO user_farmasi_sessions (user_id,medic_name,session_start)
        VALUES ({user.id},'QA',(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')-INTERVAL '11 minutes'),
               ({other.id},'QA',(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')-INTERVAL '1 minute')"
    )
    .statement()
    .await?;
    app.post("/actions/auto_offline_farmasi.php")
        .acting_as(&other)
        .await
        .assert_json_path("success", false);
    app.get("/actions/check_farmasi_duty_limits.php")
        .acting_as(&user)
        .await
        .assert_json_path("success", true)
        .assert_json_path("max_duty_minutes", 10)
        .assert_json_path_where("cooldown_remaining_seconds", |seconds: i64| seconds > 0);
    app.assert_database_has(
        "user_farmasi_status",
        json!({"user_id":user.id,"status":"offline","current_session_number":0}),
    )
    .await;
    app.assert_database_has("user_farmasi_status", json!({"user_id":other.id,"status":"online"}))
        .await;
    app.assert_database_has(
        "user_farmasi_sessions",
        json!({"user_id":user.id,"end_reason":"auto_offline"}),
    )
    .await;
    app.post("/actions/auto_offline_farmasi.php")
        .acting_as(&user)
        .await
        .assert_json_path("success", true);
    Ok(())
}

#[laravel::test]
async fn legacy_force_offline_checks_unit_and_records_reason(app: Application) -> laravel::Result<()> {
    let manager = create!(UserRh {
        full_name: "Force Manager QA",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let medic = create!(UserRh {
        full_name: "Force Medic QA",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Force Other QA",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    db::query!(
        "INSERT INTO user_farmasi_status (user_id,status,last_activity_at,current_session_number)
        VALUES ({medic.id},'online',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',1)"
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO user_farmasi_sessions (user_id,medic_name,session_start)
        VALUES ({medic.id},'QA',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')"
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO user_farmasi_notifications (user_id,type,message,is_read)
        VALUES ({medic.id},'check_online','QA',0)"
    )
    .statement()
    .await?;
    let path = "/actions/force_offline_medis.php";
    app.post(path)
        .acting_as(&medic)
        .json(json!({"target_user_id":medic.id,"reason":"QA reason"}))
        .await
        .assert_forbidden();
    app.post(path)
        .acting_as(&manager)
        .json(json!({"target_user_id":other.id,"reason":"QA reason"}))
        .await
        .assert_status(404);
    app.post(path)
        .acting_as(&manager)
        .json(json!({"target_user_id":medic.id,"reason":"no"}))
        .await
        .assert_json_path("success", false);
    app.post(path)
        .acting_as(&manager)
        .json(json!({"target_user_id":medic.id,"reason":"QA reason"}))
        .await
        .assert_json_path("success", true);
    app.assert_database_has(
        "user_farmasi_status",
        json!({"user_id":medic.id,"status":"offline","current_session_number":0}),
    )
    .await;
    app.assert_database_has(
        "user_farmasi_sessions",
        json!({"user_id":medic.id,"end_reason":"force_offline","ended_by_user_id":manager.id}),
    )
    .await;
    app.assert_database_has(
        "user_farmasi_force_logs",
        json!({"target_user_id":medic.id,"forced_by_user_id":manager.id,"reason":"QA reason"}),
    )
    .await;
    app.assert_database_has(
        "user_inbox",
        json!({"user_id":medic.id,"type":"pharmacy_force_offline"}),
    )
    .await;
    app.assert_database_missing(
        "user_farmasi_notifications",
        json!({"user_id":medic.id,"type":"check_online"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn legacy_settings_validate_division_and_preserve_idle_limit(app: Application) -> laravel::Result<()> {
    let editor = create!(UserRh {
        full_name: "Settings Editor QA",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let medic = create!(UserRh {
        full_name: "Settings Medic QA",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='General Affair' WHERE id={editor.id}")
        .statement()
        .await?;
    db::query!("UPDATE user_rh SET division='Medis' WHERE id={medic.id}")
        .statement()
        .await?;
    db::query!("INSERT INTO farmasi_online_settings (max_online_medics,max_duty_minutes,auto_offline_minutes,cooldown_minutes,unit_code) VALUES (2,0,9,0,'roxwood')").statement().await?;
    db::query!("INSERT INTO user_farmasi_status (user_id,status,last_activity_at) VALUES ({medic.id},'online',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')").statement().await?;
    db::query!("INSERT INTO user_farmasi_sessions (user_id,medic_name,session_start) VALUES ({medic.id},'QA',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')").statement().await?;
    let path = "/actions/save_farmasi_settings.php";
    let payload = json!({"max_online_medics":4,"max_duty_duration":"01:20:01","cooldown_minutes":5});
    app.post(path)
        .acting_as(&medic)
        .json(payload.clone())
        .await
        .assert_json_path("success", false);
    app.post(path)
        .acting_as(&editor)
        .json(json!({"max_duty_duration":"01:99:00"}))
        .await
        .assert_json_path("success", false);
    app.post(path)
        .acting_as(&editor)
        .json(payload)
        .await
        .assert_json_path("success", true);
    app.assert_database_has("farmasi_online_settings", json!({"unit_code":"roxwood","max_online_medics":4,"max_duty_minutes":81,"auto_offline_minutes":9,"cooldown_minutes":5})).await;
    let deadline: bool = db::query!("SELECT s.auto_offline_at IS NULL AND f.session_end IS NULL AS matches FROM user_farmasi_status s JOIN user_farmasi_sessions f ON f.user_id=s.user_id WHERE s.user_id={medic.id} AND f.session_end IS NULL")
        .select_one().await?.or_abort(500)?.try_get("matches")?;
    assert!(deadline);
    app.assert_database_has(
        "farmasi_activities",
        json!({"unit_code":"roxwood","activity_type":"settings_update","medic_user_id":editor.id}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn pharmacy_idle_warning_requires_confirmation_and_expires(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Idle Warning QA",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Other Warning QA",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "alta"
    })
    .await?;
    db::query!("UPDATE user_rh SET position='Paramedic' WHERE id={user.id}")
        .statement()
        .await?;
    db::query!("INSERT INTO farmasi_online_settings (max_online_medics,max_duty_minutes,auto_offline_minutes,cooldown_minutes,unit_code) VALUES (0,0,3,0,'roxwood')").statement().await?;
    db::query!("INSERT INTO user_farmasi_status (user_id,status,last_activity_at) VALUES ({user.id},'online',(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')-INTERVAL '90 seconds')").statement().await?;
    expire_stale_pharmacy_sessions("roxwood").await?;
    expire_stale_pharmacy_sessions("roxwood").await?;
    let count: i64 = db::query!("SELECT COUNT(*)::bigint AS n FROM user_farmasi_notifications WHERE user_id={user.id} AND type='check_online' AND is_read=0")
        .select_one().await?.or_abort(500)?.try_get("n")?;
    assert_eq!(count, 1);
    let deadline: bool = db::query!("SELECT auto_offline_at IS NOT NULL AND auto_offline_at <= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') + INTERVAL '2 minutes' AS valid FROM user_farmasi_status WHERE user_id={user.id}")
        .select_one().await?.or_abort(500)?.try_get("valid")?;
    assert!(deadline);
    app.get("/actions/get_farmasi_deadline.php")
        .acting_as(&user)
        .await
        .assert_json_path("active", true)
        .assert_json_path_where("remaining", |seconds: i64| seconds > 0 && seconds <= 120);
    app.get("/actions/check_farmasi_notif.php")
        .acting_as(&user)
        .await
        .assert_json_path("has_notif", true)
        .assert_json_path("status", "online");
    app.get("/actions/check_farmasi_notif.php")
        .acting_as(&other)
        .await
        .assert_json_path("has_notif", false)
        .assert_json_path("status", "offline");
    app.post("/dashboard/heartbeat")
        .acting_as(&user)
        .await
        .assert_json_path("status", "online");
    let unchanged: bool = db::query!("SELECT last_activity_at < (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')-INTERVAL '80 seconds' AS unchanged FROM user_farmasi_status WHERE user_id={user.id}")
        .select_one().await?.or_abort(500)?.try_get("unchanged")?;
    assert!(unchanged);
    app.post("/actions/confirm_farmasi_online.php")
        .acting_as(&user)
        .await
        .assert_ok();
    app.get("/actions/check_farmasi_notif.php")
        .acting_as(&user)
        .await
        .assert_json_path("has_notif", false);
    app.get("/actions/get_farmasi_deadline.php")
        .acting_as(&user)
        .await
        .assert_json_path("active", false);
    db::query!("UPDATE user_farmasi_status SET last_activity_at=(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')-INTERVAL '4 minutes' WHERE user_id={user.id}").statement().await?;
    expire_stale_pharmacy_sessions("roxwood").await?;
    app.get("/actions/check_farmasi_notif.php")
        .acting_as(&user)
        .await
        .assert_json_path("has_notif", false)
        .assert_json_path("status", "offline");
    app.post("/actions/confirm_farmasi_online.php")
        .acting_as(&user)
        .await
        .assert_status(422);
    app.assert_database_has("user_farmasi_status", json!({"user_id":user.id,"status":"offline"}))
        .await;
    app.assert_database_missing(
        "user_farmasi_notifications",
        json!({"user_id":user.id,"type":"check_online","is_read":0}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn legacy_presence_obeys_capacity_and_closes_sessions(app: Application) -> laravel::Result<()> {
    let first = create!(UserRh {
        full_name: "QA Presence First",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let second = create!(UserRh {
        full_name: "QA Presence Second",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET position='Paramedic' WHERE id IN ({first.id},{second.id})")
        .statement()
        .await?;
    db::query!("INSERT INTO farmasi_online_settings (max_online_medics,max_duty_minutes,auto_offline_minutes,cooldown_minutes,unit_code) VALUES (1,0,3,0,'roxwood')")
        .statement().await?;
    let path = "/actions/toggle_farmasi_status.php";
    app.post(path)
        .acting_as(&first)
        .json(json!({"status":"invalid"}))
        .await
        .assert_json_path("success", false);
    app.post(path)
        .acting_as(&first)
        .json(json!({"status":"online"}))
        .await
        .assert_json_path("success", true);
    app.assert_database_has(
        "user_farmasi_sessions",
        json!({"user_id":first.id,"runtime_created":true}),
    )
    .await;
    app.post(path)
        .acting_as(&second)
        .json(json!({"status":"online"}))
        .await
        .assert_json_path("success", false);
    app.post(path)
        .acting_as(&first)
        .json(json!({"status":"offline"}))
        .await
        .assert_json_path("success", true);
    app.assert_database_has(
        "user_farmasi_sessions",
        json!({"user_id":first.id,"end_reason":"manual_offline"}),
    )
    .await;
    app.assert_database_has(
        "user_farmasi_status",
        json!({"user_id":first.id,"status":"offline","current_session_number":0}),
    )
    .await;
    app.post(path)
        .acting_as(&second)
        .json(json!({"status":"online"}))
        .await
        .assert_json_path("success", true);
    db::query!("INSERT INTO user_farmasi_notifications (user_id,type,message,is_read) VALUES ({second.id},'check_online','QA confirmation',0)")
        .statement()
        .await?;
    app.post("/actions/confirm_farmasi_online.php")
        .acting_as(&second)
        .await
        .assert_ok();
    app.assert_database_has(
        "user_farmasi_notifications",
        json!({"user_id":second.id,"type":"check_online","is_read":1}),
    )
    .await;
    app.post("/actions/set_farmasi_offline.php")
        .acting_as(&second)
        .await
        .assert_ok();
    app.assert_database_has(
        "user_farmasi_status",
        json!({"user_id":second.id,"status":"offline","current_session_number":0}),
    )
    .await;
    app.assert_database_missing("user_farmasi_notifications", json!({"user_id":second.id}))
        .await;
    Ok(())
}

#[laravel::test]
async fn legacy_activity_ping_only_refreshes_valid_sessions(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Activity Ping QA",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let path = "/actions/ping_farmasi_activity.php";
    app.post(path).await.assert_redirect_to("/login");
    app.post(path).acting_as(&user).await.assert_status(204);
    db::query!("INSERT INTO user_farmasi_status (user_id,status,last_activity_at,auto_offline_at) VALUES ({user.id},'online',(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')-INTERVAL '1 minute',(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')+INTERVAL '5 minutes')")
        .statement().await?;
    app.post(path).acting_as(&user).await.assert_status(204);
    let fresh = db::query!("SELECT user_id FROM user_farmasi_status WHERE user_id={user.id} AND status='online' AND last_activity_at > (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')-INTERVAL '30 seconds'")
        .select_one().await?;
    assert!(fresh.is_some());
    db::query!("UPDATE user_farmasi_status SET auto_offline_at=(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')-INTERVAL '1 second' WHERE user_id={user.id}")
        .statement().await?;
    app.post(path).acting_as(&user).await.assert_status(204);
    app.assert_database_has("user_farmasi_status", json!({"user_id":user.id,"status":"offline"}))
        .await;
    Ok(())
}

#[laravel::test]
async fn legacy_heartbeat_updates_only_active_sessions(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Heartbeat QA",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    app.post("/actions/heartbeat.php")
        .acting_as(&user)
        .await
        .assert_json_path("active", false);
    db::query!("INSERT INTO user_farmasi_status (user_id,status,last_activity_at,auto_offline_at) VALUES ({user.id},'online',(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')-INTERVAL '1 minute',(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')+INTERVAL '5 minutes')").statement().await?;
    app.post("/actions/heartbeat.php")
        .acting_as(&user)
        .await
        .assert_json_path("active", true);
    db::query!("UPDATE user_farmasi_status SET auto_offline_at=(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')-INTERVAL '1 second' WHERE user_id={user.id}").statement().await?;
    app.post("/actions/heartbeat.php")
        .acting_as(&user)
        .await
        .assert_json_path("active", false);
    app.assert_database_has("user_farmasi_status", json!({"user_id":user.id,"status":"offline"}))
        .await;
    Ok(())
}

#[laravel::test]
async fn pharmacy_presence_reports_cooldown_and_duty_deadline(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "QA Duty Timing",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let id = user.id as i32;
    db::query!("INSERT INTO farmasi_online_settings (max_online_medics,max_duty_minutes,auto_offline_minutes,cooldown_minutes,unit_code)
        VALUES (10,30,3,10,'roxwood')").statement().await?;
    db::query!(
        "INSERT INTO user_farmasi_sessions (user_id,medic_name,session_start,session_end)
        VALUES ({id},'QA Duty Timing',(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - INTERVAL '12 minutes',
          (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - INTERVAL '2 minutes')"
    )
    .statement()
    .await?;
    app.get("/dashboard/pharmacy-summary/presence")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_json_path_where("online_cooldown_until_ms", |value: i64| value > 0)
        .assert_json_fragment(json!({"current_status":"offline","duty_deadline_ms":null}));
    db::query!(
        "INSERT INTO user_farmasi_status (user_id,status,last_activity_at,auto_offline_at)
        VALUES ({id},'online',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
          (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') + INTERVAL '4 minutes')"
    )
    .statement()
    .await?;
    db::query!("INSERT INTO user_farmasi_sessions (user_id,medic_name,session_start) VALUES ({id},'QA Duty Timing',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')").statement().await?;
    app.get("/dashboard/pharmacy-summary/presence")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_json_path_where("duty_deadline_ms", |value: i64| value > 0)
        .assert_json_fragment(json!({"current_status":"online","online_cooldown_until_ms":null}));
    Ok(())
}

#[laravel::test]
async fn scheduled_pharmacy_expiry_is_scoped_and_idempotent(app: Application) -> laravel::Result<()> {
    let mut ids = Vec::new();
    for (name, unit) in [
        ("Idle QA", "roxwood"),
        ("Deadline QA", "roxwood"),
        ("Active QA", "roxwood"),
        ("Other QA", "alta"),
    ] {
        let user = create!(UserRh {
            full_name: name,
            password: "qa-pin",
            is_active: 1,
            is_verified: 1,
            role: "Staff",
            unit_code: unit
        })
        .await?;
        ids.push(user.id as i32);
    }
    let [idle, deadline, active, other] = [ids[0], ids[1], ids[2], ids[3]];
    db::query!("INSERT INTO user_farmasi_status (user_id,status,last_activity_at,auto_offline_at,current_session_number)
        SELECT id,'online',(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - minutes * INTERVAL '1 minute',
          CASE WHEN id={deadline} THEN (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - INTERVAL '1 second' ELSE NULL END,1
        FROM (VALUES ({idle},10),({deadline},0),({active},0),({other},10)) AS data(id,minutes)").statement().await?;
    db::query!(
        "INSERT INTO user_farmasi_sessions (user_id,medic_name,session_start)
        SELECT user_id,'QA',(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - INTERVAL '10 minutes'
        FROM user_farmasi_status"
    )
    .statement()
    .await?;
    expire_stale_pharmacy_sessions("roxwood").await?;
    expire_stale_pharmacy_sessions("roxwood").await?;
    for id in [idle, deadline] {
        app.assert_database_has(
            "user_farmasi_status",
            json!({"user_id":id,"status":"offline","current_session_number":0}),
        )
        .await;
        let count = db::query!(
            "SELECT COUNT(*)::bigint AS n FROM user_inbox WHERE user_id={id} AND type='pharmacy_auto_offline'"
        )
        .select_one()
        .await?
        .or_abort(500)?
        .try_get::<i64>("n")?;
        assert_eq!(count, 1);
    }
    for id in [active, other] {
        app.assert_database_has("user_farmasi_status", json!({"user_id":id,"status":"online"}))
            .await;
    }
    expire_stale_pharmacy_sessions("alta").await?;
    app.assert_database_has("user_farmasi_status", json!({"user_id":other,"status":"offline"}))
        .await;
    Ok(())
}

#[laravel::test]
async fn legacy_pharmacy_status_deadline_and_fairness_follow_live_sessions(app: Application) -> laravel::Result<()> {
    let own = create!(UserRh {
        full_name: "Fairness QA Own",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Fairness QA Other",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("INSERT INTO user_farmasi_status (user_id,status,last_activity_at,auto_offline_at) VALUES ({own.id},'online',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')+INTERVAL '2 minutes'),({other.id},'online',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',NULL)").statement().await?;
    let package =
        db::query!("INSERT INTO packages (name,price,unit_code) VALUES ('Fairness QA',100,'roxwood') RETURNING id")
            .select_one()
            .await?
            .unwrap()
            .try_get::<i32>("id")?;
    db::query!("INSERT INTO sales (consumer_name,medic_name,medic_user_id,medic_jabatan,unit_code,package_id,package_name,price,tx_hash,created_at) SELECT 'QA','Fairness QA Own',{own.id},'Medic','roxwood',{package},'Fairness QA',100,md5(random()::text)||md5(random()::text),CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta' FROM generate_series(1,10)").statement().await?;
    app.get("/actions/get_farmasi_status.php")
        .acting_as(&own)
        .await
        .assert_json_path("status", "online");
    app.get("/actions/get_farmasi_deadline.php")
        .acting_as(&own)
        .await
        .assert_json_path("active", true);
    app.get("/actions/get_fairness_status.php")
        .acting_as(&own)
        .await
        .assert_json_path("blocked", true)
        .assert_json_path("selisih", 10);
    app.get("/actions/get_fairness_status.php")
        .acting_as(&other)
        .await
        .assert_json_path("blocked", false);
    app.get("/actions/get_global_cooldown.php")
        .acting_as(&own)
        .await
        .assert_ok();
    db::query!("UPDATE user_farmasi_status SET auto_offline_at=(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')-INTERVAL '1 second' WHERE user_id={own.id}").statement().await?;
    app.get("/actions/get_farmasi_status.php")
        .acting_as(&own)
        .await
        .assert_json_path("status", "offline");
    app.get("/actions/get_farmasi_deadline.php")
        .acting_as(&own)
        .await
        .assert_json_path("active", false);
    Ok(())
}

#[laravel::test]
async fn legacy_pharmacy_medics_use_calendar_week_and_settings_permissions(app: Application) -> laravel::Result<()> {
    let medic = create!(UserRh {
        full_name: "Weekly Pharmacy QA",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!("UPDATE user_rh SET division='General Affair',position='paramedic' WHERE id={medic.id}")
        .statement()
        .await?;
    db::query!("INSERT INTO user_farmasi_status (user_id,status,last_activity_at) VALUES ({medic.id},'online',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')").statement().await?;
    let package =
        db::query!("INSERT INTO packages (name,price,unit_code) VALUES ('Weekly QA',100,'roxwood') RETURNING id")
            .select_one()
            .await?
            .unwrap()
            .try_get::<i32>("id")?;
    db::query!("INSERT INTO sales (consumer_name,medic_name,medic_user_id,medic_jabatan,unit_code,package_id,package_name,price,tx_hash,created_at) SELECT 'QA','Weekly Pharmacy QA',{medic.id},'paramedic','roxwood',{package},'Weekly QA',100,md5(random()::text)||md5(random()::text),date_trunc('week',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta')+offset_days*INTERVAL '1 day' FROM (VALUES (-1),(0)) t(offset_days)").statement().await?;
    app.get("/actions/get_online_medics.php")
        .acting_as(&medic)
        .await
        .assert_json_path("0.weekly_transaksi", 1)
        .assert_json_path("0.total_transaksi_semua", 2)
        .assert_json_path("0.medic_position_label", "Paramedic");
    app.get("/actions/get_farmasi_settings.php")
        .acting_as(&medic)
        .await
        .assert_json_path("can_edit", true);
    db::query!("UPDATE user_rh SET division='Medis' WHERE id={medic.id}")
        .statement()
        .await?;
    app.get("/actions/get_farmasi_settings.php")
        .acting_as(&medic)
        .await
        .assert_json_path("can_edit", false);
    Ok(())
}

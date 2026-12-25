use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn global_heartbeat_respects_offline_and_expired_sessions(app: Application) -> laravel::Result<()> {
    app.post("/dashboard/heartbeat").await.assert_redirect_to("/login");
    let user = create!(UserRh {
        full_name: "QA Heartbeat",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood",
    })
    .await?;
    app.post("/dashboard/heartbeat")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_json_fragment(json!({"status":"offline"}));
    let id = user.id as i32;
    db::query!(r#"INSERT INTO user_farmasi_status (user_id,status,last_activity_at,last_confirm_at,auto_offline_at)
        VALUES ({id},'online',CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta',
        CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta', (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') + INTERVAL '10 minutes')"#)
        .statement().await?;
    app.post("/dashboard/heartbeat")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_json_fragment(json!({"status":"online"}));
    db::query!(r#"UPDATE user_farmasi_status SET auto_offline_at=(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Jakarta') - INTERVAL '1 second' WHERE user_id={id}"#)
        .statement().await?;
    app.post("/dashboard/heartbeat")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_json_fragment(json!({"status":"offline"}));
    app.post("/dashboard/heartbeat")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_json_fragment(json!({"status":"offline","message":null}));
    Ok(())
}

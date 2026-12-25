use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn pharmacy_warning_push_is_scoped_and_removed_with_notification(app: Application) -> laravel::Result<()> {
    let owner = create!(UserRh {
        full_name: "Warning Push Owner",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Warning Push Other",
        password: "qa",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    db::query!(
        "INSERT INTO user_push_subscriptions (user_id,endpoint,p256dh,auth,app_origin)
        VALUES ({owner.id},'https://fcm.googleapis.com/owner','qa','qa','ems2-rust'),
        ({owner.id},'https://fcm.googleapis.com/legacy','qa','qa','legacy'),
        ({other.id},'https://fcm.googleapis.com/other','qa','qa','ems2-rust')"
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO user_farmasi_notifications (user_id,type,message,is_read)
        VALUES ({owner.id},'check_online','QA',0),({owner.id},'other','QA',0)"
    )
    .statement()
    .await?;
    let count: i64 =
        db::query!("SELECT COUNT(*)::bigint AS n FROM web_push_outbox WHERE pharmacy_notification_id IS NOT NULL")
            .select_one()
            .await?
            .or_abort(500)?
            .try_get("n")?;
    assert_eq!(count, 1);
    db::query!("DELETE FROM user_farmasi_notifications WHERE user_id={owner.id} AND type='check_online'")
        .statement()
        .await?;
    let count: i64 =
        db::query!("SELECT COUNT(*)::bigint AS n FROM web_push_outbox WHERE pharmacy_notification_id IS NOT NULL")
            .select_one()
            .await?
            .or_abort(500)?
            .try_get("n")?;
    assert_eq!(count, 0);
    app.assert_database_has("user_farmasi_notifications", json!({"user_id":owner.id,"type":"other"}))
        .await;
    Ok(())
}

#[laravel::test]
async fn push_subscriptions_enqueue_only_for_the_owner(app: Application) -> laravel::Result<()> {
    unsafe {
        std::env::set_var(
            "WEB_PUSH_PUBLIC_KEY",
            "BGsX0fLhLEJH-Lzm5WOkQPJ3A32BLeszoPShOUXYmMKWT-NC4v4af5uO5-tKfA-eFivOM1drMV7Oy7ZAaDe_UfU",
        );
        std::env::set_var("WEB_PUSH_PRIVATE_KEY", "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAE");
    }
    let owner = create!(UserRh {
        full_name: "Push QA Owner",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let other = create!(UserRh {
        full_name: "Push QA Other",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let endpoint = "https://fcm.googleapis.com/fcm/send/qa";
    let input = json!({"endpoint":endpoint,"p256dh":"BGsX0fLhLEJH-Lzm5WOkQPJ3A32BLeszoPShOUXYmMKWT-NC4v4af5uO5-tKfA-eFivOM1drMV7Oy7ZAaDe_UfU","auth":"AAAAAAAAAAAAAAAAAAAAAA"});
    app.post("/notifications/push-subscription")
        .await
        .assert_redirect_to("/login");
    app.post("/notifications/push-subscription").acting_as(&owner)
        .json(json!({"endpoint":"https://127.0.0.1/private","p256dh":"BGsX0fLhLEJH-Lzm5WOkQPJ3A32BLeszoPShOUXYmMKWT-NC4v4af5uO5-tKfA-eFivOM1drMV7Oy7ZAaDe_UfU","auth":"AAAAAAAAAAAAAAAAAAAAAA"}))
        .await.assert_status(422);
    app.post("/notifications/push-subscription")
        .acting_as(&owner)
        .json(input)
        .await
        .assert_redirect();
    let legacy_endpoint = "https://fcm.googleapis.com/fcm/send/legacy-qa";
    let legacy = json!({"endpoint":legacy_endpoint,"keys":{"p256dh":"BGsX0fLhLEJH-Lzm5WOkQPJ3A32BLeszoPShOUXYmMKWT-NC4v4af5uO5-tKfA-eFivOM1drMV7Oy7ZAaDe_UfU","auth":"AAAAAAAAAAAAAAAAAAAAAA"}});
    app.post("/actions/save_push_subscription.php")
        .await
        .assert_redirect_to("/login");
    app.post("/actions/save_push_subscription.php")
        .acting_as(&owner)
        .json(legacy.clone())
        .await
        .assert_ok();
    app.post("/actions/save_push_subscription.php")
        .acting_as(&owner)
        .json(legacy)
        .await
        .assert_ok();
    app.assert_database_has(
        "user_push_subscriptions",
        json!({"user_id":owner.id,"endpoint":legacy_endpoint,"app_origin":"ems2-rust"}),
    )
    .await;
    app.post("/notifications/push-subscription/remove")
        .acting_as(&owner)
        .json(json!({"endpoint":legacy_endpoint}))
        .await
        .assert_json_path("removed", true);
    db::query!("INSERT INTO user_inbox (user_id,title,message,type) VALUES ({owner.id},'QA','QA','qa'),({other.id},'QA','QA','qa')")
        .statement().await?;
    let count = db::query!("SELECT COUNT(*)::bigint AS n FROM web_push_outbox")
        .select_one()
        .await?
        .or_abort(500)?
        .try_get::<i64>("n")?;
    assert_eq!(count, 1);
    app.post("/notifications/push-subscription/remove")
        .acting_as(&other)
        .json(json!({"endpoint":endpoint}))
        .await
        .assert_json_path("removed", true);
    let count = db::query!("SELECT COUNT(*)::bigint AS n FROM web_push_outbox")
        .select_one()
        .await?
        .or_abort(500)?
        .try_get::<i64>("n")?;
    assert_eq!(count, 1);
    app.post("/notifications/push-subscription/remove")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({"endpoint":endpoint}))
        .await
        .assert_json_path("removed", true);
    let count = db::query!("SELECT COUNT(*)::bigint AS n FROM web_push_outbox")
        .select_one()
        .await?
        .or_abort(500)?
        .try_get::<i64>("n")?;
    assert_eq!(count, 0);
    Ok(())
}

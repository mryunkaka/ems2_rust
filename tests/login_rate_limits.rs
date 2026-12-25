use app::http::login_attempt_limits;
use app::models::UserRh;
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn login_limits_failures_from_the_same_ip_across_names(app: Application) -> laravel::Result<()> {
    create!(UserRh {
        full_name: "Rate Limit QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;

    for index in 0..5 {
        app.post("/login")
            .header("Accept", "application/json")
            .json(json!({"full_name": format!("Unknown QA {index}"), "pin": "1234"}))
            .await
            .assert_status(422);
    }
    app.post("/login")
        .header("Accept", "application/json")
        .json(json!({"full_name": "Rate Limit QA", "pin": "1234"}))
        .await
        .assert_status(429);
    Ok(())
}

#[laravel::test]
async fn login_window_prunes_old_failures_and_blocks_for_fifteen_minutes(_app: Application) -> laravel::Result<()> {
    let keys = login_attempt_limits::keys("192.0.2.42", "window qa");
    let now = laravel::now().timestamp().as_second();
    let ip = &keys[0];
    let old = now - 901;
    let recent = now - 5;
    let expiry = now + 900;
    laravel::db::query!(
        "INSERT INTO login_attempt_limits (key_hash,attempts,expires_at)
         VALUES ({ip},ARRAY[CAST({old} AS bigint),CAST({recent} AS bigint),CAST({recent} AS bigint),CAST({recent} AS bigint),CAST({recent} AS bigint)],{expiry})"
    )
    .statement()
    .await?;
    login_attempt_limits::failure(&keys).await?;
    assert!(login_attempt_limits::blocked(&keys).await?);
    let row = laravel::db::query!(
        "SELECT cardinality(attempts)::bigint AS count,blocked_until FROM login_attempt_limits WHERE key_hash={ip}"
    )
    .select_one()
    .await?
    .unwrap();
    assert_eq!(row.try_get::<i64>("count")?, 5);
    assert!((expiry..=expiry + 5).contains(&row.try_get::<i64>("blocked_until")?));
    login_attempt_limits::clear(&keys).await?;
    assert!(!login_attempt_limits::blocked(&keys).await?);
    Ok(())
}

use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn event_link_returns_to_the_selected_event_after_login(app: Application) -> laravel::Result<()> {
    let _user = create!(UserRh {
        full_name: "Event Link Login QA",
        password: "1234",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood",
    })
    .await?;
    let event = db::query!(
        "INSERT INTO events (nama_event,tanggal_event,is_active) VALUES ('Linked QA Event','2026-12-20',1) RETURNING id"
    )
    .select_one()
    .await?
    .or_abort(500)?;
    let id: i32 = event.try_get("id")?;
    let link = app.get(&format!("/dashboard/events.php?id={id}")).await;
    link.assert_redirect_to("/login");
    let login = app
        .post("/login")
        .with_cookies_from(&link)
        .json(json!({"full_name":"Event Link Login QA","pin":"1234"}))
        .await;
    login.assert_redirect_to(&format!("/dashboard/events.php?id={id}"));
    app.get(&format!("/dashboard/events.php?id={id}"))
        .with_cookies_from(&login)
        .await
        .assert_redirect_to(&format!("/dashboard/event-registration?id={id}"));
    Ok(())
}

#[laravel::test]
async fn event_registration_tracks_cancellation_and_requires_a_reason_to_register_again(
    app: Application,
) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "QA Event Participant",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood",
    })
    .await?;
    let event = db::query!(
        "INSERT INTO events (nama_event,tanggal_event,is_active) VALUES ('QA Event','2026-12-20',1) RETURNING id"
    )
    .select_one()
    .await?
    .or_abort(500)?;
    let id: i32 = event.try_get("id")?;
    let path = "/dashboard/event-registration";
    app.get(&format!("/dashboard/events.php?id={id}"))
        .acting_as(&user)
        .await
        .assert_redirect_to(&format!("{path}?id={id}"));
    app.get(&format!("{path}?id=2147483647"))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("selected", serde_json::Value::Null);

    app.get(path).await.assert_redirect_to("/login");
    app.post(path)
        .acting_as(&user)
        .json(json!({"event_id":id,"action":"register"}))
        .await
        .assert_redirect();
    app.get(&format!("{path}?id={id}"))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("registration.registered", true);
    app.post(path)
        .from(path)
        .acting_as(&user)
        .json(json!({"event_id":id,"action":"register"}))
        .await
        .assert_status(422);
    app.post(path)
        .from(path)
        .acting_as(&user)
        .json(json!({"event_id":id,"action":"cancel"}))
        .await
        .assert_status(422);
    app.post("/dashboard/event_registration_action.php")
        .acting_as(&user)
        .json(json!({"event_id":id,"action":"cancel","reason":"Jadwal berubah"}))
        .await
        .assert_redirect_to(&format!("{path}?id={id}"));
    app.post(path)
        .from(path)
        .acting_as(&user)
        .json(json!({"event_id":id,"action":"register"}))
        .await
        .assert_status(422);
    app.post("/dashboard/event_registration_action.php")
        .acting_as(&user)
        .json(json!({"event_id":id,"action":"register","reason":"Jadwal tersedia"}))
        .await
        .assert_redirect();
    app.assert_database_has(
        "event_registration_history",
        json!({"event_id":id,"action":"cancelled","reason":"Jadwal berubah"}),
    )
    .await;
    app.get(&format!("{path}?id={id}"))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("registration.registered", true);
    Ok(())
}

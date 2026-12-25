use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn live_chat_messages_replies_and_permissions(app: Application) -> laravel::Result<()> {
    let mut users = Vec::new();
    for (name, role) in [
        ("Chat QA Staff", "Staff"),
        ("Chat QA Other", "Staff"),
        ("Chat QA Director", "Director"),
    ] {
        users.push(
            create!(UserRh {
                full_name: name,
                password: "qa-pin",
                is_active: 1,
                is_verified: 1,
                role,
                unit_code: "roxwood"
            })
            .await?,
        );
    }
    app.get("/dashboard/live-chat").await.assert_redirect_to("/login");
    app.post("/dashboard/live-chat/messages")
        .acting_as(&users[0])
        .json(json!({"message":"Pesan pertama"}))
        .await
        .assert_ok();
    let row = db::query!("SELECT id FROM live_chat_messages WHERE message='Pesan pertama'")
        .select_one()
        .await?
        .unwrap();
    let id: i64 = row.try_get("id")?;
    app.post(&format!("/dashboard/live-chat/messages/{id}/update"))
        .acting_as(&users[1])
        .json(json!({"message":"Tidak boleh"}))
        .await
        .assert_forbidden();
    app.post(&format!("/dashboard/live-chat/messages/{id}/delete"))
        .acting_as(&users[0])
        .json(json!({}))
        .await
        .assert_forbidden();
    app.post("/dashboard/live-chat/messages")
        .acting_as(&users[1])
        .json(json!({"message":"Balasan","reply_to_id":id}))
        .await
        .assert_ok();
    app.post(&format!("/dashboard/live-chat/messages/{id}/update"))
        .acting_as(&users[0])
        .json(json!({"message":"Pesan diperbarui"}))
        .await
        .assert_ok();
    app.get("/dashboard/live-chat").acting_as(&users[0]).await.assert_ok();
    app.post(&format!("/dashboard/live-chat/messages/{id}/delete"))
        .acting_as(&users[2])
        .json(json!({}))
        .await
        .assert_ok();
    app.assert_database_missing("live_chat_messages", json!({"id":id}))
        .await;
    app.assert_database_has(
        "live_chat_messages",
        json!({"message":"Balasan","reply_text":"Pesan pertama"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn recruitment_live_chat_shares_only_explicit_public_messages(app: Application) -> laravel::Result<()> {
    let staff = create!(UserRh {
        full_name: "Public Chat QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let applicant = json!({"public_recruitment_medical":{"citizen":"QA123","name":"QA Applicant"},
        "recruitment_chat_medical":"qa-public-one"});
    let other = json!({"public_recruitment_medical":{"citizen":"QA456","name":"Other Applicant"},
        "recruitment_chat_medical":"qa-public-two"});
    let path = "/public/recruitment/medical/live-chat";
    app.get(path).await.assert_forbidden();
    let presence = "/public/recruitment/medical/live-chat/presence";
    app.post(presence).json(json!({})).await.assert_forbidden();
    app.post(presence)
        .with_session(applicant.clone())
        .json(json!({}))
        .await
        .assert_ok();
    app.post(presence)
        .with_session(applicant.clone())
        .json(json!({}))
        .await
        .assert_ok();
    app.post("/dashboard/live-chat/messages")
        .acting_as(&staff)
        .json(json!({"message":"Private staff message"}))
        .await
        .assert_ok();
    app.post("/dashboard/live-chat/messages")
        .acting_as(&staff)
        .json(json!({"message":"Public staff message","public_room":true}))
        .await
        .assert_ok();
    let private_id = db::query!("SELECT id FROM live_chat_messages WHERE message='Private staff message'")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i64>("id")?;
    let public_id = db::query!("SELECT id FROM live_chat_messages WHERE message='Public staff message'")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i64>("id")?;
    let response = app.get(path).with_session(applicant.clone()).await;
    response.assert_ok();
    assert!(response.text().contains("QA Applicant"));
    assert!(!response.text().contains("Public staff message"));
    assert!(!response.text().contains("Private staff message"));
    app.post(path)
        .with_session(applicant.clone())
        .json(json!({"message":"Applicant reply","reply_to_id":private_id}))
        .await
        .assert_status(422);
    app.post(path)
        .with_session(applicant.clone())
        .json(json!({"message":"Applicant reply","reply_to_id":public_id}))
        .await
        .assert_status(422);
    app.post(path)
        .with_session(applicant.clone())
        .json(json!({"message":"Applicant reply"}))
        .await
        .assert_ok();
    let message_id = db::query!("SELECT id FROM live_chat_messages WHERE message='Applicant reply'")
        .select_one()
        .await?
        .unwrap()
        .try_get::<i64>("id")?;
    app.post("/dashboard/live-chat/messages")
        .acting_as(&staff)
        .json(json!({"message":"Answer for applicant","reply_to_id":message_id}))
        .await
        .assert_ok();
    let answer = app.get(path).with_session(applicant.clone()).await;
    assert!(answer.text().contains("Answer for applicant"));
    let other_view = app.get(path).with_session(other.clone()).await;
    assert!(!other_view.text().contains("Applicant reply"));
    assert!(!other_view.text().contains("Answer for applicant"));
    app.post(path)
        .with_session(other.clone())
        .json(json!({"message":"Cross-session reply","reply_to_id":message_id}))
        .await
        .assert_status(422);
    let edit = format!("{path}/{message_id}/update");
    app.post(&edit)
        .with_session(other)
        .json(json!({"message":"Unauthorized"}))
        .await
        .assert_forbidden();
    app.post(&edit)
        .with_session(applicant)
        .json(json!({"message":"Updated applicant reply"}))
        .await
        .assert_ok();
    app.post("/dashboard/live-chat/messages")
        .acting_as(&staff)
        .json(json!({"message":"Invalid public reply","public_room":true,"reply_to_id":private_id}))
        .await
        .assert_status(422);
    let dashboard = app.get("/dashboard/live-chat").acting_as(&staff).await;
    dashboard.assert_ok();
    assert!(dashboard.text().contains("Updated applicant reply"));
    assert!(dashboard.text().contains("QA Applicant"));
    Ok(())
}

#[laravel::test]
async fn live_chat_presence_is_scoped_to_the_authenticated_account(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Chat QA Presence",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    app.post("/dashboard/live-chat/presence")
        .acting_as(&user)
        .json(json!({"path":"/dashboard/pharmacy-summary?secret=hidden"}))
        .await
        .assert_ok();
    app.assert_database_has(
        "live_chat_presence",
        json!({"user_id":user.id,"page_path":"/dashboard/pharmacy-summary"}),
    )
    .await;
    app.post("/dashboard/live-chat/presence")
        .acting_as(&user)
        .json(json!({"path":"https://example.com"}))
        .await
        .assert_status(422);
    let response = app.get("/dashboard/live-chat").acting_as(&user).await;
    response.assert_ok();
    assert!(response.text().contains("Chat QA Presence"));
    Ok(())
}

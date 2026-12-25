use app::models::UserRh;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn recruitment_chat_is_private_to_the_session_and_manageable_by_recruitment_staff(
    app: Application,
) -> laravel::Result<()> {
    let manager = create!(UserRh in "Human Resource" {
        full_name: "Recruitment QA Manager",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Manager",
        unit_code: "roxwood"
    })
    .await?;
    let staff = create!(UserRh {
        full_name: "Recruitment QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "roxwood"
    })
    .await?;
    let applicant = json!({
        "public_recruitment_medical":{"citizen":"QA123","name":"QA Applicant"},
        "recruitment_chat_medical":"qa-session-one"
    });
    let other = json!({
        "public_recruitment_medical":{"citizen":"QA456","name":"Other Applicant"},
        "recruitment_chat_medical":"qa-session-two"
    });
    app.get("/public/recruitment/medical/chat").await.assert_status(403);
    app.post("/public/recruitment/medical/chat")
        .with_session(applicant.clone())
        .json(json!({"message":"Pertanyaan pelamar"}))
        .await
        .assert_ok();
    let own = app
        .get("/public/recruitment/medical/chat")
        .with_session(applicant.clone())
        .await;
    own.assert_ok();
    assert!(own.text().contains("Pertanyaan pelamar"));
    let isolated = app.get("/public/recruitment/medical/chat").with_session(other).await;
    isolated.assert_ok();
    assert!(!isolated.text().contains("Pertanyaan pelamar"));
    app.get("/dashboard/recruitment-chat")
        .acting_as(&staff)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();
    let inbox = app.get("/dashboard/recruitment-chat").acting_as(&manager).await;
    inbox.assert_ok();
    assert!(inbox.text().contains("QA Applicant"));
    let row = laravel::db::query!("SELECT id FROM recruitment_chat_threads WHERE applicant_name='QA Applicant'")
        .select_one()
        .await?
        .unwrap();
    let id: i64 = row.try_get("id")?;
    let message =
        laravel::db::query!("SELECT id FROM recruitment_chat_messages WHERE thread_id={id} AND is_staff=false")
            .select_one()
            .await?
            .unwrap();
    let message_id: i64 = message.try_get("id")?;
    let edit_url = format!("/public/recruitment/medical/chat/messages/{message_id}/update");
    app.post(&edit_url)
        .with_session(
            json!({"public_recruitment_medical":{"citizen":"QA456","name":"Other Applicant"},
            "recruitment_chat_medical":"qa-session-two"}),
        )
        .json(json!({"message":"Tidak boleh"}))
        .await
        .assert_status(404);
    app.post(&edit_url)
        .with_session(applicant.clone())
        .json(json!({"message":"Pertanyaan diperbarui"}))
        .await
        .assert_ok();
    app.post(&format!("/dashboard/recruitment-chat/messages/{message_id}/update"))
        .acting_as(&manager)
        .json(json!({"message":"Tidak boleh"}))
        .await
        .assert_status(404);
    app.post(&format!("/dashboard/recruitment-chat/{id}"))
        .acting_as(&staff)
        .json(json!({"message":"Ditolak"}))
        .await
        .assert_forbidden();
    app.post(&format!("/dashboard/recruitment-chat/{id}"))
        .acting_as(&manager)
        .json(json!({"message":"Jawaban pengelola"}))
        .await
        .assert_ok();
    let reply = app
        .get("/public/recruitment/medical/chat")
        .with_session(applicant.clone())
        .await;
    reply.assert_ok();
    assert!(reply.text().contains("Jawaban pengelola"));
    let reply_row =
        laravel::db::query!("SELECT id FROM recruitment_chat_messages WHERE thread_id={id} AND is_staff=true")
            .select_one()
            .await?
            .unwrap();
    let reply_id: i64 = reply_row.try_get("id")?;
    app.post("/public/recruitment/medical/chat")
        .with_session(applicant.clone())
        .json(json!({"message":"Balasan pelamar","reply_to_id":reply_id}))
        .await
        .assert_ok();
    let conversation = app
        .get("/public/recruitment/medical/chat")
        .with_session(applicant.clone())
        .await;
    conversation.assert_ok();
    assert!(conversation.text().contains("reply_text"));
    assert!(conversation.text().contains("Jawaban pengelola"));
    app.post("/public/recruitment/medical/chat")
        .with_session(
            json!({"public_recruitment_medical":{"citizen":"QA456","name":"Other Applicant"},
            "recruitment_chat_medical":"qa-session-two"}),
        )
        .json(json!({"message":"Balasan lintas sesi","reply_to_id":reply_id}))
        .await
        .assert_status(422);
    app.post("/public/recruitment/medical/chat")
        .with_session(
            json!({"public_recruitment_medical":{"citizen":"QA456","name":"Other Applicant"},
            "recruitment_chat_medical":"qa-session-two"}),
        )
        .json(json!({"message":"Pesan pelamar lain"}))
        .await
        .assert_ok();
    let other_message =
        laravel::db::query!("SELECT id FROM recruitment_chat_messages WHERE message='Pesan pelamar lain'")
            .select_one()
            .await?
            .unwrap()
            .try_get::<i64>("id")?;
    app.post(&format!("/dashboard/recruitment-chat/{id}"))
        .acting_as(&manager)
        .json(json!({"message":"Balasan lintas percakapan","reply_to_id":other_message}))
        .await
        .assert_status(422);
    app.post(&format!("/dashboard/recruitment-chat/{id}"))
        .acting_as(&manager)
        .json(json!({"message":"Balasan terkait","reply_to_id":message_id}))
        .await
        .assert_ok();
    app.assert_database_has(
        "recruitment_chat_messages",
        json!({"thread_id":id,"reply_to_id":message_id,"message":"Balasan terkait"}),
    )
    .await;
    app.post(&format!("/public/recruitment/medical/chat/messages/{reply_id}/update"))
        .with_session(applicant)
        .json(json!({"message":"Tidak boleh"}))
        .await
        .assert_status(404);
    app.post(&format!("/dashboard/recruitment-chat/messages/{reply_id}/update"))
        .acting_as(&manager)
        .json(json!({"message":"Jawaban diperbarui"}))
        .await
        .assert_ok();
    app.assert_database_has(
        "recruitment_chat_messages",
        json!({"id":reply_id,"message":"Jawaban diperbarui"}),
    )
    .await;
    Ok(())
}

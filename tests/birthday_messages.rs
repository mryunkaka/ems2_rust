use app::jobs::birthday_messages::{SendBirthdayMessage, queue_for_evening};
use app::models::UserRh;
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn birthday_inbox_is_sent_after_seven_and_only_once(app: Application) -> laravel::Result<()> {
    db::query!("UPDATE system_ai_settings SET is_enabled=0")
        .statement()
        .await?;
    let user = create!(UserRh {
        full_name: "Birthday QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let id = user.id as i32;
    db::query!("UPDATE user_rh SET tanggal_lahir_ic='1998-12-18' WHERE id={id}")
        .statement()
        .await?;
    assert!(queue_for_evening(Some("2026-12-18 18:59:00+07")).await?.is_empty());
    let requests = queue_for_evening(Some("2026-12-18 19:00:00+07")).await?;
    let (request_id, user_id, date_key) = requests.into_iter().find(|r| r.1 == id).unwrap();
    assert!(
        queue_for_evening(Some("2026-12-18 19:15:00+07"))
            .await?
            .iter()
            .all(|r| r.1 != id)
    );
    let job = SendBirthdayMessage {
        request_id,
        user_id,
        date_key,
    };
    job.send_at(Some("2026-12-18 19:00:00+07")).await?;
    job.send_at(Some("2026-12-18 19:15:00+07")).await?;
    let count: i64 =
        db::query!("SELECT count(*) AS count FROM user_inbox WHERE user_id={id} AND type='birthday_evening'")
            .select_one()
            .await?
            .unwrap()
            .try_get("count")?;
    assert_eq!(count, 1);
    app.assert_database_has(
        "user_inbox",
        json!({"user_id":id,"title":"Ucapan Ulang Tahun ke-28","type":"birthday_evening"}),
    )
    .await;
    let message: String = db::query!("SELECT message FROM user_inbox WHERE user_id={id} AND type='birthday_evening'")
        .select_one()
        .await?
        .unwrap()
        .try_get("message")?;
    assert!(message.contains("Jumat"));
    assert!(message.contains("Sagittarius"));
    assert!(message.contains("hangat dan reflektif"));
    assert!(message.contains("Nama belakang QA"));
    assert!(
        queue_for_evening(Some("2026-12-18 20:00:00+07"))
            .await?
            .iter()
            .all(|r| r.1 != id)
    );
    Ok(())
}

#[laravel::test]
async fn birthday_message_uses_configured_provider_when_available(app: Application) -> laravel::Result<()> {
    use laravel::http::client;
    db::query!("UPDATE system_ai_settings SET is_enabled=0")
        .statement()
        .await?;
    db::query!("INSERT INTO system_ai_settings (provider,is_enabled,gemini_api_key,default_model) VALUES ('gemini',1,'qa-key','qa-model')").statement().await?;
    db::query!("DELETE FROM system_ai_settings WHERE id <> (SELECT max(id) FROM system_ai_settings)")
        .statement()
        .await?;
    db::query!("UPDATE system_api_controls SET is_enabled=1 WHERE control_key IN ('all_external_apis','ai_providers')")
        .statement()
        .await?;
    let user = create!(UserRh {
        full_name: "Birthday AI QA",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff",
        unit_code: "qa-unit"
    })
    .await?;
    let id = user.id as i32;
    db::query!("UPDATE user_rh SET tanggal_lahir_ic='1998-12-18' WHERE id={id}")
        .statement()
        .await?;
    let (request_id, user_id, date_key) = queue_for_evening(Some("2026-12-18 19:00:00+07"))
        .await?
        .into_iter()
        .find(|r| r.1 == id)
        .unwrap();
    let http = client::fake().with("generativelanguage.googleapis.com/*", json!({"candidates":[{"content":{"parts":[{"text":"{\"message\":\"Selamat ulang tahun, semoga sehat dan sukses selalu.\"}"}]}}]}));
    SendBirthdayMessage {
        request_id,
        user_id,
        date_key,
    }
    .send_at(Some("2026-12-18 19:00:00+07"))
    .await?;
    http.assert_sent_count(1);
    app.assert_database_has("user_inbox", json!({"user_id":id,"message":"Selamat ulang tahun, semoga sehat dan sukses selalu.","type":"birthday_evening"})).await;
    Ok(())
}

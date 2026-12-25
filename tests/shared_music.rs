use app::models::UserRh;
use laravel::db;
mod support;

use laravel::testing::prelude::*;
use support::create;

#[laravel::test]
async fn concurrent_play_and_delete_leave_a_valid_current_track(app: Application) -> laravel::Result<()> {
    let director = create!(UserRh {
        full_name: "Music Race Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director"
    })
    .await?;
    let path = "/dashboard/shared-music";
    for url in ["https://example.com/first.mp3", "https://example.com/second.mp3"] {
        app.post(&format!("{path}/queue"))
            .acting_as(&director)
            .json(json!({"url":url}))
            .await
            .assert_ok();
    }
    let rows = db::query!("SELECT id FROM shared_music_queue ORDER BY id")
        .select()
        .await?;
    let first: i64 = rows[0].try_get("id")?;
    let second: i64 = rows[1].try_get("id")?;
    let play = format!("{path}/{second}/play");
    let delete = format!("{path}/{second}/delete");
    let (played, deleted) = tokio::join!(
        async { app.post(&play).acting_as(&director).json(json!({})).await },
        async { app.post(&delete).acting_as(&director).json(json!({})).await },
    );
    assert!(matches!(played.status().as_u16(), 200 | 404));
    deleted.assert_ok();
    let state = db::query!("SELECT track_id,started_at IS NOT NULL AS started FROM shared_music_playback WHERE id=1")
        .select_one()
        .await?
        .unwrap();
    assert_eq!(state.try_get::<Option<i64>>("track_id")?, Some(first));
    assert!(state.try_get::<bool>("started")?);
    assert!(
        db::query!("SELECT id FROM shared_music_queue WHERE id={second}")
            .select_one()
            .await?
            .is_none()
    );
    Ok(())
}

#[laravel::test]
async fn shared_music_queue_and_controls_respect_roles(app: Application) -> laravel::Result<()> {
    let staff = create!(UserRh {
        full_name: "Music QA Staff",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff"
    })
    .await?;
    let director = create!(UserRh {
        full_name: "Music QA Director",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Director"
    })
    .await?;
    let path = "/dashboard/shared-music";
    app.get(path).await.assert_redirect_to("/login");
    app.post(&format!("{path}/queue"))
        .acting_as(&staff)
        .json(json!({"url":"javascript:alert(1)"}))
        .await
        .assert_status(422);
    app.post(&format!("{path}/queue"))
        .acting_as(&staff)
        .json(json!({"url":"https://www.youtube.com/watch?v=abcdefghijk"}))
        .await
        .assert_ok();
    let before = db::query!("SELECT track_id FROM shared_music_playback WHERE id=1")
        .select_one()
        .await?
        .unwrap();
    assert_eq!(before.try_get::<Option<i64>>("track_id")?, None);
    app.get(path).acting_as(&director).await.assert_ok();
    let bootstrapped = db::query!("SELECT track_id FROM shared_music_playback WHERE id=1")
        .select_one()
        .await?
        .unwrap();
    assert!(bootstrapped.try_get::<Option<i64>>("track_id")?.is_some());
    app.post(&format!("{path}/queue"))
        .acting_as(&director)
        .json(json!({"url":"https://example.com/audio.mp3"}))
        .await
        .assert_ok();
    let rows = db::query!("SELECT id FROM shared_music_queue ORDER BY id")
        .select()
        .await?;
    let first: i64 = rows[0].try_get("id")?;
    let second: i64 = rows[1].try_get("id")?;
    app.post(&format!("{path}/{first}/play"))
        .acting_as(&staff)
        .json(json!({}))
        .await
        .assert_forbidden();
    app.post(&format!("{path}/{first}/play"))
        .acting_as(&director)
        .json(json!({}))
        .await
        .assert_ok();
    app.post(&format!("{path}/{first}/ended"))
        .acting_as(&staff)
        .json(json!({"duration_seconds":60}))
        .await
        .assert_ok();
    let current = db::query!("SELECT track_id FROM shared_music_playback WHERE id=1")
        .select_one()
        .await?
        .unwrap();
    assert_eq!(current.try_get::<Option<i64>>("track_id")?, Some(first));
    app.post(&format!("{path}/{first}/skip"))
        .acting_as(&director)
        .json(json!({}))
        .await
        .assert_ok();
    let current = db::query!("SELECT track_id FROM shared_music_playback WHERE id=1")
        .select_one()
        .await?
        .unwrap();
    assert_eq!(current.try_get::<Option<i64>>("track_id")?, Some(second));
    app.post(&format!("{path}/{second}/delete"))
        .acting_as(&staff)
        .json(json!({}))
        .await
        .assert_forbidden();
    app.post(&format!("{path}/{second}/delete"))
        .acting_as(&director)
        .json(json!({}))
        .await
        .assert_ok();
    let current = db::query!("SELECT track_id FROM shared_music_playback WHERE id=1")
        .select_one()
        .await?
        .unwrap();
    assert_eq!(current.try_get::<Option<i64>>("track_id")?, None);
    Ok(())
}

#[laravel::test]
async fn shared_music_classifies_links_without_trusting_hostnames(app: Application) -> laravel::Result<()> {
    let user = create!(UserRh {
        full_name: "Music QA Links",
        password: "qa-pin",
        is_active: 1,
        is_verified: 1,
        role: "Staff"
    })
    .await?;
    for url in [
        "https://youtu.be/abcdefghijk",
        "https://open.spotify.com/track/abc123",
        "https://open.spotify.com/intl-id/track/1234567890123456789012/?si=test",
        "https://youtube.com.evil.example/watch?v=abcdefghijk",
        "https://example.com/file.ogg",
    ] {
        app.post("/dashboard/shared-music/queue")
            .acting_as(&user)
            .json(json!({"url":url}))
            .await
            .assert_ok();
    }
    for (url, source) in [
        ("https://youtu.be/abcdefghijk", "youtube"),
        ("https://open.spotify.com/track/abc123", "spotify"),
        (
            "https://open.spotify.com/intl-id/track/1234567890123456789012/?si=test",
            "spotify",
        ),
        ("https://youtube.com.evil.example/watch?v=abcdefghijk", "link"),
        ("https://example.com/file.ogg", "audio"),
    ] {
        app.assert_database_has("shared_music_queue", json!({"url":url,"source_type":source}))
            .await;
    }
    Ok(())
}

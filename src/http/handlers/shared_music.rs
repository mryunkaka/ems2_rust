use laravel::auth::Authenticated;
use laravel::db::{self, AnyTransaction};
use laravel::prelude::{Json, Params, Valid};
use laravel::validation::invalid;
use serde_json::{Value, json};
use url::Url;

use crate::models::UserRh;

#[laravel::input]
#[validate(authenticated)]
pub struct TrackInput {
    #[validate(required, max_length(2000))]
    url: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct EndedInput {
    #[validate(min_value(5), max_value(86400))]
    duration_seconds: i32,
}

struct Track {
    url: String,
    title: String,
    source: &'static str,
    youtube_id: Option<String>,
}

fn valid_video_id(id: &str) -> bool {
    id.len() == 11 && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

fn parse_track(raw: &str) -> Option<Track> {
    let url = Url::parse(raw.trim()).ok()?;
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    let host = url.host_str()?.to_ascii_lowercase();
    let segments: Vec<_> = url.path_segments()?.filter(|segment| !segment.is_empty()).collect();
    let youtube = matches!(
        host.as_str(),
        "youtube.com" | "www.youtube.com" | "m.youtube.com" | "music.youtube.com"
    );
    let short = host == "youtu.be";
    let youtube_id = if short {
        segments
            .first()
            .copied()
            .filter(|id| valid_video_id(id))
            .map(str::to_owned)
    } else if youtube {
        url.query_pairs()
            .find(|(k, _)| k == "v")
            .map(|(_, v)| v.into_owned())
            .or_else(|| {
                if matches!(segments.first(), Some(&"shorts" | &"embed" | &"live")) {
                    segments.get(1).map(|s| s.to_string())
                } else {
                    None
                }
            })
            .filter(|id| valid_video_id(id))
    } else {
        None
    };
    if (youtube || short) && youtube_id.is_none() {
        return None;
    }
    let spotify_track = match segments.as_slice() {
        ["track", id] => Some(*id),
        [locale, "track", id]
            if locale.len() == 7
                && locale.starts_with("intl-")
                && locale[5..].bytes().all(|c| c.is_ascii_alphabetic()) =>
        {
            Some(*id)
        }
        _ => None,
    }
    .filter(|id| !id.is_empty() && id.bytes().all(|c| c.is_ascii_alphanumeric()));
    let source = if youtube_id.is_some() {
        "youtube"
    } else if [".mp3", ".wav", ".ogg", ".m4a", ".aac", ".flac"]
        .iter()
        .any(|extension| url.path().to_ascii_lowercase().ends_with(extension))
    {
        "audio"
    } else if host == "open.spotify.com" && spotify_track.is_some() {
        "spotify"
    } else {
        "link"
    };
    let title = if let Some(id) = youtube_id.as_ref() {
        format!("YouTube {id}")
    } else if let Some(id) = spotify_track.filter(|_| host == "open.spotify.com") {
        format!("Spotify {id}")
    } else {
        segments
            .last()
            .filter(|s| !s.is_empty())
            .map(|s| s.replace(['-', '_'], " "))
            .unwrap_or_else(|| host.clone())
            .chars()
            .take(160)
            .collect()
    };
    Some(Track {
        url: url.to_string(),
        title,
        source,
        youtube_id,
    })
}

pub(crate) fn can_manage(user: &UserRh) -> bool {
    user.is_programmer_roxwood()
        || matches!(
            user.role.trim().to_lowercase().as_str(),
            "director" | "vice director" | "programmer roxwood"
        )
}

pub async fn index(Authenticated(user): Authenticated<UserRh>) -> laravel::Result<Json<Value>> {
    if can_manage(&user) {
        db::transaction(async |tx| {
            db::query!(tx, "SELECT id FROM shared_music_playback WHERE id=1 FOR UPDATE")
                .select_one()
                .await?;
            db::query!(
                tx,
                "UPDATE shared_music_playback SET track_id=(SELECT id FROM shared_music_queue WHERE source_type<>'link' ORDER BY id LIMIT 1),started_at=clock_timestamp() WHERE id=1 AND track_id IS NULL AND EXISTS (SELECT 1 FROM shared_music_queue WHERE source_type<>'link')"
            )
            .statement()
            .await?;
            Ok(())
        })
        .await?;
    }
    let queue =
        db::query!(r#"SELECT id,added_by_name,url,title,source_type,youtube_id FROM shared_music_queue ORDER BY id"#)
            .select()
            .await?
            .into_iter()
            .map(|row| -> laravel::Result<Value> {
                Ok(
                    json!({"id":row.try_get::<i64>("id")?,"name":row.try_get::<String>("added_by_name")?,
            "url":row.try_get::<String>("url")?,"title":row.try_get::<String>("title")?,
            "source":row.try_get::<String>("source_type")?,"youtube_id":row.try_get::<Option<String>>("youtube_id")?}),
                )
            })
            .collect::<laravel::Result<Vec<_>>>()?;
    let clock = db::query!(
        r#"SELECT track_id, (extract(epoch FROM started_at)*1000)::bigint AS started_ms,
        (extract(epoch FROM clock_timestamp())*1000)::bigint AS now_ms FROM shared_music_playback WHERE id=1"#
    )
    .select_one()
    .await?
    .expect("shared music state");
    Ok(Json(
        json!({"queue":queue,"track_id":clock.try_get::<Option<i64>>("track_id")?,
        "started_ms":clock.try_get::<Option<i64>>("started_ms")?,"now_ms":clock.try_get::<i64>("now_ms")?,
        "can_manage":can_manage(&user)}),
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<TrackInput>,
) -> laravel::Result<Json<Value>> {
    let Some(track) = parse_track(&form.url) else {
        invalid!(url => "Gunakan tautan HTTPS yang valid.");
    };
    let user_id = user.id as i64;
    db::transaction(async |tx| {
        db::query!(tx, "SELECT id FROM shared_music_playback WHERE id=1 FOR UPDATE").select_one().await?;
        let row = db::query!(tx,
            r#"INSERT INTO shared_music_queue (added_by,added_by_name,url,title,source_type,youtube_id)
            VALUES ({user_id},{user.full_name},{track.url},{track.title},{track.source},{track.youtube_id}) RETURNING id"#
        ).select_one().await?.expect("inserted track");
        let id: i64 = row.try_get("id")?;
        if can_manage(&user) && track.source != "link" {
            db::query!(tx, "UPDATE shared_music_playback SET track_id={id},started_at=clock_timestamp() WHERE id=1 AND track_id IS NULL")
                .statement().await?;
        }
        Ok(())
    }).await?;
    Ok(Json(json!({"ok":true})))
}

pub async fn play(Authenticated(user): Authenticated<UserRh>, Params(id): Params<i64>) -> laravel::Result<Json<Value>> {
    if !can_manage(&user) {
        laravel::abort!(403);
    }
    let played = db::transaction(async |tx| {
        db::query!(tx, "SELECT id FROM shared_music_playback WHERE id=1 FOR UPDATE")
            .select_one()
            .await?;
        let track = db::query!(
            tx,
            "SELECT id FROM shared_music_queue WHERE id={id} AND source_type<>'link'"
        )
        .select_one()
        .await?;
        if track.is_none() {
            return Ok(false);
        }
        db::query!(
            tx,
            "UPDATE shared_music_playback SET track_id={id},started_at=clock_timestamp() WHERE id=1"
        )
        .statement()
        .await?;
        Ok(true)
    })
    .await?;
    if !played {
        laravel::abort!(404);
    }
    Ok(Json(json!({"ok":true})))
}

async fn advance(id: i64, duration: Option<i32>) -> laravel::Result<bool> {
    db::transaction(async |tx| advance_in_transaction(tx, id, duration).await).await
}

async fn advance_in_transaction(tx: &mut AnyTransaction<'_>, id: i64, duration: Option<i32>) -> laravel::Result<bool> {
    let state = db::query!(tx, "SELECT track_id,coalesce(extract(epoch FROM (clock_timestamp()-started_at)),0)::bigint AS elapsed FROM shared_music_playback WHERE id=1 FOR UPDATE")
            .select_one().await?.expect("shared music state");
    let current: Option<i64> = state.try_get("track_id")?;
    let elapsed: i64 = state.try_get("elapsed")?;
    if current != Some(id) || duration.is_some_and(|d| elapsed + 2 < i64::from(d)) {
        return Ok(false);
    }
    let next = db::query!(
        tx,
        "SELECT id FROM shared_music_queue WHERE id<>{id} AND source_type<>'link' ORDER BY id LIMIT 1"
    )
    .select_one()
    .await?
    .map(|r| r.try_get::<i64>("id"))
    .transpose()?;
    db::query!(tx, "UPDATE shared_music_playback SET track_id={next},started_at=CASE WHEN {next}::bigint IS NULL THEN NULL ELSE clock_timestamp() END WHERE id=1").statement().await?;
    db::query!(tx, "DELETE FROM shared_music_queue WHERE id={id}")
        .statement()
        .await?;
    Ok(true)
}

pub async fn skip(Authenticated(user): Authenticated<UserRh>, Params(id): Params<i64>) -> laravel::Result<Json<Value>> {
    if !can_manage(&user) {
        laravel::abort!(403);
    }
    Ok(Json(json!({"ok":advance(id,None).await?})))
}

pub async fn ended(
    Authenticated(_): Authenticated<UserRh>,
    Params(id): Params<i64>,
    Valid(form): Valid<EndedInput>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(json!({"ok":advance(id,Some(form.duration_seconds)).await?})))
}

pub async fn destroy(
    Authenticated(user): Authenticated<UserRh>,
    Params(id): Params<i64>,
) -> laravel::Result<Json<Value>> {
    if !can_manage(&user) {
        laravel::abort!(403);
    }
    let removed = db::transaction(async |tx| {
        let current = db::query!(tx, "SELECT track_id FROM shared_music_playback WHERE id=1 FOR UPDATE")
            .select_one()
            .await?
            .expect("shared music state")
            .try_get::<Option<i64>>("track_id")?;
        if current == Some(id) {
            return advance_in_transaction(tx, id, None).await;
        }
        Ok(
            db::query!(tx, "DELETE FROM shared_music_queue WHERE id={id} RETURNING id")
                .select_one()
                .await?
                .is_some(),
        )
    })
    .await?;
    if !removed {
        laravel::abort!(404);
    }
    Ok(Json(json!({"ok":true})))
}

use laravel::auth::Authenticated;
use laravel::db;
use laravel::prelude::{IntoResponse, Json, Redirect, Valid};
use laravel::validation::{ValidRequest, invalid};
use laravel_webpush::{Subscription, VapidKeys};

use crate::models::UserRh;

#[laravel::input]
#[validate(authenticated)]
pub struct PushSubscriptionInput {
    #[validate(required, max_length(512))]
    endpoint: String,
    #[validate(required, max_length(128))]
    p256dh: String,
    #[validate(required, max_length(64))]
    auth: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct RemoveSubscription {
    #[validate(required, max_length(512))]
    endpoint: String,
}

#[laravel::input]
pub struct SubscriptionKeys {
    p256dh: String,
    auth: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LegacySubscriptionInput {
    #[validate(required, max_length(512))]
    endpoint: String,
    keys: SubscriptionKeys,
}

pub fn public_key() -> Option<String> {
    let public = std::env::var("WEB_PUSH_PUBLIC_KEY").ok()?;
    let private = std::env::var("WEB_PUSH_PRIVATE_KEY").ok()?;
    VapidKeys::from_base64(&public, &private).ok()?;
    Some(public)
}

pub fn allowed_endpoint(endpoint: &str) -> bool {
    let Ok(url) = url::Url::parse(endpoint) else {
        return false;
    };
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return false;
    }
    let host = url.host_str().unwrap_or_default();
    host == "fcm.googleapis.com"
        || host == "web.push.apple.com"
        || host == "updates.push.services.mozilla.com"
        || host.ends_with(".push.services.mozilla.com")
        || host.ends_with(".notify.windows.com")
}

pub async fn store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<PushSubscriptionInput>,
) -> laravel::Result<Redirect> {
    save_subscription(&user, &form).await?;
    Ok(Redirect::back())
}

pub async fn legacy_store(
    Authenticated(user): Authenticated<UserRh>,
    Valid(form): Valid<LegacySubscriptionInput>,
) -> laravel::Result<&'static str> {
    let subscription = PushSubscriptionInput {
        endpoint: form.endpoint,
        p256dh: form.keys.p256dh,
        auth: form.keys.auth,
    };
    save_subscription(&user, &subscription).await?;
    Ok("OK")
}

async fn save_subscription(user: &UserRh, form: &PushSubscriptionInput) -> laravel::Result<()> {
    if public_key().is_none() {
        laravel::abort!(503);
    }
    if form.endpoint.len() > 512
        || form.p256dh.len() > 128
        || form.auth.len() > 64
        || !allowed_endpoint(&form.endpoint)
        || !valid_keys(&form.endpoint, &form.p256dh, &form.auth)
    {
        invalid!(endpoint => "Subscription notifikasi tidak valid.");
    }
    db::transaction(async |tx| {
        let lock = format!("web-push:{}", form.endpoint);
        db::query!(tx, "SELECT pg_advisory_xact_lock(hashtextextended({lock},0))").statement().await?;
        db::query!(tx, "DELETE FROM user_push_subscriptions WHERE endpoint={form.endpoint} AND user_id<>{user.id}::bigint AND app_origin='ems2-rust'")
            .statement().await?;
        db::query!(tx, "INSERT INTO user_push_subscriptions (user_id,endpoint,p256dh,auth,app_origin)
            VALUES ({user.id}::bigint,{form.endpoint},{form.p256dh},{form.auth},'ems2-rust')
            ON CONFLICT (user_id,endpoint) DO UPDATE SET p256dh=EXCLUDED.p256dh,auth=EXCLUDED.auth,
            app_origin=EXCLUDED.app_origin,updated_at=CURRENT_TIMESTAMP").statement().await?;
        Ok(())
    }).await?;
    Ok(())
}

pub async fn destroy(
    Authenticated(user): Authenticated<UserRh>,
    input: ValidRequest<RemoveSubscription>,
) -> laravel::Result<laravel::http::Response> {
    let request = input.request();
    let form = &*input;
    db::query!("DELETE FROM user_push_subscriptions WHERE user_id={user.id}::bigint AND endpoint={form.endpoint} AND app_origin='ems2-rust'")
        .statement().await?;
    if request
        .header("accept")
        .is_some_and(|value| value.contains("application/json"))
    {
        return Ok(Json(serde_json::json!({"removed": true})).into_response());
    }
    Ok(Redirect::back().into_response())
}

fn valid_keys(endpoint: &str, p256dh: &str, auth: &str) -> bool {
    Subscription::new(endpoint, p256dh, auth).is_ok()
}

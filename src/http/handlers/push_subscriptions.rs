use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use laravel::db;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::Value;

use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct StorePushSubscriptionRequest {
    #[validate(required, max_length(512))]
    endpoint: String,
    keys: Option<Value>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    input: ValidRequest<StorePushSubscriptionRequest>,
) -> laravel::Result<Response> {
    let (form, _) = input.into_parts();
    let public_key = form
        .keys
        .as_ref()
        .and_then(|keys| keys.get("p256dh"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let auth_secret = form
        .keys
        .as_ref()
        .and_then(|keys| keys.get("auth"))
        .and_then(Value::as_str)
        .unwrap_or_default();

    let public_key_bytes = URL_SAFE_NO_PAD.decode(public_key).ok();
    let auth_secret_bytes = URL_SAFE_NO_PAD.decode(auth_secret).ok();
    if public_key_bytes.as_ref().is_none_or(|bytes| bytes.len() != 65)
        || auth_secret_bytes.as_ref().is_none_or(|bytes| bytes.len() != 16)
        || form.endpoint.len() > 512
        || !crate::pharmacy::online_check::allowed_push_endpoint(&form.endpoint)
    {
        laravel::abort!(400, "Invalid push subscription.");
    }

    let user_id = user.id;
    let endpoint = form.endpoint;
    db::query!(
        "INSERT INTO user_push_subscriptions (user_id, endpoint, p256dh, auth, created_at) VALUES ({user_id}, {endpoint}, {public_key}, {auth_secret}, NOW()) ON DUPLICATE KEY UPDATE p256dh = VALUES(p256dh), auth = VALUES(auth), updated_at = NOW()"
    )
    .insert()
    .await?;

    Ok(Response::new("OK").with_header("content-type", "text/plain; charset=UTF-8"))
}

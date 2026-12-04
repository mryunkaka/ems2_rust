mod handle_inertia_requests;

use laravel::auth::Auth;
use laravel::hash::{self, PasswordHash};
use laravel::http::{Method, Next, middleware};
use laravel::prelude::*;

use crate::models::User;

pub use handle_inertia_requests::HandleInertiaRequests;

#[middleware]
pub async fn example_middleware(
    auth: Auth<User>,
    session: Session,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let remember_cookie = request.cookie("remember_login");
    let mut stale_cookie = false;

    if !auth.check().await?
        && let Some(cookie) = remember_cookie.as_deref()
    {
        let mut restored = false;
        if let Some((id, token)) = cookie.split_once(':')
            && let Ok(user_id) = id.parse::<i64>()
        {
            let hashes = laravel::db::query!(
                "SELECT token_hash FROM remember_tokens WHERE user_id = {user_id} AND expired_at > NOW()"
            )
            .select_as::<RememberTokenHash>()
            .await?;
            for stored in hashes {
                if hash::check(token, &stored.token_hash).await {
                    let user = laravel::db::query!(
                        "SELECT id, full_name, pin, role, division, unit_code, can_view_all_units, position, is_verified, is_active, NULL AS remember_token FROM user_rh WHERE id = {user_id} AND is_verified = 1 AND is_active = 1"
                    )
                    .select_one_as::<User>()
                    .await?;
                    if let Some(user) = user {
                        auth.login(&user).await?;
                        restored = true;
                    }
                    break;
                }
            }
        }
        stale_cookie = !restored;
    }

    if !auth.check().await?
        && request.method() == Method::GET
        && request.path() == "/dashboard/events.php"
        && let Some(path_and_query) = request.uri().path_and_query()
    {
        let requested = path_and_query.as_str();
        if safe_intended_event_url(requested).is_some() {
            session.put("auth_intended_url", requested.to_owned());
        }
    }

    let response = next.run(request).await;
    if stale_cookie {
        Ok(response.without_cookie("remember_login"))
    } else {
        Ok(response)
    }
}

fn safe_intended_event_url(candidate: &str) -> Option<&str> {
    let (path, query) = candidate.split_once('?').unwrap_or((candidate, ""));
    if path != "/dashboard/events.php"
        || (!query.is_empty()
            && !query.strip_prefix("id=").is_some_and(|id| {
                !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit()) && !id.starts_with('0')
            }))
    {
        return None;
    }
    Some(candidate)
}

#[derive(laravel::db::FromRow)]
struct RememberTokenHash {
    token_hash: PasswordHash,
}

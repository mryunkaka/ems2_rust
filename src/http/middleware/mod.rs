mod handle_inertia_requests;

use laravel::auth::Auth;
use laravel::hash::{self, PasswordHash};
use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::models::User;

pub use handle_inertia_requests::HandleInertiaRequests;

#[middleware]
pub async fn example_middleware(auth: Auth<User>, request: Request, next: Next) -> laravel::Result<Response> {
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

    let response = next.run(request).await;
    if stale_cookie {
        Ok(response.without_cookie("remember_login"))
    } else {
        Ok(response)
    }
}

#[derive(laravel::db::FromRow)]
struct RememberTokenHash {
    token_hash: PasswordHash,
}

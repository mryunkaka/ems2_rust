use laravel::auth::Auth;
use laravel::hash::{self, PasswordHash};
use laravel::http::{Method, Next, StatusCode, middleware};
use laravel::prelude::*;
use std::collections::HashSet;

use crate::models::User;

#[middleware]
pub async fn redirect_unauthenticated(auth: Auth<User>, request: Request, next: Next) -> laravel::Result<Response> {
    if auth.check().await? {
        Ok(next.run(request).await)
    } else if request.expects_json()
        || matches!(
            request.path(),
            "/actions/confirm_farmasi_online.php" | "/actions/set_farmasi_offline.php"
        )
    {
        Ok(StatusCode::UNAUTHORIZED.into_response())
    } else {
        Ok(Redirect::to("/login").into_response())
    }
}

#[middleware]
pub async fn example_middleware(
    auth: Auth<User>,
    session: Session,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let validate_remember_cookie_only = request.path() == "/auth/check_session.php";
    let remember_cookie = request.cookie("remember_login");
    let mut stale_cookie = false;

    if !validate_remember_cookie_only
        && !auth.check().await?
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

    if !validate_remember_cookie_only
        && !auth.check().await?
        && request.method() == Method::GET
        && request.path() == "/dashboard/events.php"
        && let Some(path_and_query) = request.uri().path_and_query()
    {
        let requested = path_and_query.as_str();
        if safe_intended_event_url(requested).is_some() {
            session.put("auth_intended_url", requested.to_owned());
        }
    }

    if let Some(user) = auth.user().await?
        && let Some(script) = request.path().strip_prefix("/dashboard/")
        && let Some(message) = missing_profile_prerequisite(&user, script).await?
    {
        return Ok(Redirect::to("/dashboard/setting_akun.php")
            .with("error", message)
            .into_response());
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

async fn missing_profile_prerequisite(user: &User, script: &str) -> laravel::Result<Option<&'static str>> {
    if matches!(
        script,
        "setting_akun.php"
            | "setting_akun_action.php"
            | "setting_akun_quick_save.php"
            | "setting_akun_delete_document.php"
    ) {
        return Ok(None);
    }

    let user_id = user.id;
    let columns = profile_columns().await?;
    if columns.contains("tanggal_lahir_ic") {
        let value: Option<Option<String>> =
            laravel::db::query!("SELECT CAST(tanggal_lahir_ic AS CHAR) FROM user_rh WHERE id = {user_id}")
                .scalar::<Option<String>>()
                .await?;
        if value.flatten().as_deref().is_none_or(str::is_empty) {
            return Ok(Some(
                "Tanggal lahir IC sesuai KTP wajib diisi terlebih dahulu sebelum mengakses halaman dashboard.",
            ));
        }
    }

    if normalize_position(user.position.as_deref()) != "trainee" && columns.contains("file_kontrak_kerja") {
        let value: Option<Option<String>> =
            laravel::db::query!("SELECT file_kontrak_kerja FROM user_rh WHERE id = {user_id}")
                .scalar::<Option<String>>()
                .await?;
        if value.flatten().as_deref().is_none_or(str::is_empty) {
            return Ok(Some(
                "Kontrak kerja wajib diunggah terlebih dahulu sebelum mengakses halaman dashboard.",
            ));
        }
    }

    if normalize_position(user.position.as_deref()) == "specialist" {
        if !columns.contains("specialist_degrees") {
            return Ok(Some(
                "Dokter spesialis wajib mengisi gelar spesialis di Setting Akun sebelum membuka halaman dashboard.",
            ));
        }
        let value: Option<Option<String>> =
            laravel::db::query!("SELECT specialist_degrees FROM user_rh WHERE id = {user_id}")
                .scalar::<Option<String>>()
                .await?;
        if !valid_specialist_degrees(value.flatten().as_deref()) {
            return Ok(Some(
                "Dokter spesialis wajib mengisi gelar spesialis di Setting Akun sebelum membuka halaman dashboard.",
            ));
        }
    }

    Ok(None)
}

#[derive(laravel::db::FromRow)]
struct UserProfileColumn {
    column_name: String,
}

async fn profile_columns() -> laravel::Result<HashSet<String>> {
    let rows = laravel::db::query!(
        "SELECT COLUMN_NAME AS column_name FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'user_rh' AND COLUMN_NAME IN ('tanggal_lahir_ic', 'file_kontrak_kerja', 'specialist_degrees')"
    )
    .select_as::<UserProfileColumn>()
    .await?
    .into_iter()
    .map(|row| row.column_name.to_ascii_lowercase())
    .collect();
    Ok(rows)
}

fn normalize_position(position: Option<&str>) -> String {
    match position.unwrap_or_default().trim().to_ascii_lowercase().as_str() {
        "trainee" | "training" => "trainee".to_owned(),
        "dokter spesialis" | "dr spesialis" | "specialist" | "specialist doctor" => "specialist".to_owned(),
        normalized => normalized.replace(' ', "_"),
    }
}

fn valid_specialist_degrees(value: Option<&str>) -> bool {
    let Some(value) = value.map(str::trim) else {
        return false;
    };
    if value.is_empty() || value.chars().count() > 255 {
        return false;
    }
    let degrees: Vec<_> = value.split(',').map(str::trim).collect();
    !degrees.is_empty()
        && degrees.len() <= 12
        && degrees.iter().all(|degree| {
            let Some(prefix) = degree.get(..2) else {
                return false;
            };
            if !prefix.eq_ignore_ascii_case("sp") {
                return false;
            }
            let remainder = degree.get(2..).unwrap_or_default();
            let code = remainder.strip_prefix('.').unwrap_or(remainder).trim();
            !code.is_empty()
                && code.chars().count() <= 20
                && code
                    .chars()
                    .all(|character| character.is_alphabetic() || character == '.' || character == '-')
        })
}

#[derive(laravel::db::FromRow)]
struct RememberTokenHash {
    token_hash: PasswordHash,
}

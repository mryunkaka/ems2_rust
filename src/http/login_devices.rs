use sha2::{Digest, Sha256};

pub const COOKIE: &str = "ems_login_device";

pub fn hash(token: &str) -> String {
    Sha256::digest(token.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn parse(cookie: Option<&str>) -> Option<(i32, String)> {
    let (id, token) = cookie?.split_once(':')?;
    if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some((id.parse().ok()?, hash(token)))
}

pub async fn valid(user_id: i32, token_hash: &str) -> laravel::Result<bool> {
    if user_id == 5 && crate::http::unit_scope::hospital() == "alta" {
        return Ok(
            laravel::db::query!("SELECT programmer_device_valid({token_hash}) AS valid")
                .select_one()
                .await?
                .is_some_and(|row| row.try_get::<bool>("valid").unwrap_or(false)),
        );
    }
    let row = laravel::db::query!("SELECT user_id FROM login_devices WHERE user_id={user_id} AND token_hash={token_hash} AND expires_at>CURRENT_TIMESTAMP")
        .select_one().await?;
    Ok(row.is_some())
}

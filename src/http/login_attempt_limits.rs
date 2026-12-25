use laravel::db;
use sha2::{Digest, Sha256};

const WINDOW: i64 = 900;

pub fn keys(ip: &str, name: &str) -> [String; 2] {
    [format!("ip|{ip}"), format!("name_ip|{ip}|{name}")].map(|value| {
        Sha256::digest(value.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    })
}

pub async fn blocked(keys: &[String; 2]) -> laravel::Result<bool> {
    let now = laravel::now().timestamp().as_second();
    let [ip, name] = keys;
    let row = db::query!(
        "SELECT key_hash FROM login_attempt_limits
         WHERE key_hash IN ({ip},{name}) AND blocked_until > {now} LIMIT 1"
    )
    .select_one()
    .await?;
    Ok(row.is_some())
}

pub async fn failure(keys: &[String; 2]) -> laravel::Result<()> {
    let now = laravel::now().timestamp().as_second();
    let cutoff = now - WINDOW;
    let expires = now + WINDOW;
    db::transaction(async |tx| {
        db::query!(tx, "DELETE FROM login_attempt_limits WHERE expires_at <= {now}")
            .statement()
            .await?;
        for key in keys {
            db::query!(tx, "INSERT INTO login_attempt_limits (key_hash,attempts,expires_at)
                VALUES ({key},ARRAY[CAST({now} AS bigint)],{expires})
                ON CONFLICT (key_hash) DO UPDATE SET
                  attempts = array_append(ARRAY(SELECT value FROM unnest(login_attempt_limits.attempts) AS t(value) WHERE value > {cutoff}), CAST({now} AS bigint)),
                  blocked_until = CASE WHEN (SELECT count(*) FROM unnest(login_attempt_limits.attempts) AS t(value) WHERE value > {cutoff}) >= 4
                    THEN {expires} ELSE 0 END,
                  expires_at = {expires}")
                .statement()
                .await?;
        }
        Ok(())
    })
    .await
}

pub async fn clear(keys: &[String; 2]) -> laravel::Result<()> {
    let [ip, name] = keys;
    db::query!("DELETE FROM login_attempt_limits WHERE key_hash IN ({ip},{name})")
        .statement()
        .await?;
    Ok(())
}

use std::time::{Duration, SystemTime};

use laravel::storage;
use laravel::stream::TryStreamExt;

pub async fn cleanup_at(now: SystemTime) -> laravel::Result<usize> {
    let disk = storage::disk("local")?;
    let mut files = disk.all_files("identity-temp");
    let mut deleted = 0;
    while let Some(path) = files.try_next().await? {
        if !is_identity_temp(&path) {
            continue;
        }
        let Some(modified) = disk.last_modified(&path).await? else {
            continue;
        };
        if now
            .duration_since(modified)
            .is_ok_and(|age| age >= Duration::from_secs(24 * 60 * 60))
        {
            disk.delete(&path).await?;
            deleted += 1;
        }
    }
    Ok(deleted)
}

fn is_identity_temp(path: &str) -> bool {
    let mut parts = path.split('/');
    if parts.next() != Some("identity-temp") {
        return false;
    }
    let Some(user) = parts.next() else { return false };
    let Some(file) = parts.next().and_then(|name| name.strip_suffix(".jpg")) else {
        return false;
    };
    parts.next().is_none()
        && !user.is_empty()
        && user.bytes().all(|b| b.is_ascii_digit())
        && file.len() == 32
        && file.bytes().all(|b| b.is_ascii_hexdigit())
}

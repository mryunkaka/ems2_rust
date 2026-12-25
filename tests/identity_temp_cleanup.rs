use std::time::Duration;

use app::jobs::identity_temp_cleanup::cleanup_at;
use laravel::storage;
use laravel::testing::prelude::*;

#[laravel::test]
async fn only_expired_identity_temp_images_are_removed(_app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let image = "identity-temp/42/0123456789abcdef0123456789abcdef.jpg";
    let other = "identity-temp/42/notes.jpg";
    let permanent = "identity-scans/0123456789abcdef0123456789abcdef.jpg";
    for path in [image, other, permanent] {
        disk.put(path, b"synthetic".as_slice()).await?;
    }
    let modified = disk.last_modified(image).await?.unwrap();
    assert_eq!(cleanup_at(modified + Duration::from_secs(86_399)).await?, 0);
    disk.assert_exists(image).await;
    assert_eq!(cleanup_at(modified + Duration::from_secs(86_400)).await?, 1);
    disk.assert_missing(image).await;
    disk.assert_exists(other).await;
    disk.assert_exists(permanent).await;
    Ok(())
}

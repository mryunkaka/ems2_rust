use std::time::SystemTime;

use laravel::console::{Console, command};

#[command("identity:cleanup-temp")]
pub async fn cleanup_identity_temp(console: &mut Console) -> laravel::Result<()> {
    let deleted = crate::jobs::identity_temp_cleanup::cleanup_at(SystemTime::now()).await?;
    console.info(format!("{deleted} foto identitas sementara kedaluwarsa dihapus."));
    Ok(())
}

use laravel::console::{Console, command};

#[command("pharmacy:archive-activity")]
pub async fn archive_pharmacy_activity(console: &mut Console) -> laravel::Result<()> {
    let count = crate::jobs::pharmacy_activity_archive::archive_expired().await?;
    console.info(format!("{count} aktivitas farmasi dipindahkan ke arsip."));
    Ok(())
}

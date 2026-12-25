use laravel::console::{Console, command};
use laravel::db;

use crate::http::handlers::pharmacy_summary::expire_stale_pharmacy_sessions;

#[command("pharmacy:check-presence")]
pub async fn check_pharmacy_presence(console: &mut Console) -> laravel::Result<()> {
    let units = db::query!(
        "SELECT DISTINCT lower(coalesce(u.unit_code,'roxwood')) AS unit
         FROM user_farmasi_status s JOIN user_rh u ON u.id=s.user_id WHERE s.status='online'"
    )
    .select()
    .await?;
    for row in units {
        let unit: String = row.try_get("unit")?;
        expire_stale_pharmacy_sessions(&unit).await?;
    }
    console.info("Pemeriksaan sesi farmasi selesai.");
    Ok(())
}

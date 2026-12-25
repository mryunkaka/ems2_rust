use laravel::console::{Console, command};

use crate::http::handlers::medical_center_monitor::pull_unit;

/// Pull Medical Center records for the configured hospital.
#[command("sync:medical-center")]
pub async fn sync_medical_center(console: &mut Console) -> laravel::Result<()> {
    let status = pull_unit(crate::http::unit_scope::hospital()).await?;
    console.info(format!("Medical Center: {status}"));
    if matches!(status, "failed" | "needs_review") {
        return Err(laravel::Error::from(std::io::Error::other(
            "Sinkronisasi Medical Center memerlukan pemeriksaan.",
        )));
    }
    Ok(())
}

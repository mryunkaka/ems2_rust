use crate::integrations::medical_center::pull_snapshot;
use laravel::console::{Console, command};

/// Pull and persist one complete Medical Center Roxwood snapshot.
#[command("medical-center:pull")]
async fn medical_center_pull(console: &mut Console) -> laravel::Result<()> {
    match pull_snapshot().await {
        Ok(report) => console.line(format!(
            "Medical Center pull: {}; pages={}; received={}; stored={}; deleted={}; skipped={}",
            report.status,
            report.pages_fetched,
            report.records_received,
            report.records_stored,
            report.records_deleted,
            report.records_skipped
        )),
        Err(_) => {
            console.error("Medical Center pull failed; details redacted.");
            return Err(laravel::Error::new(
                500,
                std::io::Error::other("Medical Center pull failed; details redacted."),
            ));
        }
    }
    Ok(())
}

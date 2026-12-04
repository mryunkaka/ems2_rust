use crate::integrations::medical_center::{
    MedicalCenterApiConfig, fetch_all, import_records, normalize_record, record_fetch_failure,
};
use laravel::console::{Console, command};

/// Pull and persist one complete Medical Center Roxwood snapshot.
#[command("medical-center:pull")]
async fn medical_center_pull(console: &mut Console) -> laravel::Result<()> {
    let config = MedicalCenterApiConfig::configured();
    let fetched = match fetch_all(&config).await {
        Ok(fetched) => fetched,
        Err(_) => {
            let _ = record_fetch_failure(0, 0).await;
            console.error("Medical Center pull failed; details redacted.");
            return Err(laravel::Error::new(
                502,
                std::io::Error::other("Medical Center pull failed; details redacted."),
            ));
        }
    };

    let pages = fetched.pages;
    let normalized = fetched.records.iter().map(normalize_record).collect();
    match import_records(pages, normalized).await {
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

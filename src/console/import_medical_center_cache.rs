use laravel::console::{Console, command};
use laravel::db;
use std::io::Read;

use crate::http::handlers::medical_center_monitor::{CachedRecord, import_cached_records};

/// Synchronize Medical Center source snapshots from standard input.
#[command("import:medical-center-cache")]
pub async fn import_medical_center_cache(
    /// Save snapshots. Without this flag only report counts.
    #[arg(long)]
    apply: bool,
    /// Mark snapshots absent from a complete source export as archived.
    #[arg(long)]
    complete: bool,
    console: &mut Console,
) -> laravel::Result<()> {
    let mut input = String::new();
    std::io::stdin()
        .take(64_000_001)
        .read_to_string(&mut input)
        .map_err(laravel::Error::from)?;
    if input.len() > 64_000_000 {
        return Err(laravel::Error::from(std::io::Error::other(
            "Cache melebihi batas ukuran.",
        )));
    }
    let records: Vec<CachedRecord> = serde_json::from_str(&input)
        .map_err(|_| laravel::Error::from(std::io::Error::other("Format cache tidak valid.")))?;
    if apply {
        let enabled = db::query!("SELECT COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='all_external_apis'),1)=1 AND COALESCE((SELECT is_enabled FROM system_api_controls WHERE control_key='medical_center'),1)=1 AS enabled")
            .select_one().await?.unwrap().try_get::<bool>("enabled")?;
        if !enabled {
            return Err(laravel::Error::from(std::io::Error::other(
                "Sinkronisasi Medical Center dinonaktifkan.",
            )));
        }
    }
    let (missing, inserted, skipped, retired) = import_cached_records(records, apply, complete).await?;
    console.info(format!(
        "Medical Center cache: missing={missing} inserted={inserted} skipped={skipped} retired={retired}"
    ));
    Ok(())
}

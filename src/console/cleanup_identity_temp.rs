use laravel::console::{Console, command};
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

const MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Default)]
struct CleanupReport {
    deleted: usize,
    skipped: usize,
}

/// Remove only old temporary identity JPEGs from the configured private directory.
#[command("identity:cleanup-temp")]
async fn cleanup_identity_temp(console: &mut Console) -> laravel::Result<()> {
    match run_cleanup() {
        Ok(report) => console.line(format!(
            "Identity temp cleanup: deleted={}, skipped_under_24h={}",
            report.deleted, report.skipped
        )),
        Err(_) => {
            console.error("Identity temp cleanup failed; details redacted.");
            return Err(laravel::Error::new(
                500,
                std::io::Error::other("Identity temp cleanup failed; details redacted."),
            ));
        }
    }
    Ok(())
}

fn run_cleanup() -> std::io::Result<CleanupReport> {
    let configured = std::env::var_os("EMS2_IDENTITY_TEMP_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("storage/identity"));
    let directory = match fs::canonicalize(configured) {
        Ok(directory) if directory.is_dir() => directory,
        Ok(_) => return Err(std::io::Error::other("configured path is not a directory")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(CleanupReport::default());
        }
        Err(error) => return Err(error),
    };
    cleanup_directory(&directory, SystemTime::now())
}

fn cleanup_directory(directory: &Path, now: SystemTime) -> std::io::Result<CleanupReport> {
    let mut report = CleanupReport::default();
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if !is_temp_jpeg(&entry.file_name().to_string_lossy()) || !file_type.is_file() {
            continue;
        }
        let metadata = entry.metadata()?;
        let modified = metadata.modified()?;
        let age = now.duration_since(modified).unwrap_or_default();
        if age < MAX_AGE {
            report.skipped += 1;
            continue;
        }
        fs::remove_file(entry.path())?;
        report.deleted += 1;
    }
    Ok(report)
}

fn is_temp_jpeg(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let Some(stem) = lower.strip_suffix(".jpg") else {
        return false;
    };
    let token = stem.strip_prefix("tmp_manual_").or_else(|| stem.strip_prefix("tmp_"));
    token.is_some_and(|value| !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_alphanumeric()))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestDirectory(std::path::PathBuf);

    impl TestDirectory {
        fn create() -> std::io::Result<Self> {
            let nonce = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let path = std::env::temp_dir().join(format!("ems2-identity-cleanup-{}-{nonce}", std::process::id()));
            fs::create_dir(&path)?;
            Ok(Self(path))
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn only_accepts_the_legacy_temporary_jpeg_name_pattern() {
        assert!(is_temp_jpeg("tmp_ab12.jpg"));
        assert!(is_temp_jpeg("TMP_MANUAL_ab12.JPG"));
        assert!(!is_temp_jpeg("citizen_id.jpg"));
        assert!(!is_temp_jpeg("tmp_.jpg"));
        assert!(!is_temp_jpeg("tmp_ab-12.jpg"));
        assert!(!is_temp_jpeg("tmp_ab12.png"));
    }

    #[test]
    fn cleanup_deletes_only_old_matching_regular_files() -> std::io::Result<()> {
        let directory = TestDirectory::create()?;
        let now = SystemTime::now();
        fs::write(directory.0.join("tmp_old123.jpg"), b"synthetic")?;
        fs::write(directory.0.join("tmp_new123.jpg"), b"synthetic")?;
        fs::write(directory.0.join("citizen_id.jpg"), b"synthetic")?;
        let young_report = cleanup_directory(&directory.0, now)?;
        assert_eq!(young_report.deleted, 0);
        assert_eq!(young_report.skipped, 2);
        let report = cleanup_directory(&directory.0, now + MAX_AGE + Duration::from_secs(1))?;
        assert_eq!(report.deleted, 2);
        assert_eq!(report.skipped, 0);
        assert!(!directory.0.join("tmp_old123.jpg").exists());
        assert!(directory.0.join("citizen_id.jpg").exists());
        Ok(())
    }
}

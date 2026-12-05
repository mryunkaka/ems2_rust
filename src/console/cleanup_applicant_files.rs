use laravel::console::{Console, command};
use laravel::db;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Default)]
struct CleanupReport {
    deleted_folders: usize,
    errors: usize,
}

/// Remove direct applicant-upload folders that no longer have a matching applicant.
/// This command is deliberately manual; it is not registered with the scheduler.
#[command("recruitment:cleanup-orphaned-files")]
async fn cleanup_applicant_files(console: &mut Console) -> laravel::Result<()> {
    match run_cleanup().await {
        Ok(report) => console.line(format!(
            "Applicant file cleanup: deleted_folders={}, errors={}",
            report.deleted_folders, report.errors
        )),
        Err(_) => {
            console.error("Applicant file cleanup failed; details redacted.");
            return Err(laravel::Error::new(
                500,
                std::io::Error::other("Applicant file cleanup failed; details redacted."),
            ));
        }
    }
    Ok(())
}

async fn run_cleanup() -> laravel::Result<CleanupReport> {
    let configured = std::env::var_os("EMS2_APPLICANTS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("storage/applicants"));
    let base = match fs::canonicalize(configured) {
        Ok(path) if path.is_dir() => path,
        Ok(_) => {
            return Err(laravel::Error::new(
                500,
                std::io::Error::other("applicant upload path is not a directory"),
            ));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(CleanupReport::default());
        }
        Err(error) => return Err(laravel::Error::new(500, error)),
    };

    let mut report = CleanupReport::default();
    for entry in fs::read_dir(&base).map_err(|error| laravel::Error::new(500, error))? {
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => {
                report.errors += 1;
                continue;
            }
        };
        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(_) => {
                report.errors += 1;
                continue;
            }
        };
        // file_type avoids following symlinked directories outside the upload root.
        if !file_type.is_dir() {
            continue;
        }
        let folder_name = entry.file_name().to_string_lossy().into_owned();
        let Some(phone) = folder_name.rsplit('_').next().filter(|value| !value.is_empty()) else {
            report.errors += 1;
            continue;
        };

        let applicant_id: Option<i64> =
            db::query!("SELECT id FROM medical_applicants WHERE ic_phone = {phone} LIMIT 1")
                .scalar()
                .await?;
        if applicant_id.is_some() {
            continue;
        }

        match remove_orphan_folder(&base, &entry.path()) {
            Ok(true) => report.deleted_folders += 1,
            Ok(false) => {}
            Err(_) => report.errors += 1,
        }
    }
    Ok(report)
}

fn remove_orphan_folder(base: &Path, folder: &Path) -> std::io::Result<bool> {
    let canonical_folder = fs::canonicalize(folder)?;
    if canonical_folder.parent() != Some(base) || !canonical_folder.is_dir() {
        return Ok(false);
    }
    for entry in fs::read_dir(&canonical_folder)? {
        let entry = entry?;
        let name = entry.file_name();
        if !name.to_string_lossy().contains('.') || !entry.file_type()?.is_file() {
            continue;
        }
        fs::remove_file(entry.path())?;
    }
    match fs::remove_dir(&canonical_folder) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::DirectoryNotEmpty => Ok(false),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn create() -> std::io::Result<Self> {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let path = std::env::temp_dir().join(format!("ems2-applicant-cleanup-{}-{nonce}", std::process::id()));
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
    fn deletes_only_direct_files_with_extensions_and_removes_empty_folder() -> std::io::Result<()> {
        let root = TestDirectory::create()?;
        let orphan = root.0.join("candidate_5550000001");
        fs::create_dir(&orphan)?;
        fs::write(orphan.join("resume.pdf"), b"synthetic")?;
        assert!(remove_orphan_folder(&root.0, &orphan)?);
        assert!(!orphan.exists());
        Ok(())
    }

    #[test]
    fn preserves_extensionless_files_and_nested_directories() -> std::io::Result<()> {
        let root = TestDirectory::create()?;
        let orphan = root.0.join("candidate_5550000002");
        fs::create_dir_all(orphan.join("nested"))?;
        fs::write(orphan.join("README"), b"synthetic")?;
        fs::write(orphan.join("nested/resume.pdf"), b"synthetic")?;
        assert!(!remove_orphan_folder(&root.0, &orphan)?);
        assert!(orphan.join("README").exists());
        assert!(orphan.join("nested/resume.pdf").exists());
        Ok(())
    }
}
